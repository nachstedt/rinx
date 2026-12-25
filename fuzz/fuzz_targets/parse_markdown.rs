//! Any text as a Markdown document: it must never panic, what is reported must
//! be at a place of the text, and the document must read back from its `.ast`.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rinx_ast::Document;
use rinx_markdown::normalize;
use rinx_parser::ParseCtx;

fuzz_target!(|text: &str| {
    let document = rinx_parser::parse("fuzz.md", text, &ParseCtx::default()).document;
    // The grammar takes a lone carriage return for a line's end, too.
    let ends = normalize(text).matches('\n').count();
    let lines = u32::try_from(ends + 1).expect("a short text");
    for diagnostic in &document.diagnostics {
        if let Some(span) = diagnostic.span {
            assert!(span.start.line <= lines, "{diagnostic:?}");
            assert!(span.start <= span.end, "{diagnostic:?}");
        }
    }
    let ast = serde_json::to_string(&document).expect("the document serializes");
    let read_back: Document = serde_json::from_str(&ast).expect("the `.ast` deserializes");
    assert_eq!(read_back, document);
});
