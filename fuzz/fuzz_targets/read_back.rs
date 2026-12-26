//! Reading a document from its `.ast`, for the targets that write one.

use rinx_ast::Document;
use serde::Deserialize;

/// The document that `ast` holds. As in the build, it may nest deeper than
/// `serde_json` allows by default: the parser bounds how deep it does.
pub fn read_back(ast: &str) -> Document {
    let mut reader = serde_json::Deserializer::from_str(ast);
    reader.disable_recursion_limit();
    Document::deserialize(&mut reader).expect("the `.ast` deserializes")
}
