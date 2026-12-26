//! Checks that every piece of a tree is the text of the source at the place
//! it says.

mod inlines;

use rinx_markdown::{
    Block, BlockKind, DefinitionList, Document, FrontMatter, LinkDefinitions, Slice, Syntax, Table,
    Text, TextLine, ZeroBasedPosition, ZeroBasedSpan,
};

/// Panics unless all of `document`, which was read from `source`, stands where
/// it says, and so does the markup within its text, read in `syntax`.
pub fn assert_stands_in(source: &str, document: &Document, syntax: Syntax) {
    let mut definitions = LinkDefinitions::default();
    for found in &document.definitions {
        definitions.enter(found.clone());
    }
    let source = Source {
        lines: source.split('\n').collect(),
        definitions,
        syntax,
    };
    for block in &document.blocks {
        source.check_block(block);
    }
    for &refused in &document.refused_destinations {
        source.check_span(refused, "", &(0..source.lines.len()));
        assert!(refused.start < refused.end, "{refused:?}");
    }
    for found in &document.definitions {
        source.check_span(found.label_span, "", &found.lines);
        source.check_span(found.destination_span, "", &found.lines);
        if let Some(title) = &found.title {
            let quote = source.from(title.span.start).chars().next();
            assert!(matches!(quote, Some('"' | '\'' | '(')), "{found:?}");
            source.check_span(title.span, "\"')", &found.lines);
        }
    }
}

/// What the pieces of a document are held against.
struct Source<'a> {
    /// The lines of the source.
    lines: Vec<&'a str>,
    /// The link definitions of the document.
    definitions: LinkDefinitions,
    syntax: Syntax,
}

