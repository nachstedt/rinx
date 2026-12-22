//! Splitting a substitution definition into the name it defines and the
//! directive it embeds, by docutils' grammar (`RSTState.substitution_def` and
//! `SubstitutionDef.patterns`).
//!
//! The name may wrap over the definition's lines, and the embedded directive
//! may stand on the line below it.
//!
//! docutils warns about every definition it cannot read and drops it. So does
//! this build, but it keeps the text on the page, and still defines what a
//! blank out of place leaves evident, as in `.. |a|replace:: x`.

use std::ops::Range;

use crate::blocks::explicit_markup_text;
use crate::inline::{EscapedText, is_escaped_at, is_simple_reference_name};

/// A directive a substitution definition may embed. docutils' `date` and
/// `raw` are deliberately left out — see [`rinx_ast::SubstitutionDefinition`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EmbeddableDirective {
    Image,
    Replace,
    Unicode,
}

impl EmbeddableDirective {
    /// The directive written as `name`, in any letter case, if a definition
    /// may embed it.
    pub(super) fn named(name: &str) -> Option<Self> {
        match name.to_lowercase().as_str() {
            "image" => Some(Self::Image),
            "replace" => Some(Self::Replace),
            "unicode" => Some(Self::Unicode),
            _ => None,
        }
    }
}

/// Where the parts of a substitution definition stand, as byte ranges of its
/// text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SubstitutionMarker {
    /// The name defined, without its bars.
    pub(super) name: Range<usize>,
    /// The embedded directive's name, without its `::`.
    pub(super) directive: Range<usize>,
    /// Just past the `::`.
    pub(super) end: usize,
    /// What docutils refuses the definition for, though it is evident.
    pub(super) fault: Option<String>,
}

/// Whether `line` opens a substitution definition, well-formed or not: a `|`
/// that no blank follows. `.. | text` is a comment.
pub(in crate::directives) fn opens_substitution_definition(line: &str) -> bool {
    name_start(line).is_some()
}

/// Where the name begins in `block`, which opens a substitution definition,
/// or `None` when it opens none.
fn name_start(block: &str) -> Option<usize> {
    let rest = explicit_markup_text(block)?.strip_prefix('|')?;
    (!rest.is_empty() && !rest.starts_with(char::is_whitespace)).then_some(block.len() - rest.len())
}

/// The definition `block` opens with — its lines, joined by line breaks — or
/// what is wrong with it. `None` when it opens no substitution definition.
pub(super) fn read_substitution_marker(block: &str) -> Option<Result<SubstitutionMarker, String>> {
    let start = name_start(block)?;
    let escaped = EscapedText::new(block);
    let refusal = match closing_bar(escaped.as_str(), start) {
        Some(bar) => match read_embedded_directive(block, bar + 1) {
            Ok(embedded) => return Some(Ok(embedded.defining(start..bar))),
            Err(Refusal::Missing) => format!(
                "substitution definition '{}' missing contents",
                normalized_substitution_name(&block[start..bar])
            ),
            Err(Refusal::Invalid) => format!(
                "substitution definition '{}' empty or invalid: a directive such as \
                 'replace::' has to follow its name",
                normalized_substitution_name(&block[start..bar])
            ),
        },
        None => "malformed substitution definition: its name has to end in a '|' directly after \
                 the name and before a blank"
            .to_string(),
    };
    Some(read_glued_marker(block, escaped.as_str(), start).ok_or(refusal))
}

/// The definition whose directive is glued to the bar ending the name at
/// `start`, as in `|a|replace:: x`.
fn read_glued_marker(block: &str, escaped: &str, start: usize) -> Option<SubstitutionMarker> {
    let bar = bars_ending_a_name(escaped, start).next()?;
    let embedded = read_embedded_directive(block, bar + 1).ok()?;
    if embedded.name.start != bar + 1
        || EmbeddableDirective::named(&block[embedded.name.clone()]).is_none()
    {
        return None;
    }
    let mut marker = embedded.defining(start..bar);
    marker.fault = Some(format!(
        "malformed substitution definition: a blank has to stand between '|{}|' and '{}'",
        normalized_substitution_name(&block[start..bar]),
        &block[marker.directive.clone()]
    ));
    Some(marker)
}

/// Every bar of `escaped` that may end the name at `start`: neither escaped
/// nor after a blank.
fn bars_ending_a_name(escaped: &str, start: usize) -> impl Iterator<Item = usize> {
    escaped[start..]
        .match_indices('|')
        .map(move |(offset, _)| start + offset)
        .filter(move |&bar| {
            bar > start
                && !is_escaped_at(escaped, bar)
                && !escaped[..bar].ends_with(char::is_whitespace)
        })
}

