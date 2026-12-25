//! `{#id .class key="value"}` (`attrs/parse.py` of mdit-py-plugins).
//!
//! In one thing it deviates from the plugin: a value in quotation marks may go on
//! over the end of a line. The plugin keeps only what stands on its first line.

use std::ops::Range;

use unicode_general_category::{GeneralCategory, get_general_category};

use crate::characters::is_stripped_by_python;
use crate::text::ZeroBasedSpan;

/// One of the attributes that stand together in braces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    /// What it sets.
    pub name: AttributeName,
    /// What it sets it to: for an id or a class without the `#` or `.`, and for
    /// `class="a b"` all of it. A backslash stays, also one that keeps a `"` from
    /// ending the value.
    pub value: String,
    /// All of it.
    pub span: ZeroBasedSpan,
    /// Where the value stands, without quotation marks.
    pub value_span: ZeroBasedSpan,
}

/// What an [`Attribute`] sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttributeName {
    /// `#name` or `id=name`.
    Id,
    /// `.name` or `class=name`.
    Class,
    /// `key=value`, and the key: letters, digits, `_`, `:` and `-`.
    Key(String),
}

impl std::fmt::Display for Attribute {
    /// Writes it as short as it can be: `#id`, `.class` or `key=value`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let value = &self.value;
        match &self.name {
            AttributeName::Id => write!(f, "#{value}"),
            AttributeName::Class => write!(f, ".{value}"),
            AttributeName::Key(key) => write!(f, "{key}={value}"),
        }
    }
}

/// An [`Attribute`] with its places as bytes of the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Written {
    pub(crate) name: AttributeName,
    pub(crate) range: Range<usize>,
    pub(crate) value: Range<usize>,
}

impl Written {
    /// The attribute, written in `text`, where `place` finds the bytes.
    pub(crate) fn placed(
        self,
        text: &str,
        place: impl Fn(Range<usize>) -> Option<ZeroBasedSpan>,
    ) -> Option<Attribute> {
        Some(Attribute {
            value: text[self.value.clone()].to_string(),
            span: place(self.range)?,
            value_span: place(self.value)?,
            name: self.name,
        })
    }
}

/// The attributes whose `{` is at byte `start` of `text`, in the order written,
/// and the byte behind their `}`. `None` if something else stands there.
///
/// It reads no further than the next `{`, unless that stands in a comment,
/// between two `%`: so a text full of braces is not read again and again.
pub(crate) fn scan(text: &str, start: usize) -> Option<(Vec<Written>, usize)> {
    let mut found = Vec::new();
    let mut at = start + 1;
    if !text.get(start..)?.starts_with('{') {
        return None;
    }
    loop {
        let rest = &text[at..];
        let first = rest.chars().next()?;
        match first {
            ' ' | '\t' | '\n' | '\r' => at += 1,
            '}' => return Some((found, at + 1)),
            '%' => {
                // A comment that nothing closes ends with the attributes.
                let behind = &rest[1..];
                let Some(length) = behind.find('%') else {
                    return behind.find('}').map(|length| (found, at + length + 2));
                };
                at += length + 2;
            }
            '#' | '.' => {
                let value = at + 1..at + 1 + name_length(&rest[1..])?;
                let range = at..value.end;
                at = behind_space(text, value.end);
                let name = if first == '#' {
                    AttributeName::Id
                } else {
                    AttributeName::Class
                };
                // A `#` alone is allowed, and says nothing.
                if !value.is_empty() {
                    found.push(Written { name, range, value });
                }
            }
            _ => {
                let key = &rest[..key_length(rest)];
                if key.is_empty() || !rest[key.len()..].starts_with('=') {
                    return None;
                }
                let written = at + key.len() + 1;
                let (value, end) = value(text, written)?;
                let name = match key {
                    "id" => AttributeName::Id,
                    "class" => AttributeName::Class,
                    _ => AttributeName::Key(key.to_string()),
                };
                let range = at..end;
                found.push(Written { name, range, value });
                at = behind_space(text, end);
            }
        }
    }
}

