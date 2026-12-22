//! What makes a `.. ` line a directive's marker, and what name it writes.
//!
//! docutils' grammar (`Body.explicit.constructs`, `SubstitutionDef.patterns`):
//! a directive's name is a *simple name*, then at most one space, then `::`
//! and a blank or the end of the line. A `.. ` line that is neither that nor
//! another construct is a comment, so `.. see std::vector` and
//! `.. This text::` are comments, not directives of an odd name.
//!
//! Deliberately more lenient than docutils for a name that *is* a directive:
//! `.. image::logo.png` and `.. note  ::` are read as the directive they
//! evidently mean, where docutils silently takes them for comments. So is a
//! line whose name was evidently meant for a directive — `.. code block::`,
//! see [`super::mistyped`] — which is reported as an unknown one.

use crate::blocks::explicit_markup_text;
use crate::context::ParseCtx;
use crate::inline::is_simple_reference_name;
use rinx_ast::find_spelling;

use super::domains::object_type::resolve_domain_object_type;
use super::entity_section::declares_section_anywhere;
use super::mistyped::{known_directive_names, probably_meant};
use super::scope::resolve_scope_directive;
use super::spec::registered_directive;
use super::substitution::opens_substitution_definition;

/// A directive marker, as the parts of its line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::directives) struct DirectiveMarker<'t> {
    /// The name as written, without its `::`.
    pub(in crate::directives) name: &'t str,
    /// The byte offset of the line `name` starts at.
    pub(in crate::directives) name_start: usize,
    /// The byte offset of the line just past the `::`.
    pub(in crate::directives) end: usize,
}

/// Whether `line` is the marker of a directive or opens a substitution
/// definition, well-formed or not.
pub(crate) fn opens_directive(line: &str, ctx: &ParseCtx<'_>) -> bool {
    opens_substitution_definition(line) || read_directive_marker(line, ctx).is_some()
}

/// The directive marker `line` is, or `None` when it is none.
pub(in crate::directives) fn read_directive_marker<'t>(
    line: &'t str,
    ctx: &ParseCtx<'_>,
) -> Option<DirectiveMarker<'t>> {
    let marker = split_marker(line)?;
    let is_marker = is_marker_by_its_shape(line, &marker)
        || directive_spelling(marker.name, ctx).is_some()
        || (is_blank_or_end(&line[marker.end..]) && !probably_meant(marker.name, ctx).is_empty());
    is_marker.then_some(marker)
}

/// Splits `line`, `.. name::`, at the first `::` after its name, whatever the
/// name is.
fn split_marker(line: &str) -> Option<DirectiveMarker<'_>> {
    let written = explicit_markup_text(line)?;
    let name_start = line.len() - written.len();
    let colons = written.find("::")?;
    let name = written[..colons].trim_end();
    (!name.is_empty()).then_some(DirectiveMarker {
        name,
        name_start,
        end: name_start + colons + "::".len(),
    })
}

/// Whether `marker`, read from `line`, has the shape of docutils' directive
/// pattern.
fn is_marker_by_its_shape(line: &str, marker: &DirectiveMarker<'_>) -> bool {
    let name_end = marker.name_start + marker.name.len();
    let before_colons = &line[name_end..marker.end - "::".len()];
    is_simple_reference_name(marker.name)
        && matches!(before_colons, "" | " ")
        && is_blank_or_end(&line[marker.end..])
}

/// Whether `rest`, what follows a marker's `::`, is empty or starts with a
/// blank.
fn is_blank_or_end(rest: &str) -> bool {
    rest.chars().next().is_none_or(char::is_whitespace)
}

/// The name the directive written as `written` is known by where `ctx` stands:
/// one this build implements or the project's schema declares, in any letter
/// case, as docutils and Sphinx lower a directive's name — see
/// [`find_spelling`]. `None` when it is none.
#[must_use]
pub fn directive_spelling(written: &str, ctx: &ParseCtx<'_>) -> Option<String> {
    if is_known_directive(written, ctx) {
        return Some(written.to_string());
    }
    let names = known_directive_names(ctx);
    find_spelling(written, names.iter().map(String::as_str)).map(str::to_string)
}

