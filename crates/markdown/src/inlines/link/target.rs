//! Where a link leads: the destination and title in its parentheses.

use std::ops::Range;
use std::rc::Rc;

use crate::definitions::LinkDefinition;
use crate::inline_tree::ReferenceForm;
use crate::link_syntax::{ScannedDestination, TitleScan, parse_link_destination, parse_link_title};

/// Where a link leads, with places as bytes of the text.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// In parentheses.
    Inline {
        destination: Option<Written>,
        /// The title, unless it is empty.
        title: Option<Written>,
    },
    /// Through a link definition.
    Reference {
        definition: Rc<LinkDefinition>,
        form: ReferenceForm,
        label: Range<usize>,
    },
}

/// A part of a link, unescaped, and where it is written with its delimiters.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Written {
    pub(crate) text: String,
    pub(crate) range: Range<usize>,
}

/// What [`read_target`] found.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum TargetScan {
    /// A destination in parentheses, and the byte after the closing one.
    Found { target: Target, end: usize },
    /// The same, but no link may lead to the destination, which is written as
    /// these bytes.
    Refused(Range<usize>),
    /// Something else.
    None,
    /// The text ends after the parenthesis. markdown-it then does not even take
    /// the text in the brackets for a label.
    EndOfText,
}

/// Reads the destination and title that start behind a parenthesis at byte
/// `start` of `text`. Both may be missing.
pub(super) fn read_target(text: &str, start: usize) -> TargetScan {
    let start = skip_spaces(text, start);
    if start == text.len() {
        return TargetScan::EndOfText;
    }
    let (mut destination, mut title) = (None, None);
    let mut end = start;
    let mut refused = None;
    if let Some(ScannedDestination {
        end: destination_end,
        destination: found,
        is_allowed,
    }) = parse_link_destination(text, start)
    {
        if !is_allowed {
            refused = Some(start..destination_end);
        }
        destination = Some(Written {
            text: found,
            range: start..destination_end,
        });
        end = skip_spaces(text, destination_end);
        if end > destination_end
            && let TitleScan::Closed {
                end: title_end,
                title: found,
            } = parse_link_title(text, end)
        {
            title = Some(Written {
                text: found,
                range: end..title_end,
            })
            .filter(|title| !title.text.is_empty());
            end = skip_spaces(text, title_end);
        }
    }
    if text.as_bytes().get(end) != Some(&b')') {
        return TargetScan::None;
    }
    if let Some(destination) = refused {
        return TargetScan::Refused(destination);
    }
    TargetScan::Found {
        target: Target::Inline { destination, title },
        end: end + 1,
    }
}

/// The first byte from `at` on that is neither a space, a tab nor a line
/// ending.
fn skip_spaces(text: &str, at: usize) -> usize {
    text.len() - text[at..].trim_start_matches([' ', '\t', '\n']).len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_target_knows_where_each_part_stands() {
        // Given
        let written = |text: &str, range| {
            Some(Written {
                text: text.to_string(),
                range,
            })
        };

        // When
        let found = read_target("( <u> 't' )x", 1);

        // Then
        let target = Target::Inline {
            destination: written("u", 2..5),
            title: written("t", 6..9),
        };
        assert_eq!(found, TargetScan::Found { target, end: 11 });
        assert_eq!(read_target("( ", 1), TargetScan::EndOfText);
        assert_eq!(read_target("(<file:a> 't')", 1), TargetScan::Refused(1..9));
        assert_eq!(read_target("(file:a b)", 1), TargetScan::None);
        assert_eq!(read_target("(a", 1), TargetScan::None);
        assert_eq!(read_target("(a 'b)", 1), TargetScan::None);
    }

    #[test]
    fn test_skip_spaces_stops_at_other_characters() {
        // Given / When / Then
        assert_eq!(skip_spaces("a \t\nb", 1), 4);
        assert_eq!(skip_spaces("a\u{a0}", 1), 1);
        assert_eq!(skip_spaces("a", 1), 1);
    }
}