/// The byte behind the whitespace at byte `at` of `text`, which ends a value and
/// may be any there, such as a no-break space.
fn behind_space(text: &str, at: usize) -> usize {
    let next = text[at..].chars().next();
    at + next
        .filter(|next| is_stripped_by_python(*next))
        .map_or(0, char::len_utf8)
}

/// How many bytes at the start of `rest` are an id or a class, unless a character
/// follows that may stand in none and does not end it.
fn name_length(rest: &str) -> Option<usize> {
    let ends = |character| is_stripped_by_python(character) || is_punctuation(character);
    let length = rest.find(ends)?;
    let end = rest[length..].chars().next()?;
    (end == '}' || is_stripped_by_python(end)).then_some(length)
}

/// Whether `character` ends an id or class. A `-`, `_` or `:` does not.
const fn is_punctuation(character: char) -> bool {
    character.is_ascii_punctuation() && !matches!(character, '-' | '_' | ':')
}

/// How many bytes at the start of `rest` are characters of a key.
fn key_length(rest: &str) -> usize {
    let is_digit = |character| {
        matches!(
            get_general_category(character),
            GeneralCategory::DecimalNumber
        )
    };
    let is_key = |character: char| {
        character.is_ascii_alphabetic()
            || matches!(character, '_' | ':' | '-')
            || is_digit(character)
    };
    rest.find(|character| !is_key(character))
        .unwrap_or(rest.len())
}

