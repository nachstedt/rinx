//! Building the tree of values from the events of the YAML parser.
//!
//! It keeps what `PyYAML` does with keys (`construct_mapping`): the last of two
//! equal ones counts, `<<` takes in the pairs of other mappings, and no list or
//! mapping can be one. Nothing here recurses, and no text makes a tree larger
//! than itself but by `<<`, which is counted.

use std::collections::HashMap;

use rinx_markdown::ZeroBasedPosition;
use saphyr_parser::{Event, Marker, Parser, ScalarStyle, Tag};

use super::scalar::{Plain, construct, resolve_plain, unsupported_tag_message};
use super::value::{YamlList, YamlMapping, YamlNode, YamlValue};

/// How many lists and mappings may be in one another, aliases included. What
/// walks a tree recurses this far.
const MAX_DEPTH: usize = 100;

/// How many pairs all `<<` may take in together.
const MAX_MERGED: usize = 100_000;

/// How many bytes the names of values may have together beyond those of the text:
/// an alias or a `<<` repeats a long name in a few characters.
const MAX_REPEATED_NAMES: usize = 1024 * 1024;

/// Why a text is no YAML that can be used, and where in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct YamlError {
    pub(crate) message: String,
    pub(crate) at: ZeroBasedPosition,
}

impl YamlError {
    fn new(message: impl Into<String>, at: ZeroBasedPosition) -> Self {
        Self {
            message: message.into(),
            at,
        }
    }
}

/// The value `text` holds, which is null when there is none.
pub(crate) fn read_yaml(text: &str) -> Result<YamlNode, YamlError> {
    if let Some(at) = first_unprintable(text) {
        return Err(YamlError::new(
            "a control character is not allowed there",
            at,
        ));
    }
    let mut composer = Composer {
        names_left: text.len().saturating_add(MAX_REPEATED_NAMES),
        ..Composer::default()
    };
    let length = text.chars().count();
    let last_line = text.rsplit('\n').next().unwrap_or_default();
    let ends_in_line = !last_line.trim().is_empty();
    let mut parser = Parser::new_from_str(text);
    while let Some(event) = parser.next_event() {
        let (mut event, span) =
            event.map_err(|error| YamlError::new(error.info(), place(*error.marker())))?;
        if ends_in_line && span.end.index() >= length {
            event = without_added_line_ending(event);
        }
        composer.take(event, place(span.start))?;
    }
    Ok(composer.root.unwrap_or(YamlNode {
        value: YamlValue::Null,
        start: ZeroBasedPosition { line: 0, column: 0 },
    }))
}

