//! The blocks of a document as text, in the form in which
//! `tests/spec/blocks.txt` and `tests/myst/` have what markdown-it-py
//! reads.

mod markup;

use markup::{Markup, attributes};
use regex::Regex;
use rinx_markdown::{
    Alignment, Attribute, Block, BlockKind, DefinitionList, Document, LinkDefinitions, List,
    ListKind, Syntax, Table, TableRow, Text, normalize_link,
};

/// One line per block of `document`, indented below the block around it, and
/// one per link definition. With the syntax of `markup`, that within each text is
/// on a line of its own, and destinations are written as in a page.
pub fn outline(document: &Document, markup: Option<Syntax>) -> Vec<String> {
    let mut definitions = LinkDefinitions::default();
    for found in &document.definitions {
        definitions.enter(found.clone());
    }
    let mut outline = Outline {
        markup: markup.map(|syntax| Markup {
            definitions,
            syntax,
        }),
        lines: Vec::new(),
    };
    outline.add_blocks(&document.blocks, false, 0);
    let mut lines = outline.lines;
    for found in &document.definitions {
        let title = found.title.as_ref().map_or("", |title| &title.text);
        let destination = if markup.is_some() {
            normalize_link(&found.destination)
        } else {
            found.destination.clone()
        };
        let parts = [found.label.as_str(), &destination, title].map(quoted);
        let (start, end) = (found.lines.start, found.lines.end);
        lines.push(format!("definition {start}-{end} {}", parts.join(" ")));
    }
    lines
}

struct Outline {
    /// How the markup within a text is written, if it is.
    markup: Option<Markup>,
    lines: Vec<String>,
}

impl Outline {
    /// Adds `blocks`, which stand inside `depth` others and, if
    /// `in_tight_list`, directly in an item of a tight list.
    fn add_blocks(&mut self, blocks: &[Block], in_tight_list: bool, depth: usize) {
        let mut given: Vec<Attribute> = Vec::new();
        for block in blocks {
            if let BlockKind::Attributes(found) = &block.kind {
                given.extend(found.iter().cloned());
                continue;
            }
            let (kind, text) = match &block.kind {
                BlockKind::Attributes(_) => unreachable!("handled above"),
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
                BlockKind::Environment(math) => {
                    let numbered = if math.is_numbered { " numbered" } else { "" };
                    (format!("amsmath{numbered}"), Some(&math.content))
                }
                BlockKind::Substitution(content) => {
                    (format!("substitution {}", quoted(content.text)), None)
                }
                BlockKind::Math(math) => {
                    let label = math
                        .label
                        .map(|label| format!(" {}", quoted(&dashed(label.text))));
                    let kind = format!("math{}", label.unwrap_or_default());
                    (kind, Some(&math.content))
                }
                BlockKind::BlockQuote(_) => ("quote".to_string(), None),
                BlockKind::Alert(found) => (format!("alert {:?}", found.kind).to_lowercase(), None),
                BlockKind::List(list) => (format!("list {}", marker(list.kind)), None),
                BlockKind::DefinitionList(_) => ("definitions".to_string(), None),
                BlockKind::Html(text) => ("html".to_string(), Some(text)),
                BlockKind::FrontMatter(found) => ("front_matter".to_string(), Some(&found.content)),
                BlockKind::Table(_) => ("table".to_string(), None),
                BlockKind::Comment(text) => ("comment".to_string(), Some(text)),
                BlockKind::BlockBreak(text) => (format!("break {}", quoted(text.text)), None),
                BlockKind::Target(label) => (format!("target {}", quoted(label.text)), None),
                BlockKind::Footnote(found) => {
                    (format!("footnote {}", quoted(found.label.text)), None)
                }
                BlockKind::TooDeep(text) => ("too deep".to_string(), Some(text)),
            };
            self.add(&kind, &block.lines, text, depth);
            if let Some(line) = self.lines.last_mut() {
                line.push_str(&attributes(&std::mem::take(&mut given)));
            }
            match &block.kind {
                BlockKind::Paragraph(text) | BlockKind::Heading { text, .. } => {
                    self.add_markup(text, depth);
                }
                BlockKind::BlockQuote(blocks) => self.add_blocks(blocks, false, depth + 1),
                BlockKind::Alert(found) => self.add_blocks(&found.blocks, false, depth + 1),
                BlockKind::Footnote(found) => self.add_blocks(&found.blocks, false, depth + 1),
                BlockKind::List(list) => self.add_items(list, depth + 1),
                BlockKind::DefinitionList(list) => self.add_definitions(list, depth + 1),
                BlockKind::Table(table) => {
                    for row in std::iter::once(&table.head).chain(&table.rows) {
                        self.add_row(row, table, depth + 1);
                    }
                }
                _ => {}
            }
        }
    }