/// The bar closing the name at `start`: the first that may end one and has a
/// blank or the end after it. So a name may hold a bar, as in `|a|b|`.
fn closing_bar(escaped: &str, start: usize) -> Option<usize> {
    bars_ending_a_name(escaped, start).find(|&bar| is_blank_or_end(&escaped[bar + 1..]))
}

/// The directive embedded in a definition, before its name is known.
struct EmbeddedDirective {
    name: Range<usize>,
    end: usize,
    fault: Option<String>,
}

impl EmbeddedDirective {
    fn defining(self, name: Range<usize>) -> SubstitutionMarker {
        SubstitutionMarker {
            name,
            directive: self.name,
            end: self.end,
            fault: self.fault,
        }
    }
}

/// Why no embedded directive was read.
#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    /// Nothing follows the name.
    Missing,
    /// What follows it is no directive.
    Invalid,
}

/// The directive standing at `from` of `block`: on the rest of that line, or
/// on the next one when that rest is blank.
///
/// A directive a definition may embed is read however its `::` is spaced.
fn read_embedded_directive(block: &str, from: usize) -> Result<EmbeddedDirective, Refusal> {
    let mut start = from;
    let mut line = first_line(&block[start..]);
    if line.trim().is_empty() {
        start += line.len();
        if block[start..].trim().is_empty() {
            return Err(Refusal::Missing);
        }
        start += "\n".len();
        line = first_line(&block[start..]);
    }
    start += line.len() - line.trim_start().len();
    let line = line.trim();

    let colons = line.find("::").ok_or(Refusal::Invalid)?;
    let name = line[..colons].trim_end();
    let end = colons + "::".len();
    let well_formed = name.len() == colons && is_blank_or_end(&line[end..]);
    if !(EmbeddableDirective::named(name).is_some()
        || well_formed && is_simple_reference_name(name))
    {
        return Err(Refusal::Invalid);
    }
    Ok(EmbeddedDirective {
        name: start..start + name.len(),
        end: start + end,
        fault: (!well_formed).then(|| {
            format!(
                "malformed substitution definition: '{name}' has to be followed directly by '::' \
                 and a blank"
            )
        }),
    })
}

/// `text` up to its first line break.
fn first_line(text: &str) -> &str {
    text.split('\n').next().unwrap_or(text)
}

/// Whether `rest` is empty or opens with a blank.
fn is_blank_or_end(rest: &str) -> bool {
    rest.chars().next().is_none_or(char::is_whitespace)
}