impl<'a> Source<'a> {
    /// The rest of the line at `position`.
    fn from(&self, position: ZeroBasedPosition) -> &'a str {
        let line = self.lines[position.line];
        let columns = line.chars().count();
        assert!(position.column <= columns, "{position:?} is past {line:?}");
        let mut characters = line.chars();
        for _ in 0..position.column {
            characters.next();
        }
        characters.as_str()
    }

    /// Checks that `span` lies on `lines` in the right order, and ends after
    /// one of the characters `last`, if there are any.
    fn check_span(&self, span: ZeroBasedSpan, last: &str, lines: &std::ops::Range<usize>) {
        assert!(span.start <= span.end, "{span:?}");
        assert!(lines.contains(&span.start.line) && lines.contains(&span.end.line));
        let (_, end) = (self.from(span.start), self.from(span.end));
        let line = self.lines[span.end.line];
        let before = line[..line.len() - end.len()].chars().next_back();
        assert!(last.is_empty() || before.is_some_and(|it| last.contains(it)));
    }

    fn check_block(&self, block: &Block) {
        assert!(block.lines.start < block.lines.end, "{block:?}");
        let first = self.from(block.start()).chars().next();
        assert!(first.is_some_and(|it| !" \t".contains(it)), "{block:?}");
        match &block.kind {
            BlockKind::Paragraph(text) | BlockKind::Heading { text, .. } => {
                self.check_text(text);
                self.check_inlines(text);
            }
            BlockKind::IndentedCode(text) | BlockKind::Html(text) | BlockKind::TooDeep(text) => {
                self.check_text(text);
            }
            BlockKind::ThematicBreak => {}
            BlockKind::FrontMatter(found) => {
                assert_eq!(block.start(), found.opening.start());
                self.check_front_matter(found);
            }
            BlockKind::Table(table) => {
                let lines = table.rows.iter().map(|row| row.line);
                assert!(lines.eq(block.lines.start + 2..block.lines.end));
                assert_eq!(table.head.line, block.lines.start);
                self.check_table(table);
            }
            BlockKind::Comment(text) => {
                self.check_text(text);
                assert_eq!(text.lines().len(), block.lines.len());
                for line in text.lines() {
                    self.check_between("%", line.slice, "");
                }
            }
            BlockKind::BlockBreak(text) => {
                assert_eq!(first, Some('+'));
                self.check_slice(*text);
            }
            BlockKind::Attributes(found) => {
                assert_eq!(block.lines.len(), 1);
                let line = self.from(block.start()).trim_end_matches([' ', '\t']);
                assert!(line.starts_with('{') && line.ends_with('}'), "{line}");
                self.check_attributes(found);
            }
            BlockKind::Target(label) => self.check_between("(", *label, ")="),
            BlockKind::Footnote(found) => {
                self.check_between("[^", found.label, "]:");
                self.check_blocks(&found.blocks);
            }
            BlockKind::Fence(fence) => {
                assert_eq!(block.start(), fence.marker.start());
                self.check_slice(fence.marker);
                self.check_slice(fence.info);
                self.check_text(&fence.content);
                if let Some(closing) = fence.closing {
                    self.check_slice(closing);
                }
            }
            BlockKind::Environment(math) => {
                assert!(self.from(block.start()).starts_with("\\begin{"));
                assert_eq!(math.content.lines().len(), block.lines.len());
                self.check_text(&math.content);
            }
            BlockKind::Substitution(content) => {
                // Python counts more characters as whitespace than Markdown.
                let is_space = |it: char| it.is_whitespace() || ('\x1c'..='\x1f').contains(&it);
                let written = self.from(block.start());
                assert!(written.trim_start_matches(is_space).starts_with("{{"));
                self.check_slice(*content);
            }
            BlockKind::Math(math) => {
                assert!(self.from(block.start()).starts_with("$$"));
                assert_eq!(math.content.lines().len(), block.lines.len());
                self.check_text(&math.content);
                if let Some(label) = math.label {
                    assert_eq!(label.line, block.lines.end - 1);
                    self.check_between("(", label, ")");
                }
            }
            BlockKind::BlockQuote(blocks) => {
                assert_eq!(first, Some('>'));
                self.check_blocks(blocks);
            }
            BlockKind::Alert(found) => {
                assert_eq!(first, Some('>'));
                self.check_between("", found.marker, "");
                assert!(found.marker.text.starts_with("[!") && found.marker.text.ends_with(']'));
                self.check_blocks(&found.blocks);
            }
            BlockKind::List(list) => {
                assert_eq!(block.start(), list.items[0].marker.start());
                for item in &list.items {
                    assert_eq!(item.lines.start, item.marker.line);
                    self.check_slice(item.marker);
                    if let Some(task) = item.task {
                        self.check_slice(task.marker);
                        assert!(["[ ]", "[x]", "[X]"].contains(&task.marker.text));
                        assert_eq!(task.is_done, task.marker.text != "[ ]");
                    }
                    self.check_blocks(&item.blocks);
                }
            }
            BlockKind::DefinitionList(list) => self.check_definitions(block, list),
        }
    }

    /// Checks `list`, all of `block`.
    fn check_definitions(&self, block: &Block, list: &DefinitionList) {
        for item in &list.items {
            self.check_text(&item.term);
            self.check_inlines(&item.term);
            for definition in &item.definitions {
                assert_eq!(definition.lines.start, definition.marker.line);
                self.check_slice(definition.marker);
                assert!([":", "~"].contains(&definition.marker.text));
                self.check_blocks(&definition.blocks);
            }
        }
        let first = list.items[0].term.lines()[0].slice.start();
        assert_eq!(block.start(), first);
    }

    fn check_front_matter(&self, found: &FrontMatter) {
        self.check_slice(found.opening);
        self.check_slice(found.after_opening);
        self.check_text(&found.content);
        if let Some(closing) = found.closing {
            self.check_slice(closing);
            assert!(closing.text == "..." || closing.text.len() >= 3);
        }
    }

    fn check_table(&self, table: &Table) {
        assert_eq!(table.head.cells.len(), table.alignments.len());
        for row in std::iter::once(&table.head).chain(&table.rows) {
            assert!(row.cells.len() == table.alignments.len() || row.surplus.is_empty());
            for cell in row.cells.iter().chain(&row.surplus) {
                self.check_text(cell);
                self.check_inlines(cell);
                let lines = cell.lines();
                assert!(lines.iter().all(|piece| piece.slice.line == row.line));
                for piece in &lines[1..] {
                    assert!(piece.slice.text.starts_with('|'));
                    self.check_between("\\", piece.slice, "");
                }
            }
        }
    }

    /// Checks that `slice` stands between `before` and `after`.
    fn check_between(&self, before: &str, slice: Slice, after: &str) {
        self.check_slice(slice);
        let start = ZeroBasedPosition {
            column: slice.column - before.len(),
            ..slice.start()
        };
        let written = format!("{before}{}{after}", slice.text);
        assert!(self.from(start).starts_with(&written), "{slice:?}");
    }

    fn check_blocks(&self, blocks: &[Block]) {
        for block in blocks {
            self.check_block(block);
        }
    }

    /// Checks each line, and that offsets in the joined text lead there.
    fn check_text(&self, text: &Text) {
        let joined = text.joined();
        let positions = text.positions();
        let mut offset = 0;
        let mut before = None;
        for line in text.lines() {
            self.check_line(line);
            let slice = line.slice;
            // Pieces of one line are joined directly.
            let starts_line = before.is_some_and(|before| before != slice.line);
            before = Some(slice.line);
            offset += usize::from(starts_line) + line.padding;
            assert_eq!(positions.at(offset), Some(slice.start()));
            assert!(joined[offset..].starts_with(slice.text));
            offset += slice.text.len();
            let end = ZeroBasedPosition {
                column: slice.column + slice.text.chars().count(),
                ..slice.start()
            };
            assert_eq!(positions.end_at(offset), Some(end));
        }
        assert_eq!(offset, joined.len());
    }

    fn check_line(&self, line: &TextLine) {
        self.check_slice(line.slice);
        if line.padding > 0 {
            let tab = ZeroBasedPosition {
                column: line.slice.column - 1,
                ..line.slice.start()
            };
            assert!(line.padding < 4 && self.from(tab).starts_with('\t'));
        }
    }

    fn check_slice(&self, slice: Slice) {
        let rest = self.from(slice.start());
        assert!(rest.starts_with(slice.text), "{slice:?}");
    }
}