    /// Adds the items of `list`, which stand inside `depth` blocks.
    fn add_items(&mut self, list: &List, depth: usize) {
        for item in &list.items {
            let task = item
                .task
                .map(|task| if task.is_done { " [x]" } else { " [ ]" });
            let kind = format!("item {}{}", item.marker.text, task.unwrap_or_default());
            self.add(&kind, &item.lines, None, depth);
            self.add_blocks(&item.blocks, list.tight, depth + 1);
        }
    }

    /// Adds the terms of `list`, which stand inside `depth` blocks, and their
    /// definitions. The plugin does not say where these start.
    fn add_definitions(&mut self, list: &DefinitionList, depth: usize) {
        let indentation = " ".repeat(depth);
        for item in &list.items {
            let line = item.term.lines().first().map_or(0, |line| line.slice.line);
            let term = quoted(&item.term.joined());
            self.lines.push(format!("{indentation}term {line} {term}"));
            self.add_markup(&item.term, depth);
            for definition in &item.definitions {
                let end = definition.lines.end;
                self.lines.push(format!("{indentation}definition -{end}"));
                self.add_blocks(&definition.blocks, list.tight, depth + 1);
            }
        }
    }

    /// Adds `row` of `table`, with a cell for each column.
    fn add_row(&mut self, row: &TableRow, table: &Table, depth: usize) {
        let lines = row.line..row.line + 1;
        self.add("row", &lines, None, depth);
        let empty = Text::default();
        for (index, alignment) in table.alignments.iter().enumerate() {
            let kind = match alignment {
                None => "cell",
                Some(Alignment::Left) => "cell left",
                Some(Alignment::Center) => "cell center",
                Some(Alignment::Right) => "cell right",
            };
            let cell = row.cells.get(index).unwrap_or(&empty);
            self.add(kind, &lines, Some(cell), depth + 1);
            self.add_markup(cell, depth + 1);
        }
    }

    /// Adds the line for one block.
    fn add(
        &mut self,
        kind: &str,
        covered: &std::ops::Range<usize>,
        text: Option<&Text>,
        depth: usize,
    ) {
        let text = text.map_or(String::new(), |text| format!(" {}", quoted(&text.joined())));
        self.lines.push(format!(
            "{}{kind} {}-{}{text}",
            " ".repeat(depth),
            covered.start,
            covered.end
        ));
    }

    /// Adds the markup within `text`, the text of the block added last.
    fn add_markup(&mut self, text: &Text, depth: usize) {
        if let Some(markup) = &self.markup {
            let line = format!("{}= {}", " ".repeat(depth), markup.outline(text));
            self.lines.push(line.trim_end().to_string());
        }
    }
}

/// The marker of a list's first item, its number without leading zeros.
fn marker(kind: ListKind) -> String {
    match kind {
        ListKind::Bullet(bullet) => bullet.as_char().to_string(),
        ListKind::Ordered { start, delimiter } => format!("{start}{}", delimiter.as_char()),
    }
}

/// `label` with a dash in place of each piece of whitespace, as the plugin
/// `dollarmath` gives it.
fn dashed(label: &str) -> String {
    let whitespace = Regex::new(r"[\s\x1c-\x1f]+").expect("a pattern");
    whitespace.replace_all(label, "-").into_owned()
}

/// `text` as a JSON string.
fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}
