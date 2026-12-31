//! Columns on the first line of an open document whose text the client sent
//! with a byte order mark.
//!
//! Most editors take the mark off the text and count no column for it, as rinx
//! does. One that sends it counts it, as it does any character of the text, so
//! each column of that line is one more in its messages. The mark is taken off
//! the text where it is stored ([`DocumentStore`]), and the columns are converted
//! here, in the messages themselves, so that no feature has to know of it.

use std::str::FromStr;

use lsp_types::Uri;
use lsp_types::request::{Request as _, SemanticTokensFullRequest, SemanticTokensRangeRequest};
use serde_json::Value;

use crate::documents::DocumentStore;

/// Whose columns a message is to have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Columns {
    /// Those of the text without its mark.
    Server,
    /// Those of the text the client sent.
    Client,
}

/// Counts the columns in `params`, sent by the client, as the server does.
pub(super) fn to_server_columns(params: &mut Value, documents: &DocumentStore) {
    if documents.has_any_mark() {
        convert(params, Columns::Server, false, documents);
    }
}

/// Counts the columns in `message`, a notification's parameters or a result
/// about the document `uri`, as the client does.
pub(super) fn to_client_columns(message: &mut Value, uri: Option<&Uri>, documents: &DocumentStore) {
    if documents.has_any_mark() {
        let is_marked = uri.is_some_and(|uri| documents.has_mark(uri));
        convert(message, Columns::Client, is_marked, documents);
    }
}

/// Counts the columns in `result`, of the request `method` about the document
/// `uri`, as the client does. Semantic tokens are numbers without names, each
/// token placed from the one before it, so that only the first one moves.
pub(super) fn result_to_client_columns(
    method: &str,
    result: &mut Value,
    uri: Option<&Uri>,
    documents: &DocumentStore,
) {
    let has_tokens = [
        SemanticTokensFullRequest::METHOD,
        SemanticTokensRangeRequest::METHOD,
    ]
    .contains(&method);
    if !has_tokens {
        return to_client_columns(result, uri, documents);
    }
    if uri.is_some_and(|uri| documents.has_mark(uri))
        && let Some(Value::Array(tokens)) = result.get_mut("data")
        && let [line, column, ..] = tokens.as_mut_slice()
        && *line == 0
    {
        move_column(column, Columns::Client);
    }
}

/// Converts every position in `value`. One is in the document that the nearest
/// object around it names, or else in one that has a mark if `is_marked`.
fn convert(value: &mut Value, columns: Columns, is_marked: bool, documents: &DocumentStore) {
    let fields = match value {
        Value::Array(items) => {
            for item in items {
                convert(item, columns, is_marked, documents);
            }
            return;
        }
        Value::Object(fields) => fields,
        _ => return,
    };
    if let Some(line) = fields.get("line").and_then(Value::as_u64)
        && let Some(character) = fields.get_mut("character")
    {
        if is_marked && line == 0 {
            move_column(character, columns);
        }
        return;
    }
    let is_uri_marked = |uri: &str| Uri::from_str(uri).is_ok_and(|uri| documents.has_mark(&uri));
    let marked_by = |uri: Option<&Value>| uri.and_then(Value::as_str).map(is_uri_marked);
    let document = fields.get("textDocument");
    let own = marked_by(fields.get("uri"))
        .or_else(|| marked_by(document.and_then(|document| document.get("uri"))))
        .unwrap_or(is_marked);
    let target = marked_by(fields.get("targetUri")).unwrap_or(own);
    for (name, field) in fields {
        match (name.as_str(), field) {
            // The edits of each document by its address.
            ("changes", Value::Object(by_uri)) => {
                for (uri, edits) in by_uri {
                    convert(edits, columns, is_uri_marked(uri), documents);
                }
            }
            ("targetRange" | "targetSelectionRange", range) => {
                convert(range, columns, target, documents);
            }
            (_, field) => convert(field, columns, own, documents),
        }
    }
}

