//! The YAML at the head of a document, whose values are its metadata.
//!
//! MyST-Parser makes a field list of it (`render_front_matter`), which docutils
//! and Sphinx then read as they read one in reStructuredText. `front_matter`
//! reads the YAML itself.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use rinx_ast::{Diagnostic, DiagnosticCode, Directive, InlineNode, Node};
use rinx_markdown::{Block, FrontMatter, Text, ZeroBasedPosition};

use super::blocks::Lowering;
use super::inlines::read_markdown_text;
use super::page_head::{SETTINGS_KEY, SUBSTITUTIONS_KEY};
use super::refused::delimited;
use super::title_heading::TITLE_KEY;
use crate::blocks::{is_displayed, unsupported_in_markdown};
use crate::context::ParseCtx;
use crate::document_head::DocumentHead;
use crate::expansion_budget::ExpansionBudget;
use crate::front_matter::{
    Measured, NoText, YamlError, YamlMapping, YamlNode, YamlValue, excerpt, scalar_text,
};
use crate::inline::{SourceMap, shown_nodes};

/// The keys that set up MyST-Parser as those below `myst` do, and that this
/// build does not know what to do with yet.
const UNSUPPORTED_KEYS: &[&str] = &["html_meta"];

/// The keys that say nothing about the document: the settings of MyST-Parser,
/// which are read before the text is, and those of `MyST-NB`.
const PASSED_OVER_KEYS: &[&str] = &[SETTINGS_KEY, SUBSTITUTIONS_KEY, "mystnb"];

impl Lowering<'_, '_> {
    /// Reads `front_matter`, which is `block`, into `head`. The nodes are those
    /// of what the page shows: an abstract, a dedication and what is refused.
    pub(super) fn read_front_matter(
        &mut self,
        block: &Block,
        front_matter: &FrontMatter,
        head: &DocumentHead,
        ctx: &ParseCtx<'_>,
    ) -> Vec<Node> {
        // Nothing was read of an included file's, which is left out.
        let Some(yaml) = self.front_matter.take() else {
            return Vec::new();
        };
        let content = &front_matter.content;
        let mut reader = FieldReader {
            content,
            starts: BTreeSet::new(),
            quoted: BTreeSet::new(),
            nodes: Vec::new(),
        };
        let beside = front_matter.after_opening.trimmed_start();
        if !beside.text.trim_end().is_empty() {
            let refusal = Refusal {
                code: DiagnosticCode::FrontMatterDropped,
                message: "the text beside the dashes above front matter is left out".to_string(),
                at: beside.start(),
            };
            let source = beside.text.trim_end().to_string();
            let quoted = beside.line..beside.line + 1;
            let node = self.refusal(refusal, source, quoted, ctx);
            reader.nodes.push(node);
        }
        let (code, message, at) = match yaml {
            Ok(YamlNode {
                value: YamlValue::Mapping(mapping),
                ..
            }) => {
                let fields = self.fields(&mapping, &mut reader, ctx);
                self.state.substitutions.set_metadata(&fields);
                let is_heading = ctx.myst_config().title_to_header;
                let title = fields.get(TITLE_KEY).filter(|_| is_heading).cloned();
                if !fields.is_empty() {
                    head.end_with_fields(fields);
                }
                let mut nodes = reader.nodes;
                if let Some(title) = title {
                    nodes.extend(self.title_heading(&title, &mapping, content, ctx));
                }
                return nodes;
            }
            Ok(YamlNode {
                value: YamlValue::Null,
                ..
            }) => {
                self.diagnostics.push(Diagnostic::at(
                    DiagnosticCode::FrontMatterNotAMapping,
                    "the front matter is empty",
                    self.lines.rest_of_line(block.start(), ctx),
                ));
                return reader.nodes;
            }
            Ok(YamlNode { start, .. }) => (
                DiagnosticCode::FrontMatterNotAMapping,
                "the front matter holds no 'name: value'; shown as written".to_string(),
                start,
            ),
            Err(YamlError { message, at }) => (
                DiagnosticCode::FrontMatterInvalidYaml,
                format!("the front matter is not valid YAML: {message}; shown as written"),
                at,
            ),
        };
        let at = place_in(content, at).unwrap_or_else(|| block.start());
        let refusal = Refusal { code, message, at };
        let source = front_matter_source(front_matter);
        let node = self.refusal(refusal, source, block.lines.clone(), ctx);
        reader.nodes.push(node);
        reader.nodes
    }

