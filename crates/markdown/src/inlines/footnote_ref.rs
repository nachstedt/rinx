//! References to footnotes, `[^label]` (the plugin `footnote`).
//!
//! `[^` may start a link as well, which comes first, so `link` decides which it
//! is once its bracket closes.

use std::ops::Range;

use super::state::State;
use crate::options::Feature;

/// The first character that a label cannot go on with, for each place in the
/// text that was asked about last.
#[derive(Debug, Default)]
pub(super) struct NextStop(Range<usize>);

impl NextStop {
    /// The first space, line ending or `]` in `source` from byte `at` on, or
    /// its end. `source` is the same in each call, and `at` is not 0.
    fn find(&mut self, source: &str, at: usize) -> usize {
        // Otherwise a text of many `[^` would be read to its end for each.
        if at < self.0.start || self.0.end < at {
            let stop = source[at..].find([' ', '\n', ']']);
            self.0 = at..stop.map_or(source.len(), |stop| at + stop);
        }
        self.0.end
    }
}

/// The byte of the `]` that ends the reference starting with the `[` at byte
/// `at`, if that can be one. It is the first there is, whatever markup it
/// stands in.
pub(super) fn label_end(state: &mut State, at: usize) -> Option<usize> {
    let label = at + "[^".len();
    if !state.syntax.has(Feature::FootnoteReference) || state.byte(at + 1) != Some(b'^') {
        return None;
    }
    let end = state.next_stop.find(state.source, label);
    (end > label && state.byte(end) == Some(b']')).then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LinkDefinitions, Options};

    #[test]
    fn test_label_end_is_the_first_bracket() {
        // Given
        let cases = [
            ("[^a]", Some(3)),
            ("[^é\\]b]", Some(5)),
            ("[^[a`]`", Some(5)),
            ("[^a\tb]", Some(5)),
            ("[^]a]", None),
            ("[^a b]", None),
            ("[^a\nb]", None),
            ("[^a", None),
            ("[a^]", None),
            ("[", None),
        ];
        let definitions = LinkDefinitions::default();

        for (source, expected) in cases {
            // When
            let mut state = State::new(source, &definitions, &Options::myst(1));
            let mut commonmark = State::new(source, &definitions, &Options::commonmark(1));

            // Then
            assert_eq!(label_end(&mut state, 0), expected, "{source:?}");
            assert_eq!(label_end(&mut commonmark, 0), None);
        }
    }

    #[test]
    fn test_find_looks_again_only_outside_of_what_it_knows() {
        // Given
        let mut next = NextStop::default();
        let source = "abc]d e";

        // When
        let found = [1, 3, 2, 4, 6, 7, 1].map(|at| next.find(source, at));

        // Then
        assert_eq!(found, [3, 3, 3, 5, 7, 7, 3]);
        next.find(source, 1);
        assert_eq!(next.find("]]]]]]]", 2), 3, "the text is not looked at");
    }
}
