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
//! the lines and on [`Surroundings`] alone. Only a list item or footnote sees a
//! line differently for a while, its own first one, and that line starts with
//! its marker, not with a `>` that an earlier quote took for its own. A list
//! item ends that quote, but the definition of a footnote does not:
//!
//! ````text
//! [^a]: > ```
//! [^b]: > ```
//! ````
//!
//! The first quote takes the second line for one without `>`, which the second
//! quote starts on. [`QuotedLines::starting`] corrects that line, and those
//! below stay as they were found. Quotes in footnotes and outside of them, or
//! in list items in there, can follow each other line by line, so what was
//! found is kept once for each of the surroundings.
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
    /// Whether a definition stands around it.
    pub(super) in_definition: bool,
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
    /// What the last quotes read directly inside this one found, one for each
    /// of the surroundings.
    closed: Vec<Self>,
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
            closed: Vec::new(),
        }
    }

    /// Whether a quote starting at `line` in `surroundings`, whose content sees
    /// that line as `first`, finds the lines from there on.
    ///
    /// The one that does not although it starts on one of these lines ends
    /// right there, below a `>` with nothing after it, so that looking for its
    /// lines takes no time.
    fn serves(&self, surroundings: Surroundings, line: usize, first: LineMarks) -> bool {
        if self.surroundings != surroundings || !(self.first..self.end).contains(&line) {
            return false;
        }
        let index = line - self.first;
        let below = self.marks.get(index + 1);
        let goes_on = below.is_some_and(|below| below.indent.is_some());
        !first.is_blank() || goes_on || self.marks.get(index) == Some(&first)
    }

    /// The lines from `line` on, one of these, for a quote that starts there
    /// and whose content sees it as `first`.
    fn starting(mut self, line: usize, first: LineMarks) -> Self {
        if let Some(marks) = self.marks.get_mut(line - self.first) {
            *marks = first;
        } else {
            // All lines from there on look the same from outside.
            self.marks = vec![first];
            self.first = line;
        }
        self
    }
}

/// The lines of the document, and on top of them those of each open quote.
#[derive(Debug)]
pub(super) struct Layers {
    /// The lines as the document has them, with an empty one after the last.
    document: Vec<LineMarks>,
    /// The open quotes, from the outermost inwards.
    quotes: Vec<QuotedLines>,
    /// What the last quotes read outside any other found, one for each of the
    /// surroundings.
    closed: Vec<QuotedLines>,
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
            closed: Vec::new(),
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
    /// found in `surroundings`, if one starting at `line` finds the same. Its
    /// content sees `line` as `first`.
    pub(super) fn take_found(
        &mut self,
        surroundings: Surroundings,
        line: usize,
        first: LineMarks,
    ) -> Option<QuotedLines> {
        let closed = self.last_closed();
        let serves = |closed: &QuotedLines| closed.serves(surroundings, line, first);
        let index = closed.iter().position(serves)?;
        Some(closed.swap_remove(index).starting(line, first))
    }

    /// Enters a quote covering `lines`.
    pub(super) fn open(&mut self, lines: QuotedLines) {
        self.quotes.push(lines);
    }

    /// Leaves the innermost quote.
    pub(super) fn close(&mut self) {
        if let Some(quote) = self.quotes.pop() {
            let closed = self.last_closed();
            // Those that ended above it serve no quote any more.
            closed.retain(|found| found.end > quote.first);
            let same = |found: &&mut QuotedLines| found.surroundings == quote.surroundings;
            match closed.iter_mut().find(same) {
                None => closed.push(quote),
                Some(found) if found.end <= quote.end => *found = quote,
                Some(_) => {}
            }
        }
    }

    /// Where the last quotes read directly inside the innermost one are kept.
    fn last_closed(&mut self) -> &mut Vec<QuotedLines> {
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
        in_definition: false,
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
        assert_eq!(layers.take_found(elsewhere, 2, marks(12)), None);
        assert_eq!(layers.take_found(ANYWHERE, 3, marks(13)), None);
        assert_eq!(layers.take_found(ANYWHERE, 2, marks(12)), Some(quote()));
        assert_eq!(layers.take_found(ANYWHERE, 2, marks(12)), None);
    }

    #[test]
    fn test_close_keeps_one_quote_for_each_of_the_surroundings() {
        // Given
        let mut layers = document();
        let indented = Surroundings {
            block_indent: 4,
            ..ANYWHERE
        };
        let quote = |surroundings, first, end| {
            QuotedLines::new(surroundings, first, end, vec![marks(9)], false)
        };

        // When
        for quote in [
            quote(ANYWHERE, 0, 4),
            quote(indented, 1, 2),
            quote(indented, 2, 4),
        ] {
            layers.open(quote);
            layers.close();
        }

        // Then
        assert_eq!(layers.closed.len(), 2);
        assert!(layers.take_found(ANYWHERE, 0, marks(9)).is_some());
        layers.open(quote(ANYWHERE, 4, 5));
        layers.close();
        assert_eq!(layers.closed.len(), 1, "the other ended above line 4");
    }

    #[test]
    fn test_close_keeps_the_quote_that_reaches_further() {
        // Given
        let mut layers = document();

        // When — a quote of one line stands within those another one found
        for (first, end) in [(0, 4), (1, 2)] {
            layers.open(QuotedLines::new(
                ANYWHERE,
                first,
                end,
                vec![marks(9)],
                false,
            ));
            layers.close();
        }

        // Then
        assert_eq!(layers.closed.len(), 1);
        assert_eq!(layers.closed[0].end, 4);
    }

    #[test]
    fn test_starting_corrects_the_line_a_footnote_starts_on() {
        // Given — lines 1 to 3, of which the last is seen as from outside
        let lazy = LineMarks {
            indent: None,
            ..marks(5)
        };
        let blank = LineMarks {
            content: 100,
            ..marks(0)
        };
        let found = |second| QuotedLines::new(ANYWHERE, 1, 4, vec![marks(11), second], false);

        // When
        let same = found(marks(12)).starting(1, marks(11));
        let other = found(lazy).starting(2, marks(7));
        let last = found(lazy).starting(3, marks(8));

        // Then
        assert_eq!(same, found(marks(12)));
        assert_eq!((other.first, other.marks), (1, vec![marks(11), marks(7)]));
        assert_eq!((last.first, last.marks), (3, vec![marks(8)]));
        assert!(found(lazy).serves(ANYWHERE, 1, marks(7)));
        assert!(!found(lazy).serves(ANYWHERE, 1, blank), "it ends there");
        assert!(found(marks(12)).serves(ANYWHERE, 1, blank));
        assert!(found(blank).serves(ANYWHERE, 2, blank));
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
        let outer = layers.take_found(ANYWHERE, 2, marks(12));
        assert_eq!(layers.take_found(ANYWHERE, 2, marks(12)), None);
        layers.open(outer.expect("the outer quote"));

        // Then
        let inner = layers.take_found(ANYWHERE, 2, marks(22));
        let inner = inner.expect("the inner quote");
        assert_eq!((inner.end, inner.interrupted), (3, true));
    }
}
