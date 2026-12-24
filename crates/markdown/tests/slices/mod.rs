//! Checks that every piece of a tree is the text of the source at the place
//! it says.

use rinx_markdown::{Block, BlockKind, Document, Slice, Text, TextLine, ZeroBasedPosition};

/// Panics unless all of `document`, which was read from `source`, stands where
/// it says.
pub fn assert_stands_in(source: &str, document: &Document) {
    let source = Source(source.split('\n').collect());
    for block in &document.blocks {
        source.check_block(block);
    }
}

/// The lines of the source.
struct Source<'a>(Vec<&'a str>);

impl<'a> Source<'a> {
    /// The rest of the line at `position`.
    fn from(&self, position: ZeroBasedPosition) -> &'a str {
        let line = self.0[position.line];
        let columns = line.chars().count();
        assert!(position.column <= columns, "{position:?} is past {line:?}");
        let mut characters = line.chars();
        for _ in 0..position.column {
            characters.next();
        }
        characters.as_str()
    }

    fn check_block(&self, block: &Block) {
        assert!(block.lines.start < block.lines.end, "{block:?}");
        let first = self.from(block.start()).chars().next();
        assert!(first.is_some_and(|it| !" \t".contains(it)), "{block:?}");
        match &block.kind {
            BlockKind::Paragraph(text)
            | BlockKind::Heading { text, .. }
            | BlockKind::IndentedCode(text)
            | BlockKind::Html(text)
            | BlockKind::TooDeep(text) => self.check_text(text),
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
