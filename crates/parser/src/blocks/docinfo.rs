//! The document-level field list Sphinx calls file-wide metadata.
//!
//! Deliberately *not* general field-list support, which is its own unimplemented
//! feature: only the field list at the head of a document is read, and only as
//! raw strings. That is exactly where Sphinx requires `:orphan:` and `:no-search:`,
//! the fields that currently mean anything, so this is the minimum that makes
//! them work rather than a half-built version of a construct that deserves a proper
//! implementation.
//!
//! What may stand above it is [`crate::document_head`]'s to say.
//!
//! The lines are *consumed*, bodies included, so they never reach the block
//! parser: Sphinx takes its metadata off the page as well. Only an abstract and
//! a dedication stay on it.

use std::collections::BTreeMap;
use std::ops::Range;

use super::field_marker::split_field_marker;
use super::indented_block::IndentedBlock;

/// The field list at the head of a document.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct DocumentMetadata {
    /// Each field's body as written, dedented; the last of a name wins, as in
    /// Sphinx.
    pub(super) fields: BTreeMap<String, String>,
    /// The lines of each field docutils shows on the page, above the
    /// document's own content, rather than taking off it.
    pub(super) displayed: Vec<Range<usize>>,
    /// Index of the first line after the list, blank lines it ends with
    /// included; zero when there is none.
    pub(super) end: usize,
}

/// Reads the field list `lines`, from the head of a document, open with.
///
/// Blank lines may precede it and separate its fields, and a field's body is
/// every line below its marker that is blank or indented. A comment, a
/// directive or any prose ends the list.
pub(super) fn read_document_metadata(lines: &[&str]) -> DocumentMetadata {
    let mut metadata = DocumentMetadata::default();
    while let Some(marker) = (metadata.end..lines.len()).find(|&at| !lines[at].trim().is_empty()) {
        let line = lines[marker].trim_end();
        let Some((name, value)) = split_field_marker(line) else {
            break;
        };
        let text = value.trim_start();
        let column = (!text.is_empty()).then(|| line.chars().count() - text.chars().count());
        let body = IndentedBlock::after_marker(lines, marker, 0, column);
        if is_displayed(name) && !body.lines.is_empty() {
            metadata.displayed.push(marker..body.end);
        }
        metadata
            .fields
            .insert(name.to_string(), body.lines.join("\n"));
        metadata.end = body.end;
    }
    metadata
}

