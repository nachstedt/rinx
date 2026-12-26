//! What the tests of the block rules share.

use super::state::State;
use super::tokenize::parse;
use crate::attributes::Attribute;
use crate::options::{Options, Syntax};
use crate::text::{Slice, Text};
use crate::tree::{Alert, Block, BlockKind, DefinitionList, Footnote, ListKind, TableRow};

/// How deep blocks may nest in the tests, unless one is about that.
pub(super) const NESTING: usize = 32;

/// The state before the first line of `text`, read as `MyST`.
pub(super) fn state(text: &str) -> State<'_> {
    State::new(text, &Options::myst(NESTING))
}

/// A piece of a line of the source.
pub(super) const fn slice(line: usize, column: usize, text: &str) -> Slice<'_> {
    Slice { line, column, text }
}

/// The blocks and definitions of `text`, one per line, each indented below
/// the block around it, with the lines it covers and its text.
pub(super) fn outline(text: &str) -> Vec<String> {
    outline_with(text, Syntax::MYST)
}

/// The same for `text` read with `syntax`.
pub(super) fn outline_with(text: &str, syntax: Syntax) -> Vec<String> {
    let options = Options {
        syntax,
        ..Options::myst(NESTING)
    };
    let document = parse(text, &options);
    let mut outline = Vec::new();
    add_blocks(&document.blocks, 0, &mut outline);
    for found in &document.definitions {
        let (label, lines) = (found.label.as_str(), &found.lines);
        outline.push(format!(
            "definition {label} {}-{} {:?}",
            lines.start, lines.end, found.destination
        ));
    }
    outline
}

/// `found` in one line.
fn short(found: &[Attribute]) -> String {
    let found: Vec<_> = found.iter().map(ToString::to_string).collect();
    found.join(" ")
}

/// Adds `blocks`, which stand inside `depth` others.
fn add_blocks(blocks: &[Block], depth: usize, outline: &mut Vec<String>) {
    for block in blocks {
        let lines = format!("{}-{}", block.lines.start, block.lines.end);
        let with_text = |name: &str, text: &Text| format!("{name} {lines} {:?}", text.joined());
        let line = match &block.kind {
            BlockKind::Paragraph(text) => with_text("paragraph", text),
            BlockKind::Heading { level, text } => {
                with_text(&format!("heading{}", level.number()), text)
            }
            BlockKind::ThematicBreak => format!("hr {lines}"),
            BlockKind::IndentedCode(text) => with_text("code", text),
            BlockKind::Fence(fence) => {
                with_text(&format!("fence {:?}", fence.info.text), &fence.content)
            }
            BlockKind::Environment(math) => {
                let kind = if math.is_numbered {
                    "amsmath numbered"
                } else {
                    "amsmath"
                };
                with_text(kind, &math.content)
            }
            BlockKind::Substitution(content) => {
                format!("substitution {lines} {:?}", content.text)
            }
            BlockKind::Math(math) => {
                let label = math.label.map(|label| format!(" ({})", label.text));
                with_text("math", &math.content) + &label.unwrap_or_default()
            }
            BlockKind::BlockQuote(_) => format!("quote {lines}"),
            BlockKind::Alert(found) => {
                format!("alert {:?} {:?} {lines}", found.kind, found.marker.text)
            }
            BlockKind::List(list) => {
                let marker = match list.kind {
                    ListKind::Bullet(bullet) => bullet.as_char().to_string(),
                    ListKind::Ordered { start, delimiter } => {
                        format!("{start}{}", delimiter.as_char())
                    }
                };
                let spacing = if list.tight { "tight" } else { "loose" };
                format!("list {marker} {spacing} {lines}")
            }
            BlockKind::DefinitionList(list) => {
                let spacing = if list.tight { "tight" } else { "loose" };
                format!("definitions {spacing} {lines}")
            }
            BlockKind::Html(text) => with_text("html", text),
            BlockKind::FrontMatter(found) => with_text("front matter", &found.content),
            BlockKind::Table(table) => {
                let cells = |row: &TableRow| {
                    let cells: Vec<_> = row.cells.iter().map(Text::joined).collect();
                    format!(" {cells:?}")
                };
                let rows = std::iter::once(&table.head).chain(&table.rows);
                format!("table {lines}{}", rows.map(cells).collect::<String>())
            }
            BlockKind::Comment(text) => with_text("comment", text),
            BlockKind::BlockBreak(text) => format!("break {lines} {:?}", text.text),
            BlockKind::Target(label) => format!("target {lines} {:?}", label.text),
            BlockKind::Attributes(found) => format!("attributes {lines} {}", short(found)),
            BlockKind::Footnote(found) => format!("footnote {:?} {lines}", found.label.text),
            BlockKind::TooDeep(text) => with_text("too deep", text),
        };
        outline.push(" ".repeat(depth) + &line);
        match &block.kind {
            BlockKind::BlockQuote(blocks)
            | BlockKind::Alert(Alert { blocks, .. })
            | BlockKind::Footnote(Footnote { blocks, .. }) => {
                add_blocks(blocks, depth + 1, outline);
            }
            BlockKind::List(list) => {
                for item in &list.items {
                    let lines = &item.lines;
                    let task = item.task.map(|task| format!(" {}", task.marker.text));
                    outline.push(format!(
                        "{}item {}-{}{}",
                        " ".repeat(depth + 1),
                        lines.start,
                        lines.end,
                        task.unwrap_or_default()
                    ));
                    add_blocks(&item.blocks, depth + 2, outline);
                }
            }
            BlockKind::DefinitionList(list) => add_definitions(list, depth + 1, outline),
            _ => {}
        }
    }
}

/// Adds the terms of `list`, which stand inside `depth` blocks, and their
/// definitions.
fn add_definitions(list: &DefinitionList, depth: usize, outline: &mut Vec<String>) {
    let indentation = " ".repeat(depth);
    for item in &list.items {
        outline.push(format!("{indentation}term {:?}", item.term.joined()));
        for found in &item.definitions {
            let (marker, lines) = (found.marker.text, &found.lines);
            outline.push(format!(
                "{indentation}definition {marker} {}-{}",
                lines.start, lines.end
            ));
            add_blocks(&found.blocks, depth + 1, outline);
        }
    }
}