    /// `front_matter`, which is `block`, in a list item on the first line. There
    /// it says nothing about the document.
    pub(super) fn front_matter_of_item(
        &mut self,
        block: &Block,
        front_matter: &FrontMatter,
        ctx: &ParseCtx<'_>,
    ) -> Node {
        self.refused(
            block,
            front_matter_source(front_matter),
            DiagnosticCode::FrontMatterDropped,
            "front matter in a list item is not that of the document; shown as written".to_string(),
            ctx,
        )
    }

    /// The fields `mapping` holds, by name. What the page shows is left in
    /// `reader`.
    fn fields(
        &mut self,
        mapping: &YamlMapping,
        reader: &mut FieldReader<'_>,
        ctx: &ParseCtx<'_>,
    ) -> BTreeMap<String, String> {
        let keys = mapping.pairs().iter();
        reader.starts = keys.map(|(key, _)| key.start.line).collect();
        let mut budget = ExpansionBudget::default();
        let mut fields = BTreeMap::new();
        for (key, value) in mapping.pairs() {
            let name = field_name(&key.value);
            if PASSED_OVER_KEYS.contains(&name.as_str()) {
                continue;
            }
            let read = if UNSUPPORTED_KEYS.contains(&name.as_str()) {
                let subject = format!("the front matter key '{name}' is");
                Err((
                    DiagnosticCode::MarkdownUnsupported,
                    unsupported_in_markdown(&subject),
                ))
            } else {
                read_field(&name, &value.value, &mut budget)
                    .map_err(|message| (DiagnosticCode::FrontMatterDropped, message))
            };
            match read {
                Ok(text) => {
                    if is_displayed(&name) && !text.is_empty() && value.value != YamlValue::Null {
                        let shown = displayed_field(&name, &text, value, reader.content, ctx);
                        let lines = reader.lines_of(key);
                        reader.nodes.push(self.placed(shown, lines, ctx));
                    }
                    fields.insert(name, text);
                }
                Err((code, message)) => {
                    let at = place_in(reader.content, key.start).unwrap_or(key.start);
                    let refusal = Refusal { code, message, at };
                    let lines = reader.lines_of(key);
                    if reader.quoted.insert(lines.start) {
                        let source = self.lines.block_text(lines.clone(), 0);
                        let node = self.refusal(refusal, source, lines, ctx);
                        reader.nodes.push(node);
                    } else {
                        self.report(refusal, ctx);
                    }
                }
            }
        }
        fields
    }

    /// The block showing `source`, written on `lines`, and the report of why it
    /// has no effect.
    fn refusal(
        &mut self,
        refusal: Refusal,
        source: String,
        lines: Range<usize>,
        ctx: &ParseCtx<'_>,
    ) -> Node {
        let message = refusal.message.clone();
        self.report(refusal, ctx);
        let node = Node::directive(Directive::RefusedSource { source, message });
        self.placed(node, lines, ctx)
    }

    /// Reports `refusal` in the text being lowered.
    pub(super) fn report(&mut self, refusal: Refusal, ctx: &ParseCtx<'_>) {
        let Refusal { code, message, at } = refusal;
        let line = self.lines.rest_of_line(at, ctx);
        self.diagnostics.push(Diagnostic::at(code, message, line));
    }