/// `name` with every run of blanks, line breaks included, as one space:
/// docutils' `whitespace_normalize_name`.
pub(crate) fn normalized_substitution_name(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The name, the directive, the text after its `::` and whether a fault
    /// is reported, of the definition `block` writes.
    fn read(block: &str) -> Option<(&str, &str, &str, bool)> {
        let marker = read_substitution_marker(block)?.ok()?;
        Some((
            &block[marker.name],
            &block[marker.directive],
            &block[marker.end..],
            marker.fault.is_some(),
        ))
    }

    /// What `block` is refused for.
    fn refusal(block: &str) -> String {
        read_substitution_marker(block)
            .expect("a substitution definition")
            .expect_err("a malformed one")
    }

    #[test]
    fn test_opens_substitution_definition_needs_text_right_after_the_bar() {
        // Given / When / Then
        for line in [".. |a| replace:: x", ".. |a", "..   |a| x", ".. ||"] {
            assert!(opens_substitution_definition(line), "{line}");
        }
        for line in [".. | a| replace:: x", ".. |", ".. a", "..|a|", "|a| x"] {
            assert!(!opens_substitution_definition(line), "{line}");
        }
    }

    #[test]
    fn test_name_start_is_just_past_the_bar() {
        // Given / When / Then
        assert_eq!(name_start(".. |a| x"), Some(4));
        assert_eq!(name_start("..  |a| x"), Some(5));
        assert_eq!(name_start(".. note::"), None);
    }

    #[test]
    fn test_read_substitution_marker_splits_a_definition() {
        // Given / When / Then
        for (block, expected) in [
            (".. |a| replace:: x", ("a", "replace", " x", false)),
            ("..  |a|  image:: x", ("a", "image", " x", false)),
            (".. |a::b| replace:: x", ("a::b", "replace", " x", false)),
            (".. |a|b| replace:: x", ("a|b", "replace", " x", false)),
            (".. |a |b| replace:: x", ("a |b", "replace", " x", false)),
            (".. |a\\|b| replace:: x", ("a\\|b", "replace", " x", false)),
            (".. |a| date::", ("a", "date", "", false)),
            (".. |a|\n   replace:: x", ("a", "replace", " x", false)),
            (".. |a\n   b| replace::", ("a\n   b", "replace", "", false)),
        ] {
            assert_eq!(read(block), Some(expected), "{block}");
        }
    }

    #[test]
    fn test_read_substitution_marker_reads_an_evident_definition_with_a_fault() {
        // Given / When / Then — docutils refuses each, with a warning
        for (block, expected) in [
            (".. |a|replace:: x", ("a", "replace", " x", true)),
            (".. |a|replace:: |b| x", ("a", "replace", " |b| x", true)),
            (".. |a| replace::x", ("a", "replace", "x", true)),
            (".. |a| replace :: x", ("a", "replace", " x", true)),
        ] {
            assert_eq!(read(block), Some(expected), "{block}");
        }
    }

    #[test]
    fn test_read_substitution_marker_refuses_what_docutils_refuses() {
        // Given / When / Then
        for block in [
            ".. |a",
            ".. |a replace:: x",
            ".. |a | replace:: x",
            ".. |a\\| replace:: x",
            ".. |a|_ replace:: x",
            ".. ||",
            ".. || replace:: x",
        ] {
            let message = refusal(block);
            assert!(message.starts_with("malformed"), "{block}: {message}");
        }
        for block in [
            ".. |a| text",
            ".. |a| ::",
            ".. |a| two words:: x",
            ".. |a| foo::x",
            ".. |a|\n   text",
            ".. |a|\n\n   replace:: x",
        ] {
            let message = refusal(block);
            assert!(message.contains("'a' empty or invalid"), "{block}");
        }
        assert_eq!(
            refusal(".. |a\n   b|"),
            "substitution definition 'a b' missing contents"
        );
        assert_eq!(read_substitution_marker(".. | a| replace:: x"), None);
    }

    #[test]
    fn test_read_glued_marker_needs_an_embeddable_directive_right_after_the_bar() {
        // Given
        let glued = |block: &str| read_glued_marker(block, block, 4).is_some();

        // When / Then
        assert!(glued(".. |a|image:: x"));
        assert!(!glued(".. |a| image:: x"));
        assert!(!glued(".. |a|note:: x"));
    }

    #[test]
    fn test_closing_bar_ends_a_name_where_docutils_does() {
        // Given
        let closing = |text: &str| closing_bar(EscapedText::new(text).as_str(), 0);

        // When / Then
        assert_eq!(closing("a| x"), Some(1));
        assert_eq!(closing("a|"), Some(1));
        assert_eq!(closing("a |b| x"), Some(4));
        assert_eq!(closing("a\\|b| x"), Some(4));
        assert_eq!(closing("a\\\\| x"), Some(3));
        for open in ["", "| x", "a", "a|b", "a | x"] {
            assert_eq!(closing(open), None, "{open}");
        }
    }

    #[test]
    fn test_bars_ending_a_name_skips_escaped_ones_and_those_after_a_blank() {
        // Given
        let escaped = EscapedText::new("|a|b\\|c |d|");

        // When / Then
        assert_eq!(
            bars_ending_a_name(escaped.as_str(), 0).collect::<Vec<_>>(),
            [2, 10]
        );
    }

    #[test]
    fn test_read_embedded_directive_tells_missing_from_invalid() {
        // Given / When / Then
        let refused = |block: &str| read_embedded_directive(block, 0).err();
        assert_eq!(refused("  "), Some(Refusal::Missing));
        assert_eq!(refused("text"), Some(Refusal::Invalid));
        assert_eq!(refused("\n\n  image:: x"), Some(Refusal::Invalid));
        assert_eq!(refused(" image:: x"), None);
    }

    #[test]
    fn test_defining_adds_the_name() {
        // Given
        let embedded = read_embedded_directive("a| image:: x", 2).ok().unwrap();

        // When
        let marker = embedded.defining(0..1);

        // Then
        assert_eq!(
            (marker.name, marker.directive, marker.end),
            (0..1, 3..8, 10)
        );
    }

    #[test]
    fn test_embeddable_directive_knows_the_modelled_names_only() {
        // Given / When / Then
        assert_eq!(
            EmbeddableDirective::named("unicode"),
            Some(EmbeddableDirective::Unicode)
        );
        assert_eq!(EmbeddableDirective::named("date"), None);
    }

    #[test]
    fn test_first_line_and_is_blank_or_end_read_line_breaks() {
        // Given / When / Then
        assert_eq!(first_line("a\nb"), "a");
        assert_eq!(first_line(""), "");
        assert!(is_blank_or_end("\nb"));
        assert!(is_blank_or_end(""));
        assert!(!is_blank_or_end("b"));
    }

    #[test]
    fn test_normalized_substitution_name_joins_blanks() {
        // Given / When / Then
        assert_eq!(normalized_substitution_name("a  b\n   c"), "a b c");
    }
}