/// Whether docutils' `DocInfo` transform makes a topic of the field `name`,
/// which Sphinx leaves on the page when it takes the others off.
pub(crate) fn is_displayed(name: &str) -> bool {
    ["abstract", "dedication"]
        .iter()
        .any(|topic| name.eq_ignore_ascii_case(topic))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reads_a_leading_field() {
        // Given
        let lines = vec![":orphan:", "", "Title", "====="];

        // When
        let DocumentMetadata { fields, end, .. } = read_document_metadata(&lines);

        // Then
        assert_eq!(fields.get("orphan"), Some(&String::new()));
        assert_eq!(end, 2);
    }

    #[test]
    fn test_reads_a_field_with_a_value() {
        // Given
        let lines = vec![":tocdepth: 2", "", "Title"];

        // When
        let DocumentMetadata { fields, end, .. } = read_document_metadata(&lines);

        // Then
        assert_eq!(fields.get("tocdepth"), Some(&"2".to_string()));
        assert_eq!(end, 2);
    }

    #[test]
    fn test_reads_several_consecutive_fields() {
        // Given
        let lines = vec![":orphan:", ":tocdepth: 2", "", "Title"];

        // When
        let DocumentMetadata { fields, end, .. } = read_document_metadata(&lines);

        // Then
        assert_eq!(fields.len(), 2);
        assert_eq!(end, 3);
    }

    #[test]
    fn test_allows_blank_lines_before_the_block() {
        // Given
        let lines = vec!["", "", ":orphan:", "", "Title"];

        // When
        let DocumentMetadata { fields, end, .. } = read_document_metadata(&lines);

        // Then — the blanks are consumed with the block.
        assert!(fields.contains_key("orphan"));
        assert_eq!(end, 4);
    }

    #[test]
    fn test_ignores_a_field_list_after_content() {
        // Given — only a *leading* block is metadata, which is where Sphinx
        // requires `:orphan:`.
        let lines = vec!["Title", "=====", "", ":orphan:"];

        // When
        let DocumentMetadata { fields, end, .. } = read_document_metadata(&lines);

        // Then
        assert!(fields.is_empty());
        assert_eq!(end, 0);
    }

    #[test]
    fn test_ignores_a_document_with_no_field_list() {
        // Given
        let lines = vec!["Title", "====="];

        // When
        let DocumentMetadata { fields, end, .. } = read_document_metadata(&lines);

        // Then
        assert!(fields.is_empty());
        assert_eq!(end, 0);
    }

    #[test]
    fn test_stops_at_a_directive() {
        // Given — `.. note::` is not a field, so nothing here is metadata.
        let lines = vec![".. note::", "", "   Hi"];

        // When
        let DocumentMetadata { fields, end, .. } = read_document_metadata(&lines);

        // Then
        assert!(fields.is_empty());
        assert_eq!(end, 0);
    }

    #[test]
    fn test_stops_at_an_indented_line() {
        // Given — an indented `:x:` is part of some other construct.
        let lines = vec!["   :orphan:", "", "Title"];

        // When
        let DocumentMetadata { fields, end, .. } = read_document_metadata(&lines);

        // Then
        assert!(fields.is_empty());
        assert_eq!(end, 0);
    }

    #[test]
    fn test_ignores_a_line_missing_its_closing_colon() {
        // Given
        let lines = vec![":oops", "", "Title"];

        // When
        let DocumentMetadata { fields, end, .. } = read_document_metadata(&lines);

        // Then
        assert!(fields.is_empty());
        assert_eq!(end, 0);
    }

    #[test]
    fn test_ignores_a_role_opening_the_document() {
        // Given — `:func:`spawn`` is an inline role, not a field: docutils
        // requires whitespace or end-of-line after a field's closing colon.
        let lines = vec![r":func:`spawn`", "", "More prose."];

        // When
        let DocumentMetadata { fields, end, .. } = read_document_metadata(&lines);

        // Then
        assert!(fields.is_empty(), "{fields:?}");
        assert_eq!(end, 0);
    }

    #[test]
    fn test_ignores_a_name_with_a_leading_space() {
        // Given
        let lines = vec![": oops: value"];

        // When
        let DocumentMetadata { fields, .. } = read_document_metadata(&lines);

        // Then
        assert!(fields.is_empty());
    }

    #[test]
    fn test_handles_an_empty_document() {
        // Given
        let lines: Vec<&str> = vec![];

        // When
        let DocumentMetadata { fields, end, .. } = read_document_metadata(&lines);

        // Then
        assert!(fields.is_empty());
        assert_eq!(end, 0);
    }

    #[test]
    fn test_handles_an_all_blank_document() {
        // Given
        let lines = vec!["", "  ", ""];

        // When
        let DocumentMetadata { fields, end, .. } = read_document_metadata(&lines);

        // Then
        assert!(fields.is_empty());
        assert_eq!(end, 0);
    }

    /// The body [`read_document_metadata`] reads for the field `a` of `lines`,
    /// and the line it goes on at.
    fn body_of_a(lines: &[&str]) -> (String, usize) {
        let metadata = read_document_metadata(lines);
        (metadata.fields["a"].clone(), metadata.end)
    }

    #[test]
    fn test_reads_a_body_below_the_marker() {
        // Given / When / Then — directly below, and past a blank line
        assert_eq!(body_of_a(&[":a:", "   x", "T"]), ("x".to_string(), 2));
        assert_eq!(body_of_a(&[":a:", "", "  x", "T"]), ("x".to_string(), 3));
    }

    #[test]
    fn test_dedents_a_body_by_its_least_indented_line_below_the_marker() {
        // Given — lines indented more and less than the text beside the marker
        let lines = [":a: x", "      y", "", " z", "", "T"];

        // When / Then
        assert_eq!(body_of_a(&lines), ("x\n     y\n\nz".to_string(), 5));
    }

    #[test]
    fn test_measures_the_marker_in_characters() {
        // Given / When
        let metadata = read_document_metadata(&[":ä:  ö"]);

        // Then
        assert_eq!(metadata.fields["ä"], "ö");
    }

    #[test]
    fn test_goes_on_past_blank_lines_between_fields() {
        // Given / When
        let metadata = read_document_metadata(&[":a:", "", ":b: y", "", "Text"]);

        // Then
        assert_eq!(metadata.fields.len(), 2);
        assert_eq!(metadata.end, 4);
    }

    #[test]
    fn test_keeps_the_last_of_two_fields_of_one_name() {
        // Given / When / Then
        assert_eq!(body_of_a(&[":a: x", ":a: y"]), ("y".to_string(), 2));
    }

    #[test]
    fn test_displays_only_an_abstract_and_a_dedication_with_a_body() {
        // Given
        let lines = [
            ":a: x",
            ":Abstract:",
            "   y",
            "",
            ":dedication: z",
            ":abstract:",
        ];

        // When
        let metadata = read_document_metadata(&lines);

        // Then
        assert_eq!(metadata.displayed, [1..4, 4..5]);
    }

    #[test]
    fn test_is_displayed_ignores_case() {
        // Given / When / Then
        assert!(is_displayed("Abstract") && is_displayed("dedication"));
        assert!(!is_displayed("orphan") && !is_displayed("abstracts"));
    }
}