/// Moves `column` of a marked line by the mark. A client's cursor before the mark
/// is at the start of the text.
fn move_column(column: &mut Value, columns: Columns) {
    if let Some(number) = column.as_u64() {
        *column = match columns {
            Columns::Server => number.saturating_sub(1),
            Columns::Client => number + 1,
        }
        .into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const MARKED: &str = "file:///marked.rst";
    const PLAIN: &str = "file:///plain.rst";

    /// Two open documents, one of them sent with a mark.
    fn documents() -> DocumentStore {
        let mut documents = DocumentStore::default();
        documents.open(MARKED.parse().unwrap(), 1, "\u{feff}a\nb\n".to_string());
        documents.open(PLAIN.parse().unwrap(), 1, "a\nb\n".to_string());
        documents
    }

    fn at(line: u32, character: u32) -> Value {
        json!({ "line": line, "character": character })
    }

    /// `result` about the document `uri` as the client gets it.
    fn for_client(method: &str, mut result: Value, uri: &str) -> Value {
        let uri = uri.parse().unwrap();
        result_to_client_columns(method, &mut result, Some(&uri), &documents());
        result
    }

    #[test]
    fn test_to_server_columns_takes_the_mark_off_the_first_line_alone() {
        for (uri, line, column, expected) in [
            (MARKED, 0, 3, 2),
            (MARKED, 0, 0, 0),
            (MARKED, 1, 3, 3),
            (PLAIN, 0, 3, 3),
        ] {
            // Given
            let mut params =
                json!({ "textDocument": { "uri": uri }, "position": at(line, column) });

            // When
            to_server_columns(&mut params, &documents());

            // Then
            assert_eq!(
                params["position"],
                at(line, expected),
                "{uri} {line}:{column}"
            );
        }
    }

    #[test]
    fn test_a_position_counts_in_the_document_named_nearest_around_it() {
        // Given
        let range = |line, column| json!({ "start": at(line, column), "end": at(1, 1) });
        let result = json!([
            { "range": range(0, 1), "children": [range(0, 2)] },
            { "uri": PLAIN, "range": range(0, 1) },
            { "originSelectionRange": range(0, 1), "targetUri": PLAIN, "targetRange": range(0, 1) },
            { "edit": { "changes": { MARKED: [range(0, 0)], PLAIN: [range(0, 0)] } } },
            { "edits": [range(0, 1)], "textDocument": { "uri": PLAIN, "version": 1 } },
        ]);

        // When
        let converted = for_client("textDocument/x", result, MARKED);

        // Then
        assert_eq!(
            converted,
            json!([
                { "range": range(0, 2), "children": [range(0, 3)] },
                { "uri": PLAIN, "range": range(0, 1) },
                { "originSelectionRange": range(0, 2), "targetUri": PLAIN, "targetRange": range(0, 1) },
                { "edit": { "changes": { MARKED: [range(0, 1)], PLAIN: [range(0, 0)] } } },
                { "edits": [range(0, 1)], "textDocument": { "uri": PLAIN, "version": 1 } },
            ])
        );
    }

    #[test]
    fn test_only_the_first_semantic_token_moves_and_only_on_the_first_line() {
        let method = SemanticTokensFullRequest::METHOD;
        for (uri, tokens, expected) in [
            (
                MARKED,
                json!([0, 4, 1, 0, 0, 0, 2, 1, 0, 0]),
                json!([0, 5, 1, 0, 0, 0, 2, 1, 0, 0]),
            ),
            (MARKED, json!([1, 4, 1, 0, 0]), json!([1, 4, 1, 0, 0])),
            (MARKED, json!([]), json!([])),
            (PLAIN, json!([0, 4, 1, 0, 0]), json!([0, 4, 1, 0, 0])),
        ] {
            // When
            let converted = for_client(method, json!({ "data": tokens }), uri);

            // Then
            assert_eq!(converted["data"], expected);
        }
        assert_eq!(for_client(method, Value::Null, MARKED), Value::Null);
    }
}
