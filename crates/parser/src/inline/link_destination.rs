//! Reading a link destination: the text inside an embedded reference's
//! `<…>`, or after a hyperlink target's colon.
//!
//! docutils reads both the same way, which is why one function serves the
//! inline scan and the block-level target parser: text ending in an
//! *unescaped* underscore names another target (an alias, or indirect
//! target), and anything else is a URI with its whitespace removed — so a
//! long URL may wrap over lines, and a relative `page.html` or `#anchor` is a
//! URI like any other. Whether the underscore is escaped is only visible
//! before unescaping, which is why the decision is made here, once, and
//! recorded as a [`LinkDestination`] rather than left in a string for the
//! renderer to guess at.

use rinx_ast::{LinkDestination, TargetName};

use super::escapes::{EscapedText, MARKER, is_escaped_at, unescape};
use super::simple_name::is_simple_reference_name;

/// The destination `escaped` — text whose backslash escapes are already
/// markers, as the inline scan sees it — stands for.
pub(super) fn read_link_destination(escaped: &str) -> LinkDestination {
    let trimmed = escaped.trim();
    if let Some(name) = trimmed.strip_suffix('_')
        && !is_escaped_at(trimmed, name.len())
    {
        // A phrase name is written in backquotes after a target's colon:
        // `.. _Layout: `Layouts`_`.
        let name = name
            .strip_prefix('`')
            .and_then(|inner| inner.strip_suffix('`'))
            .unwrap_or(name);
        return LinkDestination::Name(TargetName::new(&unescape(name)));
    }
    LinkDestination::Uri(read_uri(trimmed))
}

/// The URI `escaped` stands for: its whitespace, which only wraps it, is
/// dropped, and an escaped blank or line end is one space of the URI.
fn read_uri(escaped: &str) -> String {
    let escaped_line_end = format!("{MARKER}\n");
    let parts: Vec<String> = escaped
        .split(&format!("{MARKER} "))
        .flat_map(|part| part.split(&escaped_line_end))
        .map(|part| unescape(&part.split_whitespace().collect::<String>()))
        .collect();
    parts.join(" ")
}

/// The destination written after a hyperlink target's colon, from its raw
/// source text — the form the block-level target parser holds — which may
/// wrap over several lines.
///
/// Narrower about aliases than an embedded `<…>` is, as in docutils
/// (`Body.is_reference`): only a simple name or a backquoted phrase before the
/// `_` names a target, so a URI ending in an underscore stays a URI.
pub(crate) fn read_target_destination(raw: &str) -> LinkDestination {
    let escaped = EscapedText::new(raw);
    match alias_name(escaped.as_str()) {
        Some(name) => LinkDestination::Name(name),
        None => LinkDestination::Uri(read_uri(escaped.as_str().trim())),
    }
}

/// The target `escaped` names when it is exactly one named reference,
/// `` name_ `` or `` `a phrase`_ ``.
fn alias_name(escaped: &str) -> Option<TargetName> {
    let written = escaped.trim().strip_suffix('_')?;
    if is_simple_reference_name(written) {
        return Some(TargetName::new(written));
    }
    let phrase = written.strip_prefix('`')?.strip_suffix('`')?;
    let is_phrase =
        !phrase.is_empty() && phrase.trim() == phrase && !is_escaped_at(phrase, phrase.len());
    is_phrase.then(|| TargetName::new(&unescape(phrase)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_target_destination_reads_an_absolute_uri() {
        // When / Then
        assert_eq!(
            read_target_destination("https://python.org"),
            LinkDestination::Uri("https://python.org".to_string())
        );
    }

    #[test]
    fn test_read_target_destination_reads_a_relative_uri_and_a_fragment() {
        // When / Then — `configparser.rst` links `<#unnamed-sections>`.
        assert_eq!(
            read_target_destination("../howto/index.html"),
            LinkDestination::Uri("../howto/index.html".to_string())
        );
        assert_eq!(
            read_target_destination("#unnamed-sections"),
            LinkDestination::Uri("#unnamed-sections".to_string())
        );
    }

    #[test]
    fn test_read_target_destination_removes_whitespace_from_a_wrapped_uri() {
        // When / Then
        assert_eq!(
            read_target_destination("https://example.com/a/\n   very/long/path"),
            LinkDestination::Uri("https://example.com/a/very/long/path".to_string())
        );
    }

    #[test]
    fn test_read_target_destination_reads_an_alias() {
        // When / Then
        assert_eq!(
            read_target_destination("interp-isolation_"),
            LinkDestination::Name(TargetName::new("interp-isolation"))
        );
    }

    #[test]
    fn test_read_target_destination_reads_a_backquoted_phrase_alias() {
        // When / Then — `tkinter.ttk.rst`'s `.. _Layout: `Layouts`_`.
        assert_eq!(
            read_target_destination("`Layouts`_"),
            LinkDestination::Name(TargetName::new("Layouts"))
        );
    }

    #[test]
    fn test_read_target_destination_keeps_an_escaped_trailing_underscore_in_a_uri() {
        // When / Then
        assert_eq!(
            read_target_destination(r"https://example.com/name\_"),
            LinkDestination::Uri("https://example.com/name_".to_string())
        );
    }

    #[test]
    fn test_read_target_destination_reads_an_alias_only_where_docutils_names_a_reference() {
        // Given — a trailing underscore after what is no simple name and no
        // backquoted phrase, as docutils' `is_reference` decides
        for (raw, uri) in [
            ("https://example.com/name_", "https://example.com/name_"),
            (
                "https://example.com/\n   name_",
                "https://example.com/name_",
            ),
            ("two words_", "twowords_"),
            ("a__", "a__"),
            ("` a`_", "`a`_"),
            ("``_", "``_"),
        ] {
            // When / Then
            assert_eq!(
                read_target_destination(raw),
                LinkDestination::Uri(uri.to_string()),
                "for {raw:?}"
            );
        }
    }

    #[test]
    fn test_read_target_destination_joins_a_phrase_alias_wrapped_over_lines() {
        // When / Then
        assert_eq!(
            read_target_destination("`the other\n   target`_"),
            LinkDestination::Name(TargetName::new("the other target"))
        );
    }

    #[test]
    fn test_read_uri_keeps_only_escaped_whitespace_as_one_space() {
        // Given — an escaped blank inside a line and one at its end
        for raw in [r"a/ b\ c", "a/\n  b\\\n  c"] {
            // When
            let uri = read_uri(EscapedText::new(raw).as_str());

            // Then
            assert_eq!(uri, "a/b c", "for {raw:?}");
        }
    }
}