/// Whether `name`, exactly so, is a directive this build implements, or one the project's
/// schema declares.
pub(super) fn is_known_directive(name: &str, ctx: &ParseCtx<'_>) -> bool {
    registered_directive(name).is_some()
        || resolve_scope_directive(name, ctx.default_domain).is_some()
        || resolve_domain_object_type(name, ctx.default_domain).is_some()
        || ctx.schema.entity_type(name).is_some()
        || declares_section_anywhere(name, ctx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::Domain;

    /// The name `line` writes as a directive marker.
    fn name(line: &str) -> Option<&str> {
        read_directive_marker(line, &ParseCtx::with_domain(Domain::Py)).map(|marker| marker.name)
    }

    #[test]
    fn test_read_directive_marker_takes_every_simple_name() {
        // Given / When / Then — known or not
        for written in ["note", "py:function", "a.b", "é", "2x", "c++1", "a_b-c"] {
            let line = format!(".. {written}:: text");
            let expected = is_simple_reference_name(written).then_some(written);
            assert_eq!(name(&line), expected, "{line}");
        }
        assert_eq!(name(".. typo ::"), Some("typo"));
        assert_eq!(name("  ..   typo::"), Some("typo"));
    }

    #[test]
    fn test_read_directive_marker_leaves_comments_alone() {
        // Given / When / Then
        for line in [
            ".. this comment names std::vector",
            ".. std::vector",
            ".. For example::",
            ".. .. index::",
            ".. # note::",
            ".. a-::",
            ".. e\u{301}::",
            ".. typo  ::",
            ".. typo:::",
            ".. _std::vector: https://example.org",
            ".. [1] see:: this",
            ".. ::",
            ".. | a::",
            ".. |a| replace::",
            "...note::",
            "note::",
        ] {
            assert_eq!(name(line), None, "{line}");
        }
    }

    #[test]
    fn test_read_directive_marker_takes_a_known_directive_however_it_is_spaced() {
        // Given — docutils drops each of these as a comment
        // When / Then
        assert_eq!(name(".. image::logo.png"), Some("image"));
        assert_eq!(name(".. note  :: Text"), Some("note"));
        assert_eq!(name(".. py:function::f()"), Some("py:function"));
        assert_eq!(name(".. py:module::m"), Some("py:module"));
    }

    #[test]
    fn test_split_marker_splits_whatever_the_name_is() {
        // Given / When / Then
        assert_eq!(
            split_marker("  ..  two words :: x"),
            Some(DirectiveMarker {
                name: "two words",
                name_start: 6,
                end: 18,
            })
        );
        assert_eq!(split_marker(".. no colons"), None);
    }

    #[test]
    fn test_read_directive_marker_takes_a_mistyped_directive_name() {
        // Given / When / Then — docutils drops each of these as a comment
        assert_eq!(name(".. code block:: python"), Some("code block"));
        assert_eq!(name(".. note-::"), Some("note-"));
        assert_eq!(name(".. code_block  ::"), Some("code_block"));
        // Text glued to the colons makes it prose naming something else.
        assert_eq!(name(".. class method::call"), None);
    }

    #[test]
    fn test_is_blank_or_end_refuses_text() {
        // Given / When / Then
        assert!(is_blank_or_end(""));
        assert!(is_blank_or_end(" x"));
        assert!(!is_blank_or_end("x"));
    }

    #[test]
    fn test_is_marker_by_its_shape_follows_docutils() {
        // Given
        let shaped = |line| is_marker_by_its_shape(line, &split_marker(line).unwrap());

        // When / Then
        assert!(shaped(".. a::"));
        assert!(shaped(".. a :: b"));
        assert!(!shaped(".. a  :: b"));
        assert!(!shaped(".. a::b"));
        assert!(!shaped(".. a b::"));
    }

    #[test]
    fn test_is_known_directive_asks_every_vocabulary() {
        // Given
        let ctx = ParseCtx::with_domain(Domain::Py);

        // When / Then — the table, a scope, a domain object, and none
        for known in ["note", "py:module", "function"] {
            assert!(is_known_directive(known, &ctx), "{known}");
        }
        assert!(!is_known_directive("typo", &ctx));
    }

    #[test]
    fn test_directive_spelling_answers_with_the_known_name() {
        // Given
        let ctx = ParseCtx::with_domain(Domain::Py);

        // When / Then
        assert_eq!(directive_spelling("note", &ctx).as_deref(), Some("note"));
        assert_eq!(directive_spelling("NOTE", &ctx).as_deref(), Some("note"));
        assert_eq!(
            directive_spelling("C:Function", &ctx).as_deref(),
            Some("c:function")
        );
        assert_eq!(directive_spelling("Typo", &ctx), None);
        // Bare only in its default domain, as in lower case.
        assert_eq!(directive_spelling("Macro", &ctx), None);
    }

    #[test]
    fn test_opens_directive_answers_for_a_line() {
        // Given
        let ctx = ParseCtx::with_domain(Domain::Py);

        // When / Then
        assert!(opens_directive(".. note::", &ctx));
        assert!(opens_directive(".. |a| text", &ctx));
        assert!(!opens_directive(".. note", &ctx));
    }
}
