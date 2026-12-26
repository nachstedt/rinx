//! Any text as a Markdown document, half of them with every extension: it must
//! never panic, what is reported must be at a place of the text, the document
//! must read back from its `.ast`, and no link or image of it may lead a browser
//! to a script, a local file or a page made of data.

#![no_main]

mod read_back;

use std::sync::LazyLock;

use libfuzzer_sys::fuzz_target;
use read_back::read_back;
use rinx_ast::{Document, HyperlinkTarget, InlineNode, Node, for_each_inline_list, inline_nodes};
use rinx_index::ProjectIndex;
use rinx_markdown::normalize;
use rinx_parser::{ParseCtx, ParserConfig, load_parser_config};

/// A configuration with every extension rinx has.
static EXTENDED: LazyLock<ParserConfig> = LazyLock::new(|| {
    let extensions = "[myst]\nlinks_external_new_tab = true\nfence_as_directive = [\"tip\", \"figure\", \"c:function\"]\nenable_checkboxes = true\nstrikethrough_single_tilde = true\n\
                      dmath_double_inline = true\n\
                      title_to_header = true\n\
                      enable_extensions = [\"alert\", \"amsmath\", \"attrs_block\", \"attrs_inline\", \"colon_fence\", \"deflist\", \
                      \"dollarmath\", \"gfm_autolink\", \"html_admonition\", \"html_image\", \"linkify\", \
                      \"replacements\", \"smartquotes\", \"strikethrough\", \"substitution\", \
                      \"tasklist\"]\n\
                      [myst.url_schemes]\nhttps = {}\nab = \"{{path}}\"\n\
                      cd = { url = \"{{fragment}}:{{ query }}{{x\", title = \"{{uri}}\", classes = [\"w\"] }\n\
                      [myst.substitutions]\na = \"b *c* {{ e }}\"\ne = \"{{ a }} [d]\"\n\
                      n = \"```{note} {{ a }}\\n- {{ m[0] }}\\n```\"\nm = [1, 2020-01-02]\n";
    load_parser_config(extensions).expect("a valid configuration")
});

/// The links and images that `document` writes in the syntax of Markdown, each
/// without its text. Raw HTML, directives and roles are the author's own.
fn links(document: &Document) -> Vec<InlineNode> {
    let mut found = Vec::new();
    for_each_inline_list(&document.nodes, &mut |list| {
        for node in inline_nodes(list) {
            let mut node = node.clone();
            match &mut node {
                InlineNode::Hyperlink {
                    text,
                    target: HyperlinkTarget::Uri { .. } | HyperlinkTarget::Autolink { .. },
                    ..
                } => text.clear(),
                InlineNode::MarkdownLink(link) => link.text.clear(),
                InlineNode::InlineImage(_) => {}
                _ => continue,
            }
            found.push(node);
        }
    });
    found
}

/// Whether a browser takes `value`, that of an attribute, for an address that
/// runs a script, or opens a local file or data other than a picture. It drops
/// control characters and spaces around an address, and tabs and line endings.
fn is_dangerous(value: &str) -> bool {
    let read: String = value
        .replace("&amp;", "&")
        .trim_matches(|character| character <= ' ')
        .chars()
        .filter(|character| !matches!(character, '\t' | '\n' | '\r'))
        .collect();
    let read = read.to_ascii_lowercase();
    let pictures = ["gif;", "png;", "jpeg;", "webp;"].map(|kind| format!("data:image/{kind}"));
    ["javascript:", "vbscript:", "file:", "data:"]
        .iter()
        .any(|scheme| read.starts_with(scheme))
        && !pictures.iter().any(|picture| read.starts_with(picture))
}

fuzz_target!(|text: &str| {
    let ctx = match text.len() % 2 {
        0 => ParseCtx::default(),
        _ => ParseCtx::default().with_parser_config(&EXTENDED),
    };
    let document = rinx_parser::parse("fuzz.md", text, &ctx).document;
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
    let read_back = read_back(&ast);
    assert_eq!(read_back, document);

    // Embedded reStructuredText may write any address, as anywhere else.
    if text.contains("eval-rst") {
        return;
    }
    let page = Document::new(
        "fuzz.md".to_string(),
        vec![Node::paragraph(links(&read_back))],
    );
    let html = rinx_renderer::render(&page, &ProjectIndex::default(), "fuzz").html;
    for attribute in [" href=\"", " src=\""] {
        for rest in html.split(attribute).skip(1) {
            let value = rest.split('"').next().unwrap_or_default();
            assert!(!is_dangerous(value), "{value:?}");
        }
    }
});
