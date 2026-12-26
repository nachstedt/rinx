//! What an option says at the cursor, in either format: the ids of a relation, the
//! name or id a directive is given. In Markdown the document's latest parse says
//! which lines are options; an `{eval-rst}` in it is read as reStructuredText.

use lsp_types::Uri;
use rinx_ast::SourceFormat;

use super::state::ServerState;
use crate::completion::{
    DirectiveContext, ValueContext, directive_at, embedded_rst, identity_line,
    identity_marker_line, written_value,
};
use crate::diagnostics::ParsedSource;

/// The line with the marker of the directive whose identity line `line` of
/// `lines` states, which are those of the document `parsed`: the marker itself,
/// or its option `id`.
pub(super) fn entity_line(parsed: &ParsedSource, lines: &[&str], line: usize) -> Option<usize> {
    if !parsed.is_markdown() {
        return identity_marker_line(lines, line);
    }
    let syntax = &parsed.source_map.syntax;
    if let Some(rst) = embedded_rst(lines, syntax, line) {
        let lines: Vec<&str> = rst.iter().map(String::as_str).collect();
        return identity_marker_line(&lines, line);
    }
    identity_line(lines, syntax, line)
}

impl ServerState {
    /// The option value on line `line` (0-based) of the open document `uri`, with
    /// the cursor at character index `cursor`, and the format it is written in.
    pub(super) fn option_value_at(
        &self,
        uri: &Uri,
        line: u32,
        cursor: usize,
    ) -> Option<(ValueContext, SourceFormat)> {
        let text = &self.documents.get(uri)?.text;
        let lines: Vec<&str> = text.lines().collect();
        let line = line as usize;
        let rst_value = |lines: &[&str]| match directive_at(lines, line, cursor) {
            Some(DirectiveContext::Value(value)) => Some((value, SourceFormat::Rst)),
            _ => None,
        };
        let parsed = self.tracked.get(uri).map(|tracked| &tracked.parsed);
        let Some(parsed) = parsed.filter(|parsed| parsed.is_markdown()) else {
            return rst_value(&lines);
        };
        let syntax = &parsed.source_map.syntax;
        if let Some(rst) = embedded_rst(&lines, syntax, line) {
            return rst_value(&rst.iter().map(String::as_str).collect::<Vec<_>>());
        }
        let value = written_value(&lines, syntax, line, cursor)?;
        Some((value, SourceFormat::Markdown))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::documents::DocumentStore;
    use crate::project::ParseSettings;
    use crate::server::test_support::*;

    #[test]
    fn test_option_value_at_reads_options_of_either_format() {
        // Given
        let text = "```{note}\n:name: a\n```\n\n```{eval-rst}\n.. note:: x\n   :name: b\n```\n";
        let files = [
            ("conf.py", "extensions = ['myst_parser']\n"),
            ("a.md", text),
            ("b.rst", ".. note:: x\n   :name: c\n"),
        ];
        let (workspace, mut state) = scanned("option_value_at", &files);
        for (file, text) in &files[1..] {
            handle_notification(&mut state, workspace.open(file, text));
        }
        let value = |file, line, cursor| {
            let found = state.option_value_at(&workspace.uri(file), line, cursor);
            found.map(|(value, format)| (value.value, format == SourceFormat::Markdown))
        };

        // When / Then
        assert_eq!(value("a.md", 1, 8), Some(("a".to_string(), true)));
        assert_eq!(value("a.md", 6, 11), Some(("b".to_string(), false)));
        assert_eq!(value("b.rst", 1, 11), Some(("c".to_string(), false)));
        assert_eq!(value("a.md", 0, 5), None);
    }

    #[test]
    fn test_entity_line_is_that_of_the_marker_in_either_format() {
        // Given
        let text = "```{note}\n:id: a\n```\n\n```{eval-rst}\n.. note:: x\n   :id: b\n```\n";
        let lines: Vec<&str> = text.lines().collect();
        let uri: Uri = "file:///a.md".parse().expect("an address");
        let (settings, open) = (ParseSettings::default(), DocumentStore::default());
        let parsed =
            crate::diagnostics::parse_source(&uri, Some("a.md"), None, text, &settings, &open);

        // When / Then
        for (line, expected) in [(0, Some(0)), (1, Some(0)), (6, Some(5)), (2, None)] {
            assert_eq!(entity_line(&parsed, &lines, line), expected, "{line}");
        }
    }
}
