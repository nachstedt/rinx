//! The blocks of a document as text, in the form in which
//! `tests/spec/blocks.txt` has what markdown-it-py reads.

use rinx_markdown::{Block, BlockKind, Document, List, ListKind, Text};

/// One line per block of `document`, indented below the block around it, and
/// one per link definition.
pub fn outline(document: &Document) -> Vec<String> {
    let mut lines = Vec::new();
    add_blocks(&document.blocks, false, 0, &mut lines);
    for found in &document.definitions {
        let title = found.title.as_ref().map_or("", |title| &title.text);
        let parts = [found.label.as_str(), &found.destination, title].map(quoted);
        let (start, end) = (found.lines.start, found.lines.end);
        lines.push(format!("definition {start}-{end} {}", parts.join(" ")));
    }
    lines
}

/// Adds `blocks`, which stand inside `depth` others and, if `in_tight_list`,
/// directly in an item of a tight list.
fn add_blocks(blocks: &[Block], in_tight_list: bool, depth: usize, lines: &mut Vec<String>) {
    for block in blocks {
        let (kind, text) = match &block.kind {
            BlockKind::Paragraph(text) if in_tight_list => ("text".to_string(), Some(text)),
            BlockKind::Paragraph(text) => ("paragraph".to_string(), Some(text)),
            BlockKind::Heading { level, text } => {
                (format!("heading{}", level.number()), Some(text))
            }
            BlockKind::ThematicBreak => ("hr".to_string(), None),
            BlockKind::IndentedCode(text) => ("code".to_string(), Some(text)),
            BlockKind::Fence(fence) => {
                let opening = quoted(&format!("{}{}", fence.marker.text, fence.info.text));
                (format!("fence {opening}"), Some(&fence.content))
            }
            BlockKind::BlockQuote(_) => ("quote".to_string(), None),
            BlockKind::List(list) => (format!("list {}", marker(list.kind)), None),
            BlockKind::Html(text) => ("html".to_string(), Some(text)),
            BlockKind::TooDeep(text) => ("too deep".to_string(), Some(text)),
        };
        add(&kind, &block.lines, text, depth, lines);
        match &block.kind {
            BlockKind::BlockQuote(blocks) => add_blocks(blocks, false, depth + 1, lines),
            BlockKind::List(list) => add_items(list, depth + 1, lines),
            _ => {}
        }
    }
}

/// Adds the items of `list`, which stand inside `depth` blocks.
fn add_items(list: &List, depth: usize, lines: &mut Vec<String>) {
    for item in &list.items {
        let kind = format!("item {}", item.marker.text);
        add(&kind, &item.lines, None, depth, lines);
        add_blocks(&item.blocks, list.tight, depth + 1, lines);
    }
}

/// Adds the line for one block.
fn add(
    kind: &str,
    covered: &std::ops::Range<usize>,
    text: Option<&Text>,
    depth: usize,
    lines: &mut Vec<String>,
) {
    let text = text.map_or(String::new(), |text| format!(" {}", quoted(&text.joined())));
    lines.push(format!(
        "{}{kind} {}-{}{text}",
        " ".repeat(depth),
        covered.start,
        covered.end
    ));
}

/// The marker of a list's first item, its number without leading zeros.
fn marker(kind: ListKind) -> String {
    match kind {
        ListKind::Bullet(bullet) => bullet.as_char().to_string(),
        ListKind::Ordered { start, delimiter } => format!("{start}{}", delimiter.as_char()),
    }
}

/// `text` as a JSON string.
fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}