    /// `node`, placed at `lines`.
    fn placed(&self, mut node: Node, lines: Range<usize>, ctx: &ParseCtx<'_>) -> Node {
        let start = ZeroBasedPosition {
            line: lines.start,
            column: 0,
        };
        if let Some(slot) = node.block_mut() {
            *slot = ctx.record_block_lines(self.lines.extent(start, lines.end, ctx));
        }
        node
    }
}

/// Why a piece of front matter has no effect.
pub(super) struct Refusal {
    pub(super) code: DiagnosticCode,
    pub(super) message: String,
    /// Where in the text being lowered.
    pub(super) at: ZeroBasedPosition,
}

/// What reading the fields of one front matter goes by and makes.
struct FieldReader<'t> {
    content: &'t Text<'t>,
    /// The lines of the YAML its keys start on.
    starts: BTreeSet<usize>,
    /// The lines from which on something is quoted already: many keys may be on
    /// one line.
    quoted: BTreeSet<usize>,
    /// What the page shows.
    nodes: Vec<Node>,
}

impl FieldReader<'_> {
    /// The lines of the text being lowered that hold the field of `key`: down to
    /// the next line another one starts on.
    fn lines_of(&self, key: &YamlNode) -> Range<usize> {
        let first = self.content.lines().first();
        let above = first.map_or(0, |line| line.slice.line);
        let start = key.start.line;
        let end = self.starts.range(start + 1..).next().copied();
        above + start..above + end.unwrap_or(self.content.lines().len())
    }
}

/// `front_matter` as it was written.
fn front_matter_source(front_matter: &FrontMatter) -> String {
    delimited(
        [front_matter.opening, front_matter.after_opening],
        &front_matter.content,
        front_matter.closing.as_ref(),
    )
}

/// Where `position` of the YAML `content` is in the text it stands in: at the
/// end of the YAML, for one behind it. `None` when there are no lines.
pub(super) fn place_in(content: &Text, position: ZeroBasedPosition) -> Option<ZeroBasedPosition> {
    let lines = content.lines();
    if let Some(line) = lines.get(position.line) {
        let start = line.slice.start();
        return Some(ZeroBasedPosition {
            column: start.column + position.column,
            ..start
        });
    }
    let last = lines.last()?.slice;
    Some(ZeroBasedPosition {
        line: last.line,
        column: last.column + last.text.trim_end().chars().count(),
    })
}

/// The text of the field `name` with this `value`, or why it has none.
fn read_field(
    name: &str,
    value: &YamlValue,
    budget: &mut ExpansionBudget,
) -> Result<String, String> {
    let Some(value) = Measured::new(value, budget) else {
        return Err(dropped_field_message(name, "is too large"));
    };
    value.text().map_err(|reason| {
        let reason = match reason {
            NoText::HoldsItself => "holds itself",
            NoText::DateAsKey => "has a date as the name of a value",
        };
        dropped_field_message(name, reason)
    })
}

/// What the field `name` is reported with, `reason` saying why it is left out.
fn dropped_field_message(name: &str, reason: &str) -> String {
    let name = excerpt(name);
    format!("the front matter field '{name}' {reason}; shown as written")
}

/// The name of the field with this `key`: what Python's `str()` makes of it.
pub(super) fn field_name(key: &YamlValue) -> String {
    match key {
        YamlValue::Null => "None".to_string(),
        // Nothing that holds others can be a key.
        _ => scalar_text(key).unwrap_or_default(),
    }
}

/// The field `name` with this `text`, the one of `value` in `content`, as the
/// page shows it: like a field list is shown while there is none.
fn displayed_field(
    name: &str,
    text: &str,
    value: &YamlNode,
    content: &Text,
    ctx: &ParseCtx<'_>,
) -> Node {
    let map = value_places(text, value.start, content);
    let mut nodes = read_markdown_text(text.trim_end(), &map, ctx);
    let label = format!(":{name}: ");
    if let Some(InlineNode::Text(first)) = nodes.first_mut() {
        first.insert_str(0, &label);
    } else {
        nodes.insert(0, InlineNode::Text(label));
    }
    Node::paragraph(shown_nodes(nodes, ctx))
}

