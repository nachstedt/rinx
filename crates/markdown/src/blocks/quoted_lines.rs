//! The lines of the block quotes open around the block being read.
//!
//! markdown-it keeps one table of lines and lets each quote overwrite it and
//! restore it afterwards. Here each quote puts a layer of its own on top, for
//! the sake of time: a quote looks for its last line before its content is
//! read, and the content may turn out to end long before, as in
//!
//! ````text
//! > ```
//! text
//! > ```
//! text
//! ````
//!
//! where every quote looks as far as the last line but covers only one. The
//! layer then serves the next quote as well, which would find the same lines,
//! so each line is looked at once and not once per quote.
//!
//! It would, because nothing else has changed: what a quote finds depends on
//! the lines and on [`Surroundings`] alone. Only a list item sees a line
//! differently for a while, its own first one, and that line starts with the
//! item's marker, not with a `>` that an earlier quote took for its own.
//!
//! Lines without `>` below a deep quote are kept once as well, not once per
//! level. Where the outermost quote finds that such a line goes on with a
//! paragraph, the line has no [indentation](LineMarks::indent) to anything
//! inside. So it looks the same from every deeper quote, and the rules answer
//! the same about it: they ask whether it is indented far enough for the
//! block around it, and it never is. A quote therefore keeps no marks for the
//! lines at its end that it sees as the block around it does, and a quote
//! inside it takes them all without looking at them.

use super::line_marks::LineMarks;

/// What decides, beside the text, which lines a quote finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Surroundings {
    /// The indentation required around the quote.
    pub(super) block_indent: usize,
    /// The one of the list around that.
    pub(super) list_indent: Option<usize>,
    /// The line the quote ends before at the latest.
    pub(super) end: usize,
}

/// The lines a quote found, as its content sees them.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct QuotedLines {
    /// Where the quote was found.
    pub(super) surroundings: Surroundings,
    /// The first of its lines.
    first: usize,
    /// The line after the last one.
    pub(super) end: usize,
    /// The lines, without those at the end that look the same from outside.
    marks: Vec<LineMarks>,
    /// Whether another block ended it, rather than a blank line.
    pub(super) interrupted: bool,
    /// What the last quote read directly inside this one found.
    closed: Option<Box<Self>>,
}

impl QuotedLines {
    /// The lines from `first` up to `end` that a quote found in
    /// `surroundings`. Those `marks` does not reach look the same from
    /// outside.
    pub(super) const fn new(
        surroundings: Surroundings,
        first: usize,
        end: usize,
        marks: Vec<LineMarks>,
        interrupted: bool,
    ) -> Self {
        Self {
            surroundings,
            first,
            end,
            marks,
            interrupted,
            closed: None,
        }
    }

    /// Whether a quote starting at `line` in `surroundings` finds the lines
    /// from there on.
    fn serves(&self, surroundings: Surroundings, line: usize) -> bool {
        self.surroundings == surroundings && (self.first..self.end).contains(&line)
    }
}

/// The lines of the document, and on top of them those of each open quote.
#[derive(Debug)]
pub(super) struct Layers {
    /// The lines as the document has them, with an empty one after the last.
    document: Vec<LineMarks>,
    /// The open quotes, from the outermost inwards.
    quotes: Vec<QuotedLines>,
    /// What the last quote read outside any other found.
    closed: Option<Box<QuotedLines>>,
}

impl Layers {
    /// The lines of a document, `source_length` bytes long.
    pub(super) fn new(mut document: Vec<LineMarks>, source_length: usize) -> Self {
        document.push(LineMarks {
            begin: source_length,
            end: source_length,
            content: source_length,
            indent: Some(0),
            base: 0,
        });
        Self {
            document,
            quotes: Vec::new(),
            closed: None,
        }
    }

    /// How many lines the document has.
    pub(super) const fn count(&self) -> usize {
        self.document.len() - 1
    }

    /// `line`, counted up to the empty one after the last, as the innermost
    /// quote that covers it sees it.
    pub(super) fn get(&self, line: usize) -> LineMarks {
        self.quotes
            .iter()
            .rev()
            .find_map(|quote| quote.marks.get(line.checked_sub(quote.first)?))
            .copied()
            .unwrap_or_else(|| self.document[line.min(self.count())])
    }

    /// The first line the innermost quote sees as the block around it does,
    /// as it does all lines from there on. `None` outside any quote.
    pub(super) fn shared_from(&self) -> Option<usize> {
        let quote = self.quotes.last()?;
        Some(quote.first + quote.marks.len())
    }

