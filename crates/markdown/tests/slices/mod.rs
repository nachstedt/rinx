//! Checks that every piece of a tree is the text of the source at the place
//! it says.

mod inlines;

use rinx_markdown::{
    Block, BlockKind, Document, LinkDefinitions, Slice, Text, TextLine, ZeroBasedPosition,
    ZeroBasedSpan,
};

/// Panics unless all of `document`, which was read from `source`, stands where
/// it says, and so does the markup within its text.
pub fn assert_stands_in(source: &str, document: &Document) {
    let mut definitions = LinkDefinitions::default();
    for found in &document.definitions {
        definitions.enter(found.clone());
    }
    let source = Source {
        lines: source.split('\n').collect(),
        definitions,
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
            BlockKind::Fence(fence) => {
                assert_eq!(block.start(), fence.marker.start());
                self.check_slice(fence.marker);
                self.check_slice(fence.info);
                self.check_text(&fence.content);
                if let Some(closing) = fence.closing {
                    self.check_slice(closing);
                }
            }
            BlockKind::BlockQuote(blocks) => {
                assert_eq!(first, Some('>'));
                self.check_blocks(blocks);
            }
            BlockKind::List(list) => {
                assert_eq!(block.start(), list.items[0].marker.start());
                for item in &list.items {
                    assert_eq!(item.lines.start, item.marker.line);
                    self.check_slice(item.marker);
                    self.check_blocks(&item.blocks);
                }
            }
        }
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
        for (index, line) in text.lines().iter().enumerate() {
            self.check_line(line);
            let slice = line.slice;
            offset += usize::from(index > 0) + line.padding;
            assert_eq!(positions.at(offset), Some(slice.start()));
            assert!(joined[offset..].starts_with(slice.text));
            offset += slice.text.len();
            let end = ZeroBasedPosition {
                column: slice.column + slice.text.chars().count(),
                ..slice.start()
            };
            assert_eq!(positions.at(offset), Some(end));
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