/// `event`, which reaches to the end of a text whose last line has no ending,
/// without the one the parser gives a block value (`|`, `>`) there. `PyYAML` gives
/// none, and front matter is such a text.
fn without_added_line_ending(event: Event<'_>) -> Event<'_> {
    match event {
        Event::Scalar(text, style @ (ScalarStyle::Literal | ScalarStyle::Folded), anchor, tag) => {
            let text = text.strip_suffix('\n').unwrap_or(&text).to_string();
            Event::Scalar(text.into(), style, anchor, tag)
        }
        event => event,
    }
}

/// Where `marker`, which counts lines from 1, stands.
fn place(marker: Marker) -> ZeroBasedPosition {
    ZeroBasedPosition {
        line: marker.line().saturating_sub(1),
        column: marker.col(),
    }
}

/// Where the first character of `text` stands that `PyYAML` refuses
/// (`Reader.NON_PRINTABLE`).
fn first_unprintable(text: &str) -> Option<ZeroBasedPosition> {
    let is_printable = |character: char| {
        matches!(character, '\t' | '\n' | '\r' | ' '..='~' | '\u{85}')
            || character >= '\u{a0}' && !matches!(character, '\u{fffe}' | '\u{ffff}')
    };
    let at = text.find(|character| !is_printable(character))?;
    let before = &text[..at];
    let line_start = before.rfind('\n').map_or(0, |end| end + 1);
    Some(ZeroBasedPosition {
        line: before.matches('\n').count(),
        column: before[line_start..].chars().count(),
    })
}

/// A list or mapping whose end is still to come.
struct Open {
    start: ZeroBasedPosition,
    /// The number aliases name it by, or 0.
    anchor: usize,
    content: Content,
}

enum Content {
    List(Vec<YamlNode>),
    Mapping {
        pairs: Vec<(YamlNode, YamlNode)>,
        /// The key whose value comes next.
        key: Option<Key>,
        /// The mappings `<<` names, the one counting least first.
        merged: Vec<YamlNode>,
        /// Whether it is a `!!set`.
        is_set: bool,
    },
}

enum Key {
    Node(YamlNode),
    Merge,
}

#[derive(Default)]
struct Composer {
    open: Vec<Open>,
    /// What each anchor names, or `None` while that is still open.
    anchors: HashMap<usize, Option<YamlNode>>,
    documents: usize,
    root: Option<YamlNode>,
    /// How many pairs `<<` took in so far.
    merged: usize,
    /// How many bytes the names of values may still have.
    names_left: usize,
}

impl Composer {
    /// Takes in the next `event`, which stands at `start`.
    fn take(&mut self, event: Event<'_>, start: ZeroBasedPosition) -> Result<(), YamlError> {
        match event {
            Event::DocumentStart(_) => {
                self.documents += 1;
                if self.documents > 1 {
                    return Err(YamlError::new("a second document starts there", start));
                }
                Ok(())
            }
            Event::Alias(anchor) => {
                let known = self.anchors.get(&anchor).cloned().flatten();
                let value = known.map_or(YamlValue::Recursive, |node| node.value);
                self.add(YamlNode { value, start }, 0)
            }
            Event::Scalar(text, style, anchor, tag) => {
                let tag = tag.as_deref().map(tag_name).filter(|name| name != "!");
                self.scalar(&text, style, tag.as_deref(), anchor, start)
            }
            Event::SequenceStart(anchor, tag) => {
                match tag.as_deref().map(tag_name).as_deref() {
                    None | Some("!" | "seq") => {}
                    Some(name) => return Err(unsupported_tag(name, start)),
                }
                self.open(anchor, start, Content::List(Vec::new()))
            }
            Event::MappingStart(anchor, tag) => {
                let is_set = match tag.as_deref().map(tag_name).as_deref() {
                    None | Some("!" | "map") => false,
                    Some("set") => true,
                    Some(name) => return Err(unsupported_tag(name, start)),
                };
                let content = Content::Mapping {
                    pairs: Vec::new(),
                    key: None,
                    merged: Vec::new(),
                    is_set,
                };
                self.open(anchor, start, content)
            }
            Event::SequenceEnd | Event::MappingEnd => self.close(),
            Event::Nothing | Event::StreamStart | Event::StreamEnd | Event::DocumentEnd => Ok(()),
        }
    }

    /// Adds the scalar `text`.
    fn scalar(
        &mut self,
        text: &str,
        style: ScalarStyle,
        tag: Option<&str>,
        anchor: usize,
        start: ZeroBasedPosition,
    ) -> Result<(), YamlError> {
        if text.is_empty()
            && style == ScalarStyle::Plain
            && tag.is_none()
            && anchor == 0
            && self.expects_key()
        {
            // PyYAML takes a `?` with nothing behind it for a null, but the
            // events are those of a missing name.
            return Err(YamlError::new("a value has no name there", start));
        }
        let value = match tag {
            Some(tag) => construct(tag, text),
            None if style != ScalarStyle::Plain => Ok(YamlValue::Text(text.into())),
            None => match resolve_plain(text) {
                Ok(Plain::Value(value)) => Ok(value),
                Ok(Plain::Merge) if self.expect_merged() => return Ok(()),
                Ok(Plain::Equals) if self.expects_key() => Ok(YamlValue::Text(text.into())),
                Ok(Plain::Merge | Plain::Equals) => {
                    Err(format!("'{text}' means nothing there; put it in quotes"))
                }
                Err(message) => Err(message),
            },
        };
        let value = value.map_err(|message| YamlError::new(message, start))?;
        self.add(YamlNode { value, start }, anchor)
    }

    /// Whether the next node is the key of a mapping.
    fn expects_key(&self) -> bool {
        matches!(
            self.open.last(),
            Some(Open {
                content: Content::Mapping { key: None, .. },
                ..
            })
        )
    }

    /// Notes that the next node is what `<<` takes in, if that can stand here.
    fn expect_merged(&mut self) -> bool {
        match self.open.last_mut() {
            Some(Open {
                content:
                    Content::Mapping {
                        key: key @ None, ..
                    },
                ..
            }) => {
                *key = Some(Key::Merge);
                true
            }
            _ => false,
        }
    }

    /// Opens a list or mapping.
    fn open(
        &mut self,
        anchor: usize,
        start: ZeroBasedPosition,
        content: Content,
    ) -> Result<(), YamlError> {
        if self.expects_key() {
            return Err(YamlError::new(
                "a list or mapping cannot be the name of a value",
                start,
            ));
        }
        if self.open.len() == MAX_DEPTH {
            return Err(too_deep(start));
        }
        if anchor != 0 {
            self.anchors.insert(anchor, None);
        }
        self.open.push(Open {
            start,
            anchor,
            content,
        });
        Ok(())
    }

    /// Closes the list or mapping opened last.
    fn close(&mut self) -> Result<(), YamlError> {
        let Some(open) = self.open.pop() else {
            return Ok(());
        };
        let start = open.start;
        let value = match open.content {
            Content::List(items) => YamlValue::List(YamlList::new(items).into()),
            Content::Mapping {
                pairs,
                merged,
                is_set,
                ..
            } => {
                let pairs = self.merge(&merged, pairs, start)?;
                if is_set {
                    let keys = pairs.into_iter().map(|(key, _)| key).collect();
                    YamlValue::Set(YamlList::new(keys).into())
                } else {
                    YamlValue::Mapping(YamlMapping::new(pairs).into())
                }
            }
        };
        self.add(YamlNode { value, start }, open.anchor)
    }

    /// The pairs of a mapping starting at `start`: those of the `merged`
    /// mappings, then its own.
    fn merge(
        &mut self,
        merged: &[YamlNode],
        own: Vec<(YamlNode, YamlNode)>,
        start: ZeroBasedPosition,
    ) -> Result<Vec<(YamlNode, YamlNode)>, YamlError> {
        let mut pairs = Pairs::default();
        for node in merged {
            let YamlValue::Mapping(mapping) = &node.value else {
                return Err(YamlError::new("'<<' takes in mappings only", node.start));
            };
            self.merged = self.merged.saturating_add(mapping.pairs().len());
            if self.merged > MAX_MERGED {
                return Err(YamlError::new("'<<' takes in too much", start));
            }
            for (key, value) in mapping.pairs() {
                self.spend_name(key)?;
                pairs.insert(key.clone(), value.clone());
            }
        }
        for (key, value) in own {
            self.spend_name(&key)?;
            pairs.insert(key, value);
        }
        Ok(pairs.pairs)
    }

    /// Counts the bytes of `key`, which are about to be compared.
    fn spend_name(&mut self, key: &YamlNode) -> Result<(), YamlError> {
        let length = match &key.value {
            YamlValue::Text(text) => text.len(),
            YamlValue::Int(digits) => digits.len(),
            _ => 0,
        };
        self.names_left = self.names_left.checked_sub(length).ok_or_else(|| {
            YamlError::new("a long name of a value is repeated too often", key.start)
        })?;
        Ok(())
    }

    /// Puts the finished `node` where it belongs, and under its `anchor`.
    fn add(&mut self, node: YamlNode, anchor: usize) -> Result<(), YamlError> {
        // An alias brings its own depth.
        if self.open.len() + node.value.extent().depth > MAX_DEPTH {
            return Err(too_deep(node.start));
        }
        if anchor != 0 {
            self.anchors.insert(anchor, Some(node.clone()));
        }
        let Some(open) = self.open.last_mut() else {
            self.root = Some(node);
            return Ok(());
        };
        match &mut open.content {
            Content::List(items) => items.push(node),
            Content::Mapping {
                pairs, key, merged, ..
            } => match key.take() {
                None => {
                    if is_collection(&node.value) {
                        return Err(YamlError::new(
                            "a list or mapping cannot be the name of a value",
                            node.start,
                        ));
                    }
                    *key = Some(Key::Node(node));
                }
                Some(Key::Node(name)) => pairs.push((name, node)),
                // The last `<<` counts, and of its list the first mapping.
                Some(Key::Merge) => {
                    *merged = match &node.value {
                        YamlValue::List(list) => list.items().iter().rev().cloned().collect(),
                        _ => vec![node],
                    };
                }
            },
        }
        Ok(())
    }
}

/// Pairs with different keys, in the order the keys were first given in.
#[derive(Default)]
struct Pairs {
    pairs: Vec<(YamlNode, YamlNode)>,
    known: HashMap<String, usize>,
}

impl Pairs {
    /// Adds a pair, or gives the `key` there is the new `value`.
    fn insert(&mut self, key: YamlNode, value: YamlNode) {
        let id = key_id(&key.value).unwrap_or_default();
        if let Some(&index) = self.known.get(&id) {
            self.pairs[index].1 = value;
        } else {
            self.known.insert(id, self.pairs.len());
            self.pairs.push((key, value));
        }
    }
}

/// Whether `value` holds others, by which it cannot be a key.
const fn is_collection(value: &YamlValue) -> bool {
    matches!(
        value,
        YamlValue::List(_) | YamlValue::Set(_) | YamlValue::Mapping(_) | YamlValue::Recursive
    )
}

/// What two keys that are equal in Python have in common: 1, 1.0 and `true` are
/// the same key there. `None` for what cannot be a key.
fn key_id(key: &YamlValue) -> Option<String> {
    Some(match key {
        YamlValue::Null => "null".to_string(),
        YamlValue::Bool(is_true) => format!("number {}", u8::from(*is_true)),
        YamlValue::Int(digits) => format!("number {digits}"),
        // Without a point for a whole one.
        YamlValue::Float(number) => format!("number {}", number + 0.0),
        YamlValue::Text(text) => format!("text {text}"),
        YamlValue::Date(date) => format!("date {date}"),
        YamlValue::DateTime(time) => format!("time {}", time.iso_format(' ')),
        YamlValue::List(_) | YamlValue::Set(_) | YamlValue::Mapping(_) | YamlValue::Recursive => {
            return None;
        }
    })
}

/// The name of `tag` without the prefix of YAML's own: `str` for `!!str`.
fn tag_name(tag: &Tag) -> String {
    let name = format!("{}{}", tag.handle, tag.suffix);
    name.strip_prefix("tag:yaml.org,2002:")
        .map_or(name.clone(), ToString::to_string)
}

fn unsupported_tag(name: &str, at: ZeroBasedPosition) -> YamlError {
    YamlError::new(unsupported_tag_message(name), at)
}

fn too_deep(at: ZeroBasedPosition) -> YamlError {
    YamlError::new(
        format!("lists and mappings nested more than {MAX_DEPTH} deep"),
        at,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expansion_budget::ExpansionBudget;
    use crate::front_matter::Measured;

    /// `yaml` as JSON, or its problem with the line and column, from 0.
    fn read(yaml: &str) -> String {
        match read_yaml(yaml) {
            Ok(node) => Measured::new(&node.value, &mut ExpansionBudget::default())
                .and_then(|value| value.text().ok())
                .unwrap_or_else(|| "no text".to_string()),
            Err(YamlError { message, at }) => format!("{}:{} {message}", at.line, at.column),
        }
    }

    #[test]
    fn test_read_yaml_builds_lists_and_mappings() {
        // Given
        let yaml = "a: 1\nb:\n- x\n- [y, {z: 'yes'}]\nc: |\n  d\n  e\nf: >-\n  g\n  h\n";

        // When / Then
        assert_eq!(
            read(yaml),
            r#"{"a": 1, "b": ["x", ["y", {"z": "yes"}]], "c": "d\ne\n", "f": "g h"}"#
        );
        for empty in ["", "\n\n", "# a\n"] {
            assert_eq!(read(empty), "null");
        }
    }

    #[test]
    fn test_read_yaml_says_where_a_node_starts() {
        // Given / When
        let node = read_yaml("a: 1\nbé:  [x]\n").expect("YAML");

        // Then
        let YamlValue::Mapping(mapping) = &node.value else {
            panic!("a mapping");
        };
        let places: Vec<_> = mapping
            .pairs()
            .iter()
            .map(|(key, value)| {
                let place = |node: &YamlNode| (node.start.line, node.start.column);
                (place(key), place(value))
            })
            .collect();
        assert_eq!(places, [((0, 0), (0, 3)), ((1, 0), (1, 5))]);
    }

    #[test]
    fn test_the_last_of_equal_keys_counts() {
        // Given / When / Then
        assert_eq!(read("a: 1\nb: 2\na: 3\n"), r#"{"a": 3, "b": 2}"#);
        assert_eq!(
            read("{1: a, 1.0: b, yes: c, '1': d}"),
            r#"{"1": "c", "1": "d"}"#
        );
        assert_eq!(read("{0: a, -0.0: b, 0.5: c}"), r#"{"0": "b", "0.5": "c"}"#);
    }

    #[test]
    fn test_a_merge_key_takes_in_other_mappings() {
        // Given — what PyYAML makes of each
        let cases = [
            (
                "a: &a {x: 1, y: 2}\nb: {y: 3, <<: *a}",
                r#"{"a": {"x": 1, "y": 2}, "b": {"x": 1, "y": 3}}"#,
            ),
            (
                "- &a {x: 1}\n- &b {x: 2, y: 2}\n- <<: [*a, *b]",
                r#"[{"x": 1}, {"x": 2, "y": 2}, {"x": 1, "y": 2}]"#,
            ),
            ("{'<<': 1, =: 2}", r#"{"<<": 1, "=": 2}"#),
        ];

        for (yaml, expected) in cases {
            // When / Then
            assert_eq!(read(yaml), expected, "{yaml}");
        }
    }

    #[test]
    fn test_tags_name_types() {
        // Given / When / Then
        assert_eq!(
            read(
                "[!!str 1, !!int '2', ! x, !!float 3, !<tag:yaml.org,2002:str> no, !!seq [], !!map {}]"
            ),
            r#"["1", 2, "x", 3.0, "no", [], {}]"#
        );
    }

    #[test]
    fn test_problems_are_placed() {
        // Given
        let cases = [
            (
                "a: 1\nb: 2021-99-99",
                "1:3 '2021-99-99' is not a date there is",
            ),
            ("a: <<", "0:3 '<<' means nothing there; put it in quotes"),
            ("- =", "0:2 '=' means nothing there; put it in quotes"),
            (
                "a: {[b]: c}",
                "0:4 a list or mapping cannot be the name of a value",
            ),
            (
                "a: &a {b: *a, *a : c}",
                "0:14 a list or mapping cannot be the name of a value",
            ),
            ("a: {<<: b}", "0:8 '<<' takes in mappings only"),
            (
                "a: !!binary b",
                "0:3 the tag '!!binary' is not supported here",
            ),
            ("a: !b [c]", "0:3 the tag '!b' is not supported here"),
            (
                "a: b\n\u{7}",
                "1:0 a control character is not allowed there",
            ),
            ("a: 1\n--- \nb: 2", "1:0 a second document starts there"),
        ];

        for (yaml, expected) in cases {
            // When / Then
            assert_eq!(read(yaml), expected, "{yaml}");
        }
        for malformed in [
            "a: {",
            "a: b: c",
            "a: 'b",
            "a:\n\tb: c",
            "a: *b",
            "a: @b",
            "a\nb: c",
        ] {
            assert!(read_yaml(malformed).is_err(), "{malformed}");
        }
    }

    #[test]
    fn test_nesting_is_limited_with_that_of_aliases() {
        // Given
        let nested = |levels: usize| format!("{}{}", "[".repeat(levels), "]".repeat(levels));
        let indented = |levels: usize| {
            let line = |level: usize| format!("{}a:\n", " ".repeat(level));
            (0..levels).map(line).collect::<String>()
        };
        let chain = |links: usize| {
            let link = |link: usize| format!("a{}: &a{0} [*a{link}]\n", link + 1);
            format!("a0: &a0 []\n{}", (0..links).map(link).collect::<String>())
        };

        // When / Then
        assert!(read_yaml(&nested(MAX_DEPTH)).is_ok());
        assert!(read_yaml(&indented(MAX_DEPTH)).is_ok());
        assert!(read_yaml(&chain(MAX_DEPTH - 2)).is_ok());
        for text in [
            nested(MAX_DEPTH + 1),
            indented(MAX_DEPTH + 1),
            chain(MAX_DEPTH - 1),
        ] {
            let message = read_yaml(&text).expect_err("too deep").message;
            assert!(message.contains("nested more than 100 deep"), "{message}");
        }
        for text in [nested(100_000), indented(2_000), chain(10_000)] {
            assert!(read_yaml(&text).is_err());
        }
    }

    #[test]
    fn test_merging_is_limited() {
        // Given — each mapping takes in the one before
        let link = |link: usize| format!("a{}: &a{0} {{<<: *a{link}, k{link}: 1}}\n", link + 1);
        let chain =
            |links: usize| format!("a0: &a0 {{}}\n{}", (0..links).map(link).collect::<String>());

        // When / Then
        assert!(read_yaml(&chain(400)).is_ok());
        let message = read_yaml(&chain(500)).expect_err("too much").message;
        assert_eq!(message, "'<<' takes in too much");
    }

    #[test]
    fn test_a_name_may_be_null_or_empty_when_it_is_written() {
        // Given / When / Then — unlike in `: b`
        for text in ["null: b", "~: b", "&a : b", "!!str : b", "'': b", "{a, }"] {
            assert!(read_yaml(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn test_repeating_a_long_name_is_limited() {
        // Given — a name used again by an alias, and one taken in by `<<`
        let name = "K".repeat(100_000);
        let by_alias = |uses: usize| format!("{{&a {name}: 1, {}}}", "*a : 2, ".repeat(uses));
        let by_merging =
            |uses: usize| format!("m: &m {{{name}: 1}}\ny: {{<<: [{}]}}", "*m, ".repeat(uses));

        // When / Then
        assert!(read_yaml(&by_alias(9)).is_ok());
        assert!(read_yaml(&by_merging(9)).is_ok());
        for text in [by_alias(20), by_merging(20)] {
            let message = read_yaml(&text).expect_err("too much").message;
            assert_eq!(message, "a long name of a value is repeated too often");
        }
    }

    #[test]
    fn test_is_collection_is_what_cannot_be_a_key() {
        // Given / When / Then
        assert!(is_collection(&YamlValue::Recursive));
        assert!(!is_collection(&YamlValue::Null));
    }

    #[test]
    fn test_first_unprintable_counts_lines_and_characters() {
        // Given / When / Then
        assert_eq!(first_unprintable("a\té\u{85}😀\n"), None);
        assert_eq!(
            first_unprintable("a\né\u{1b}"),
            Some(ZeroBasedPosition { line: 1, column: 1 })
        );
        assert!(first_unprintable("\u{ffff}").is_some());
    }

    #[test]
    fn test_key_id_is_none_for_a_collection() {
        // Given / When / Then
        assert_eq!(key_id(&YamlValue::Recursive), None);
        assert_eq!(key_id(&YamlValue::Null).as_deref(), Some("null"));
    }

    #[test]
    fn test_a_block_value_ends_as_the_text_does() {
        // Given
        let cases = [
            ("a: |\n  b", r#"{"a": "b"}"#),
            ("a: |\n  b\n", r#"{"a": "b\n"}"#),
            ("a: |\n  b\n  ", r#"{"a": "b\n"}"#),
            ("a: >\n  b\n  c", r#"{"a": "b c"}"#),
            ("a: |+\n  b\n\n", r#"{"a": "b\n\n"}"#),
            ("a: |\n  b\nc: d", r#"{"a": "b\n", "c": "d"}"#),
            ("a: \"b\\n\"", r#"{"a": "b\n"}"#),
        ];

        for (yaml, expected) in cases {
            // When / Then
            assert_eq!(read(yaml), expected, "{yaml}");
        }
    }

    #[test]
    fn test_without_added_line_ending_changes_block_values_alone() {
        // Given
        let scalar = |style| Event::Scalar("a\n\n".into(), style, 0, None);
        let left = |style| match without_added_line_ending(scalar(style)) {
            Event::Scalar(text, ..) => text.to_string(),
            event => panic!("a scalar: {event:?}"),
        };

        // When / Then
        assert_eq!(left(ScalarStyle::Literal), "a\n");
        assert_eq!(left(ScalarStyle::Folded), "a\n");
        assert_eq!(left(ScalarStyle::DoubleQuoted), "a\n\n");
    }

    #[test]
    fn test_tag_name_drops_the_prefix_of_yaml() {
        // Given
        let tag = |handle: &str, suffix: &str| Tag {
            handle: handle.to_string(),
            suffix: suffix.to_string(),
        };

        // When / Then
        assert_eq!(tag_name(&tag("tag:yaml.org,2002:", "int")), "int");
        assert_eq!(tag_name(&tag("!", "a")), "!a");
    }
}