/// Where the lines of `text` stand, a value written in `content` from `start`
/// on. When one is written otherwise than it reads, such as with an escape or
/// over two lines, all of the text is at `start`.
fn value_places(text: &str, start: ZeroBasedPosition, content: &Text) -> SourceMap {
    let mut map = SourceMap::none();
    let mut line_index = start.line;
    // In bytes of that line, which are looked through once.
    let mut from = content.lines().get(line_index).map_or(0, |line| {
        let text = line.slice.text;
        let start = text.char_indices().nth(start.column);
        start.map_or(text.len(), |(offset, _)| offset)
    });
    let mut offset = 0;
    for line in text.split('\n') {
        let written = line.trim_start();
        let written_offset = offset + line.len() - written.len();
        offset += line.len() + 1;
        if written.is_empty() {
            continue;
        }
        loop {
            let Some(source) = content.lines().get(line_index).map(|line| line.slice) else {
                let start = place_in(content, start).unwrap_or(start);
                return SourceMap::single_line("", start.line, start.column);
            };
            let rest = &source.text[from..];
            // A folded text is longer than any line, and looking for it takes as long
            // as it is even in a short one.
            let found = (written.len() <= rest.len()).then(|| rest.find(written));
            if let Some(found) = found.flatten() {
                let column = source.text[..from + found].chars().count();
                map.push(written_offset, written, source.line, source.column + column);
                // The next line of the value is on a line below.
                line_index += 1;
                from = 0;
                break;
            }
            line_index += 1;
            from = 0;
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use rinx_markdown::{BlockKind, Document, Options};

    use super::*;
    use crate::front_matter::read_yaml;

    const fn at(line: usize, column: usize) -> ZeroBasedPosition {
        ZeroBasedPosition { line, column }
    }

    /// The front matter `text` starts with.
    fn front_matter(text: &str) -> FrontMatter<'_> {
        let Document { mut blocks, .. } = rinx_markdown::parse(text, &Options::myst(4));
        match blocks.remove(0).kind {
            BlockKind::FrontMatter(front_matter) => front_matter,
            kind => panic!("front matter: {kind:?}"),
        }
    }

    #[test]
    fn test_front_matter_source_is_what_was_written() {
        for text in ["---\na: b\n\n c\n---", "---- x\n...", "---\n- a\n-----"] {
            // Given / When / Then
            assert_eq!(front_matter_source(&front_matter(text)), text);
        }
    }

    #[test]
    fn test_place_in_ends_with_the_yaml() {
        // Given
        let found = front_matter("---\na\n  éb \n---\n");

        // When / Then
        assert_eq!(place_in(&found.content, at(1, 3)), Some(at(2, 3)));
        assert_eq!(place_in(&found.content, at(2, 0)), Some(at(2, 4)));
        assert_eq!(place_in(&front_matter("---\n---").content, at(0, 0)), None);
    }

    #[test]
    fn test_lines_of_a_field_go_down_to_the_next() {
        // Given — keys on the first, second and fourth line of the YAML
        let found = front_matter("---\na: 1\nb:\n  c\nd: e\n\n---\n");
        let reader = FieldReader {
            content: &found.content,
            starts: BTreeSet::from([0, 1, 3]),
            quoted: BTreeSet::new(),
            nodes: Vec::new(),
        };

        // When
        let lines = [0, 1, 3].map(|line| {
            reader.lines_of(&YamlNode {
                value: YamlValue::Null,
                start: at(line, 0),
            })
        });

        // Then
        assert_eq!(lines, [1..2, 2..4, 4..6]);
    }

    #[test]
    fn test_read_field_refuses_what_is_too_large() {
        // Given
        let mut budget = ExpansionBudget::default();
        let levels = (1..20).map(|level| format!(", &a{level} [*a{0}, *a{0}]", level - 1));
        let bomb = format!("[&a0 [x]{}]", levels.collect::<String>());
        let bomb = read_yaml(&bomb).expect("YAML").value;
        let long = YamlValue::Text("x".repeat(9 * 1024 * 1024).into());

        // When / Then
        assert_eq!(
            read_field("a", &bomb, &mut budget),
            Err("the front matter field 'a' is too large; shown as written".to_string())
        );
        assert!(read_field("a", &long, &mut budget).is_ok());
        assert!(read_field("a", &long, &mut budget).is_err());
        assert_eq!(
            read_field("a", &YamlValue::Bool(true), &mut budget).as_deref(),
            Ok("True")
        );
    }

    #[test]
    fn test_read_field_says_what_a_value_has_that_no_text_can_say() {
        // Given
        let read = |yaml: &str| {
            let value = read_yaml(yaml).expect("YAML").value;
            read_field("a", &value, &mut ExpansionBudget::default())
        };

        // When / Then
        assert_eq!(
            read("&a [*a]"),
            Err(dropped_field_message("a", "holds itself"))
        );
        assert_eq!(
            read("{2024-01-01: b}"),
            Err(dropped_field_message(
                "a",
                "has a date as the name of a value"
            ))
        );
    }

    #[test]
    fn test_dropped_field_message_cuts_a_long_name() {
        // Given / When / Then
        assert!(dropped_field_message(&"a".repeat(5000), "b").len() < 150);
    }

    #[test]
    fn test_field_name_is_that_of_python() {
        // Given / When / Then
        assert_eq!(field_name(&YamlValue::Null), "None");
        assert_eq!(field_name(&YamlValue::Bool(true)), "True");
        assert_eq!(field_name(&YamlValue::Text("a".into())), "a");
    }

    #[test]
    fn test_value_places_finds_each_line_of_a_value() {
        // Given — how the value is written, a byte of it, and where that is
        let cases = [
            ("---\na: b *c*\n---", 2, (1, 5)),
            ("---\na: 'é b'\n---", 3, (1, 6)),
            ("---\na: |\n  b\n\n   c\n---", 4, (4, 3)),
            // Not written as it reads
            ("---\na: \"b\\tc\"\n---", 2, (1, 3)),
            ("---\na: >\n  b\n  c\n---", 2, (1, 3)),
        ];

        for (text, offset, (line, column)) in cases {
            let found = front_matter(text);
            let yaml = read_yaml(&found.content.joined()).expect("YAML");
            let YamlValue::Mapping(mapping) = &yaml.value else {
                panic!("a mapping");
            };
            let (_, value) = &mapping.pairs()[0];
            let value_text = scalar_text(&value.value).expect("a text");

            // When
            let places = value_places(&value_text, value.start, &found.content);

            // Then
            let ctx = ParseCtx::default();
            let place = places.position(offset, &ctx).expect("a place").position;
            let expected = ctx.position(line, column).expect("a place").position;
            assert_eq!(place, expected, "{text}");
        }
    }

    #[test]
    fn test_displayed_field_has_its_name_before_the_text() {
        // Given
        let found = front_matter("---\nabstract: b\n---");
        let value = YamlNode {
            value: YamlValue::Null,
            start: at(0, 10),
        };
        let shown = |text| {
            let ctx = ParseCtx::default();
            match displayed_field("abstract", text, &value, &found.content, &ctx) {
                Node::Paragraph { content, .. } => content,
                node => panic!("a paragraph: {node:?}"),
            }
        };
        let text = |text: &str| InlineNode::Text(text.to_string());

        // When / Then
        assert_eq!(shown("b\n"), [text(":abstract: b")]);
        assert_eq!(
            shown("*b*"),
            [text(":abstract: "), InlineNode::Emphasis(vec![text("b")])]
        );
    }
}