/// The bytes of the value at byte `start` of `text`, and the end of it with its
/// quotation marks.
fn value(text: &str, start: usize) -> Option<(Range<usize>, usize)> {
    let rest = &text[start..];
    let Some(quoted) = rest.strip_prefix('"') else {
        let end = start + key_length(rest);
        let next = text[end..].chars().next()?;
        let is_value = end > start && (next == '}' || is_stripped_by_python(next));
        return is_value.then_some((start..end, end));
    };
    let mut is_escaped = false;
    for (at, character) in quoted.char_indices() {
        match character {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            '"' => {
                let value = start + 1..start + 1 + at;
                let end = value.end + 1;
                return Some((value, end));
            }
            '{' | '}' => return None,
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::ZeroBasedPosition;

    /// The attributes at the start of `text` as `name=value`, and what follows
    /// them.
    fn read(text: &str) -> Option<(String, &str)> {
        let (found, end) = scan(text, 0)?;
        let found = found.into_iter().map(|written| {
            let value = &text[written.value];
            match written.name {
                AttributeName::Id => format!("#{value}"),
                AttributeName::Class => format!(".{value}"),
                AttributeName::Key(key) => format!("{key}={value}"),
            }
        });
        let found: Vec<_> = found.collect();
        Some((found.join("|"), &text[end..]))
    }

    #[test]
    fn test_scan_reads_ids_classes_and_keys() {
        // Given
        let cases = [
            ("{}", "", ""),
            ("{ #a .b\tc=d }x", "#a|.b|c=d", "x"),
            ("{.a.}", "", "none"),
            ("{.é-_:1\n.b}", ".é-_:1|.b", ""),
            ("{# . .a}", ".a", ""),
            ("{#a #b}", "#a|#b", ""),
            ("{class=\"a b\" id=c}", ".a b|#c", ""),
            ("{a=\"b c\"d=e}", "a=b c|d=e", ""),
            ("{a=\"\"}", "a=", ""),
            ("{a=\"b\\\"c\" d=\"\\}\"}", "a=b\\\"c|d=\\}", ""),
            ("{a=\"b\nc\"}", "a=b\nc", ""),
            ("{a-b:c_1=1-2:_}", "a-b:c_1=1-2:_", ""),
            ("{١=١}", "١=١", ""),
            ("{.a\u{a0}.b}", ".a|.b", ""),
        ];

        for (text, expected, rest) in cases {
            // When / Then
            let expected = (rest != "none").then(|| (expected.to_string(), rest));
            assert_eq!(read(text), expected, "{text}");
        }
    }

    #[test]
    fn test_scan_reads_nothing_else() {
        // Given
        let cases = [
            "",
            "{",
            "a",
            "{a}",
            "{a b=c}",
            "{a=}",
            "{a= b}",
            "{a=b.c}",
            "{a='b'}",
            "{.a",
            "{.a,b}",
            "{#a.b}",
            "{é=a}",
            "{a=\"b}",
            "{a=\"b{c\"}",
            "{{a}}",
            "{a=\"b",
            "{%",
            "{a=b",
            "{½=1}",
            "{ \u{a0}}",
        ];

        for text in cases {
            // When / Then
            assert_eq!(read(text), None, "{text}");
        }
        assert_eq!(scan("{}", 5), None);
    }

    #[test]
    fn test_scan_skips_comments() {
        // Given
        let cases = [
            ("{% a } %.b}c", ".b", "c"),
            ("{.a % b}c", ".a", "c"),
            ("{% a } b}c%", "none", ""),
            ("{% a } b%}c", "", "c"),
        ];

        for (text, expected, rest) in cases {
            // When / Then
            let expected = (expected != "none").then(|| (expected.to_string(), rest));
            assert_eq!(read(text), expected, "{text}");
        }
    }

    #[test]
    fn test_placed_has_the_value_without_its_quotation_marks() {
        // Given
        let text = r#"x{a="b\"\\\c"}"#;
        let (found, _) = scan(text, 1).expect("attributes");
        let place = |range: Range<usize>| {
            let position = |column| ZeroBasedPosition { line: 0, column };
            Some(ZeroBasedSpan {
                start: position(range.start),
                end: position(range.end),
            })
        };

        // When
        let placed: Vec<_> = found
            .iter()
            .filter_map(|written| written.clone().placed(text, place))
            .collect();

        // Then
        let [attribute] = &placed[..] else {
            panic!("one attribute: {placed:?}");
        };
        assert_eq!(attribute.name, AttributeName::Key("a".to_string()));
        assert_eq!(attribute.value, r#"b\"\\\c"#);
        assert_eq!(attribute.span, place(2..13).expect("a place"));
        assert_eq!(attribute.value_span, place(5..12).expect("a place"));
        assert_eq!(found[0].clone().placed(text, |_| None), None);
    }

    #[test]
    fn test_an_attribute_is_shown_as_short_as_it_can_be() {
        // Given
        let text = "{id=a class=\"b c\" d=\"e f\"}";
        let (found, _) = scan(text, 0).expect("attributes");
        let nowhere = ZeroBasedPosition { line: 0, column: 0 };
        let place = |_| {
            Some(ZeroBasedSpan {
                start: nowhere,
                end: nowhere,
            })
        };

        // When
        let shown = found
            .into_iter()
            .filter_map(|found| Some(found.placed(text, place)?.to_string()));

        // Then
        assert_eq!(shown.collect::<Vec<_>>(), ["#a", ".b c", "d=e f"]);
    }

    #[test]
    fn test_behind_space_skips_one_of_any_kind() {
        assert_eq!(["\u{a0} a", "a"].map(|text| behind_space(text, 0)), [2, 0]);
    }

    #[test]
    fn test_name_length_ends_at_a_space_or_brace() {
        // Given / When / Then
        assert_eq!(name_length("a-b }"), Some(3));
        assert_eq!(name_length("}"), Some(0));
        assert_eq!(name_length("a.b}"), None);
        assert_eq!(name_length("ab"), None);
        assert!(is_punctuation('.') && !is_punctuation(':') && !is_punctuation('é'));
    }

    #[test]
    fn test_value_and_key_end_at_other_characters() {
        // Given / When / Then
        assert_eq!(key_length("a-1:_.b"), 5);
        assert_eq!(value("a=b }", 2), Some((2..3, 3)));
        assert_eq!(value("a=\"b\"c", 2), Some((3..4, 5)));
        assert_eq!(value("a=\"b\\\"", 2), None);
    }
}