    /// Replaces the marks of `line`, on which a block starts in the innermost
    /// quote, and gives the former ones.
    pub(super) fn replace(&mut self, line: usize, marks: LineMarks) -> LineMarks {
        let place = match self.quotes.last_mut() {
            Some(quote) => &mut quote.marks[line - quote.first],
            None => &mut self.document[line],
        };
        std::mem::replace(place, marks)
    }

    /// Takes the lines the last quote read directly inside the innermost one
    /// found, if one starting at `line` in `surroundings` finds the same.
    pub(super) fn take_found(
        &mut self,
        surroundings: Surroundings,
        line: usize,
    ) -> Option<QuotedLines> {
        self.last_closed()
            .take_if(|closed| closed.serves(surroundings, line))
            .map(|closed| *closed)
    }

    /// Enters a quote covering `lines`.
    pub(super) fn open(&mut self, lines: QuotedLines) {
        self.quotes.push(lines);
    }

    /// Leaves the innermost quote.
    pub(super) fn close(&mut self) {
        if let Some(quote) = self.quotes.pop() {
            *self.last_closed() = Some(Box::new(quote));
        }
    }

    /// Where the last quote read directly inside the innermost one is kept.
    fn last_closed(&mut self) -> &mut Option<Box<QuotedLines>> {
        match self.quotes.last_mut() {
            Some(quote) => &mut quote.closed,
            None => &mut self.closed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANYWHERE: Surroundings = Surroundings {
        block_indent: 0,
        list_indent: None,
        end: 4,
    };

    /// A line whose content starts at byte `content`.
    fn marks(content: usize) -> LineMarks {
        LineMarks {
            begin: 0,
            end: 100,
            content,
            indent: Some(0),
            base: 0,
        }
    }

    /// A document of four lines, with content at 0, 1, 2 and 3.
    fn document() -> Layers {
        Layers::new((0..4).map(marks).collect(), 100)
    }

    /// A quote covering lines 1 and 2, with content at 11 and 12.
    fn quote() -> QuotedLines {
        QuotedLines::new(ANYWHERE, 1, 3, vec![marks(11), marks(12)], false)
    }

    #[test]
    fn test_get_takes_the_innermost_quote_covering_the_line() {
        // Given
        let mut layers = document();

        // When
        layers.open(quote());

        // Then
        let contents = [0, 1, 2, 3].map(|line| layers.get(line).content);
        assert_eq!(contents, [0, 11, 12, 3]);
        assert_eq!(layers.count(), 4);
        assert!(layers.get(4).is_blank() && layers.get(9).is_blank());
    }

    #[test]
    fn test_shared_from_is_the_first_line_seen_from_outside() {
        // Given — a quote covering lines 1 to 3, with marks for the first
        let mut layers = document();
        let outside = layers.shared_from();

        // When
        layers.open(QuotedLines::new(ANYWHERE, 1, 4, vec![marks(11)], false));

        // Then
        assert_eq!((outside, layers.shared_from()), (None, Some(2)));
        assert_eq!([1, 2, 3].map(|line| layers.get(line).content), [11, 2, 3]);
    }

    #[test]
    fn test_replace_changes_the_innermost_layer_only() {
        // Given
        let mut layers = document();
        let outside = layers.replace(1, marks(5));
        layers.open(quote());

        // When
        let inside = layers.replace(1, marks(15));

        // Then
        assert_eq!((outside.content, inside.content), (1, 11));
        assert_eq!(layers.get(1).content, 15);
        layers.close();
        assert_eq!(layers.get(1).content, 5);
    }

    #[test]
    fn test_take_found_gives_lines_found_in_the_same_surroundings_once() {
        // Given
        let mut layers = document();
        layers.open(quote());
        layers.close();
        let elsewhere = Surroundings {
            block_indent: 2,
            ..ANYWHERE
        };

        // When / Then
        assert_eq!(layers.take_found(elsewhere, 2), None);
        assert_eq!(layers.take_found(ANYWHERE, 3), None);
        assert_eq!(layers.take_found(ANYWHERE, 2), Some(quote()));
        assert_eq!(layers.take_found(ANYWHERE, 2), None);
    }

    #[test]
    fn test_close_keeps_what_was_found_inside_a_quote_with_it() {
        // Given — a quote read inside another
        let mut layers = document();
        layers.open(quote());
        layers.open(QuotedLines::new(ANYWHERE, 2, 3, vec![marks(22)], true));
        layers.close();
        layers.close();

        // When — the outer one serves the next quote
        let outer = layers.take_found(ANYWHERE, 2).expect("the outer quote");
        assert_eq!(layers.take_found(ANYWHERE, 2), None);
        layers.open(outer);

        // Then
        let inner = layers.take_found(ANYWHERE, 2).expect("the inner quote");
        assert_eq!((inner.end, inner.interrupted), (3, true));
    }
}
