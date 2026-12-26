//! Markup nested without end through every phase of a build, on a stack
//! smaller than any thread of `rinx` runs with.
//!
//! The parser bounds how deep blocks nest, and every later phase recurses
//! over the tree relying on that. What a level costs differs with the
//! construct and the phase, so each construct holding blocks is nested in
//! itself here and taken through all of them. A stack that is too small
//! aborts the test process, naming the thread after the construct.
//!
//! Emphasis and links nest as well, inside the deepest block. Only Markdown
//! can write that, so those trees are made by hand for the constructs of RST.
//! In that text stands a formula, whose LaTeX nests as deeply as it may.

use rinx_ast::{
    Diagnostic, DiagnosticCode, Document, Domain, HyperlinkTarget, InlineNode, MAX_INLINE_NESTING,
    MarkdownLink, MarkdownTarget, for_each_inline_list_mut, inline_plain_text,
};
use rinx_entity::{EntitySchema, NoReservedNames, load_schema};
use rinx_parser::{ParseCtx, Parsed};
use serde::Deserialize;

/// Three quarters of what a spawned thread gets, the language server's
/// workers among them; the main thread has more.
const STACK: usize = 1536 * 1024;

/// More than the parser follows, whatever the construct.
const LEVELS: usize = 60;

/// `rinx`'s own bound on the JSON it reads back (`artifact_json.rs`).
const MAX_JSON_NESTING: usize = 512;

/// `text`, every line that is not blank indented by `columns`.
fn indented(text: &str, columns: usize) -> String {
    let margin = " ".repeat(columns);
    let mut written = String::new();
    for line in text.lines() {
        if !line.is_empty() {
            written.push_str(&margin);
        }
        written.push_str(line);
        written.push('\n');
    }
    written
}

/// `text` beside and below `marker`.
fn beside(marker: &str, text: &str) -> String {
    let body = indented(text, marker.len());
    format!("{marker}{}", &body[marker.len()..])
}

/// `text` as the content of the directive `marker` opens.
fn directive(marker: &str, text: &str) -> String {
    format!(".. {marker}\n\n{}", indented(text, 3))
}

/// The display width of the longest line of `text`.
fn width(text: &str) -> usize {
    text.lines().map(str::len).max().unwrap_or(0)
}

/// A grid table whose only cell holds `text`.
fn grid_table(text: &str) -> String {
    let width = width(text);
    let border = format!("+{}+\n", "-".repeat(width));
    let mut rows = String::new();
    for line in text.lines() {
        rows.push('|');
        rows.push_str(line);
        rows.push_str(&" ".repeat(width - line.len()));
        rows.push_str("|\n");
    }
    format!("{border}{rows}{border}")
}

/// A simple table whose second column holds `text`.
fn simple_table(text: &str) -> String {
    let border = format!("==  {}\n", "=".repeat(width(text)));
    format!("{border}{}{border}", beside("a   ", text))
}

/// Writes blocks inside one more construct.
type Nest = fn(&str) -> String;

/// Every construct whose content is blocks, under a name for its thread.
const CONSTRUCTS: &[(&str, Nest)] = &[
    ("bullet list", |text| beside("- ", text)),
    ("enumerated list", |text| beside("1. ", text)),
    ("option list", |text| beside("-a  ", text)),
    ("definition list", |text| {
        format!("term\n{}", indented(text, 2))
    }),
    ("block quote", |text| {
        format!("Text.\n\n{}", indented(text, 1))
    }),
    ("grid table", grid_table),
    ("simple table", simple_table),
    ("admonition", |text| directive("note::", text)),
    ("version change", |text| {
        directive("versionadded:: 3.1", text)
    }),
    ("seealso", |text| directive("seealso::", text)),
    ("dropdown", |text| directive("dropdown:: Title", text)),
    ("rst-example", |text| directive("rst-example::", text)),
    ("markup-example", |text| {
        let markdown = directive("myst-example::", "Text.\n");
        let sources = directive("rst-example::", text) + &markdown;
        directive("markup-example::", &sources)
    }),
    ("grid", |text| {
        directive("grid::", &directive("grid-item::", text))
    }),
    ("glossary", |text| {
        directive("glossary::", &format!("term\n{}", indented(text, 2)))
    }),
    ("figure", |text| {
        directive("figure:: a.png", &format!("Caption.\n\n{text}"))
    }),
    ("table directive", |text| {
        directive("table:: Title", &grid_table(text))
    }),
    ("list-table", |text| {
        directive("list-table::", &beside("* - ", text))
    }),
    ("python class", |text| directive("py:class:: A", text)),
    ("python method", |text| {
        directive("py:method:: A.b(c)", text)
    }),
    ("c function", |text| {
        directive("c:function:: int f(int a)", text)
    }),
    ("option", |text| directive("option:: --a", text)),
    ("if-builder", |text| directive("if-builder:: html", text)),
    ("entity", |text| {
        directive("req:: Title", &directive("rationale::", text))
    }),
    ("entity update", |text| {
        directive("entity-update:: REQ", text)
    }),
];

/// `text` as the content of the directive `opening` starts, in a fence longer
/// than any in it.
fn fence(opening: &str, text: &str) -> String {
    fence_of('`', opening, text)
}

/// [`fence`] of `character`.
fn fence_of(character: char, opening: &str, text: &str) -> String {
    let runs = text.split(|other| other != character).map(str::len);
    let marker = character
        .to_string()
        .repeat(runs.max().unwrap_or(0).max(2) + 1);
    format!("{marker}{opening}\n{text}{marker}\n")
}

/// Every construct of Markdown whose content is blocks.
const MARKDOWN_CONSTRUCTS: &[(&str, Nest)] = &[
    ("Markdown bullet list", |text| beside("- ", text)),
    ("Markdown enumerated list", |text| beside("1. ", text)),
    ("Markdown task list", |text| {
        beside("- ", &format!("[ ] a\n\n{text}"))
    }),
    ("Markdown definition list", |text| {
        format!("term\n{}", beside(": ", text))
    }),
    ("Markdown further definition", |text| {
        format!("term\n: a\n{}", beside(": ", text))
    }),
    ("Markdown quote", |text| {
        let lines = text.lines().map(|line| format!("> {line}\n"));
        lines.collect()
    }),
    ("Markdown alert", |text| {
        let lines = text.lines().map(|line| format!("> {line}\n"));
        format!("> [!NOTE]\n{}", lines.collect::<String>())
    }),
    ("Markdown fence of colons", |text| fence_of(':', "a", text)),
    ("Markdown admonition of colons", |text| {
        fence_of(':', "{note}", text)
    }),
    ("Markdown admonition", |text| fence("{note}", text)),
    ("Markdown version change", |text| {
        fence("{versionadded} 3.1", text)
    }),
    ("Markdown dropdown", |text| {
        fence("{dropdown} Title\n:open:\n", text)
    }),
    ("myst-example", |text| fence("{myst-example}", text)),
    ("Markdown grid", |text| {
        fence("{grid}", &fence("{grid-item}", text))
    }),
    ("Markdown glossary", |text| {
        fence("{glossary}", &format!("term\n{}", indented(text, 2)))
    }),
    ("Markdown figure", |text| {
        fence("{figure} a.png\nCaption.\n", text)
    }),
    ("Markdown list-table", |text| {
        fence("{list-table}", &beside("* - ", text))
    }),
    ("Markdown python class", |text| fence("{py:class} A", text)),
    ("Markdown if-builder", |text| {
        fence("{if-builder} html", text)
    }),
    ("Markdown entity", |text| {
        fence("{req} Title", &fence("{rationale}", text))
    }),
    ("Markdown quoted directive in a list", |text| {
        let quoted = fence("{note}", text);
        let lines = quoted.lines().map(|line| format!("> {line}\n"));
        beside("- ", &lines.collect::<String>())
    }),
];

/// The constructs of both formats, with the name of a document in it.
fn constructs() -> impl Iterator<Item = (&'static str, &'static str, Nest)> {
    let rst = CONSTRUCTS
        .iter()
        .map(|(name, nest)| ("deep.rst", name, nest));
    let markdown = MARKDOWN_CONSTRUCTS
        .iter()
        .map(|(name, nest)| ("deep.md", name, nest));
    rst.chain(markdown)
        .map(|(path, name, nest)| (path, *name, *nest))
}

/// The schema the entity constructs above are read with.
fn schema() -> EntitySchema {
    load_schema(
        r#"
        [[entity_type]]
        name = "req"
        argument = { fields = ["title"] }

          [[entity_type.attribute]]
          name = "title"
          type = "string"

          [[entity_type.section]]
          name = "rationale"
        "#,
        &NoReservedNames,
    )
    .expect("the test schema should load")
}

/// `levels` of the construct `nest` writes, inside each other.
fn nested(nest: Nest, levels: usize) -> String {
    (0..levels).fold("innermost\n".to_string(), |text, _| nest(&text))
}

/// Runs `work` on a thread called `name` with [`STACK`] bytes of stack.
fn on_a_small_stack<T: Send + 'static>(name: &str, work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .name(name.to_string())
        .stack_size(STACK)
        .spawn(work)
        .expect("a thread")
        .join()
        .unwrap_or_else(|_| panic!("{name} fails"))
}

/// What a build makes of one document.
struct Built {
    diagnostics: Vec<Diagnostic>,
    html: String,
    json_nesting: usize,
}

/// `text`, of the document at `path`, parsed with the test schema and every
/// extension of Markdown that nests.
fn parse(path: &str, text: &str) -> Parsed {
    parse_with("", path, text)
}

/// The same with `values`, lines of the table of substitutions.
fn parse_with(values: &str, path: &str, text: &str) -> Parsed {
    let schema = schema();
    let extensions = "[myst]\nlinks_external_new_tab = true\nfence_as_directive = [\"tip\", \"figure\", \"c:function\"]\nenable_extensions = [\"alert\", \"amsmath\", \"attrs_block\", \"attrs_inline\", \"colon_fence\", \"deflist\", \
                      \"dollarmath\", \"gfm_autolink\", \"html_admonition\", \"html_image\", \"linkify\", \
                      \"replacements\", \"smartquotes\", \"strikethrough\", \"substitution\", \
                      \"tasklist\"]\n[myst.url_schemes]\nhttps = {}\nab = \"{{path}}\"\n\
                      cd = { url = \"{{fragment}}:{{ query }}{{x\", title = \"{{uri}}\", classes = [\"w\"] }\n\
                      [myst.substitutions]\n";
    let config = rinx_parser::load_parser_config(&format!("{extensions}{values}"))
        .expect("a valid configuration");
    let ctx = ParseCtx::with_domain(Domain::Py)
        .with_schema(&schema)
        .with_parser_config(&config);
    rinx_parser::parse(path, text, &ctx)
}

/// What was parsed taken through every later phase of a build that walks a
/// document.
fn build(parsed: Parsed) -> Built {
    let schema = schema();
    let _ = rinx_analyzer::report_duplicate_definitions(&parsed.document, &parsed.source_map);
    let json = serde_json::to_string(&parsed.document).expect("the document serializes");

    let mut reader = serde_json::Deserializer::from_str(&json);
    reader.disable_recursion_limit();
    let read_back = Document::deserialize(&mut reader).expect("the `.ast` deserializes");
    assert_eq!(read_back, parsed.document);
    drop(parsed);

    let documents = [read_back];
    let settings = rinx_analyzer::IndexSettings::new("deep");
    let index = rinx_analyzer::build_project_index_reporting(&documents, &settings, &schema).index;
    let [document] = documents;
    let _ = rinx::doctest_plan::build_doctest_plan(&document);
    let html = rinx_renderer::render(&document, &index, "deep.rst").html;
    Built {
        diagnostics: document.diagnostics,
        html,
        json_nesting: json_nesting(&json),
    }
}

/// How deep the objects and arrays of `json` nest, whose strings hold no
/// brackets.
fn json_nesting(json: &str) -> usize {
    let mut depth = 0_usize;
    json.chars()
        .map(|character| {
            match character {
                '{' | '[' => depth += 1,
                '}' | ']' => depth -= 1,
                _ => {}
            }
            depth
        })
        .max()
        .unwrap_or(0)
}

#[test]
fn test_every_construct_nested_without_end_builds_to_a_page_showing_an_error() {
    // Given
    for (path, name, nest) in constructs() {
        let text = nested(nest, LEVELS);

        // When
        let built = on_a_small_stack(name, move || build(parse(path, &text)));

        // Then
        let too_deep: Vec<_> = built
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == DiagnosticCode::BlockDepthExceeded)
            .map(|diagnostic| diagnostic.span)
            .collect();
        assert!(!too_deep.is_empty(), "{name}: {:?}", built.diagnostics);
        for (at, span) in too_deep.iter().enumerate() {
            assert!(!too_deep[..at].contains(span), "{name}: {span:?} twice");
        }
        assert!(built.html.contains("directive-error"), "{name}");
        assert!(built.html.contains("innermost"), "{name}");
        assert!(
            built.json_nesting < MAX_JSON_NESTING,
            "{name}: {}",
            built.json_nesting
        );
    }
}

#[test]
fn test_substitutions_in_one_another_build_to_a_page() {
    // Given — values that each hold the next: alone, in blocks and in markup
    for (name, before, behind, source) in [
        ("alone", "", "", "{{ v0 }}\n"),
        ("in quotes", "> > ", "", "{{ v0 }}\n"),
        ("in directives", "```{note}\\n", "\\n```", "{{ v0 }}\n"),
        (
            "directives in a text",
            "```{note}\\nb ",
            "\\n```",
            "a {{ v0 }}\n",
        ),
        ("in a cell", "|a|\\n|-|\\n|b ", "|", "{{ v0 }}\n"),
        ("in emphasis", "*a ", "*", "a {{ v0 }}\n"),
        ("in more emphasis", "*a **b ~~c ", "~~***", "a {{ v0 }}\n"),
    ] {
        let values = (0..LEVELS).map(|index| {
            let next = index + 1;
            format!("v{index} = \"{before}{{{{ v{next} }}}}{behind}\"\n")
        });
        let values: String = values.collect();

        // When
        let built = on_a_small_stack(name, move || build(parse_with(&values, "deep.md", source)));

        // Then
        let codes: Vec<_> = built.diagnostics.iter().map(|found| found.code).collect();
        let limits = [
            DiagnosticCode::SubstitutionDepthExceeded,
            DiagnosticCode::BlockDepthExceeded,
            DiagnosticCode::InlineDepthExceeded,
        ];
        assert!(!codes.is_empty(), "{name}");
        assert!(
            codes.iter().all(|code| limits.contains(code)),
            "{name}: {codes:?}"
        );
        assert!(built.html.contains("{{ v"), "{name}");
        assert!(
            built.json_nesting < MAX_JSON_NESTING,
            "{name}: {}",
            built.json_nesting
        );
    }
}

#[test]
fn test_rst_in_deep_markdown_is_held_to_the_same_limit() {
    // Given directives in reStructuredText in directives in Markdown, which
    // each on their own are not too deep
    let note: Nest = |text| directive("note::", text);
    let markdown_note: Nest = |text| fence("{note}", text);
    let rst = fence("{eval-rst}", &nested(note, 20));
    let text = (0..20).fold(rst, |text, _| markdown_note(&text));
    let alone = fence("{eval-rst}", &nested(note, 20));

    // When
    let built = on_a_small_stack("eval-rst", move || build(parse("deep.md", &text)));

    // Then
    let codes = |diagnostics: &[Diagnostic]| {
        let codes = diagnostics.iter().map(|diagnostic| diagnostic.code);
        codes.collect::<Vec<_>>()
    };
    assert_eq!(
        codes(&built.diagnostics),
        [DiagnosticCode::BlockDepthExceeded]
    );
    assert!(built.html.contains("innermost"));
    assert!(!is_cut_off(&parse("deep.md", &alone)));
}

/// Whether `parsed` was cut off for nesting too deeply.
fn is_cut_off(parsed: &Parsed) -> bool {
    parsed
        .document
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == DiagnosticCode::BlockDepthExceeded)
}

/// `core` in `levels` links and emphases inside each other.
fn nested_inline(core: Vec<InlineNode>, levels: usize) -> Vec<InlineNode> {
    (0..levels).fold(core, |content, level| {
        let title = rinx_ast::AdvisoryTitle::new("title");
        vec![match level % 5 {
            0 => InlineNode::Emphasis(content),
            4 => InlineNode::Span {
                content,
                classes: vec!["a".to_string()],
            },
            1 => InlineNode::MarkdownLink(Box::new(MarkdownLink {
                text: content,
                target: MarkdownTarget::Name(level.to_string()),
                title,
                span: None,
                classes: Vec::new(),
            })),
            _ => InlineNode::Hyperlink {
                text: content,
                target: HyperlinkTarget::Uri {
                    uri: rinx_ast::LinkAddress::new(&format!("#{level}")).expect("an address"),
                    title,
                    attributes: None,
                },
                span: None,
            },
        }]
    })
}

/// A formula that nests as deeply as one may.
fn deepest_formula() -> InlineNode {
    InlineNode::Math {
        latex: format!("{}x{}", r"\frac{".repeat(16), "}{y}".repeat(16)),
        display: false,
        span: None,
    }
}

/// As many levels of the construct `nest` writes as the parser follows, the
/// text in the innermost one nested as deeply as inline content may be, and
/// the deepest formula behind it.
fn deepest(path: &str, nest: Nest) -> Parsed {
    let (mut followed, mut cut_off) = (0, LEVELS);
    while cut_off - followed > 1 {
        let levels = usize::midpoint(followed, cut_off);
        if is_cut_off(&parse(path, &nested(nest, levels))) {
            cut_off = levels;
        } else {
            followed = levels;
        }
    }
    let mut parsed = parse(path, &nested(nest, followed));
    let mut deepened = 0;
    for_each_inline_list_mut(&mut parsed.document.nodes, &mut |inlines| {
        if inline_plain_text(inlines) == "innermost" {
            let mut core = std::mem::take(inlines);
            core.push(deepest_formula());
            *inlines = nested_inline(core, MAX_INLINE_NESTING);
            deepened += 1;
        }
    });
    assert_eq!(deepened, 1);
    parsed
}

#[test]
fn test_the_deepest_text_in_the_deepest_block_builds_to_a_page() {
    // Given
    for (path, name, nest) in constructs() {
        // When
        let built = on_a_small_stack(name, move || build(deepest(path, nest)));

        // Then — the outermost link alone is left of them
        assert!(built.html.contains("<em>innermost<span"), "{name}");
        assert_eq!(built.html.matches("<mfrac>").count(), 16, "{name}");
        assert_eq!(built.html.matches("href=\"#").count(), 1, "{name}");
        assert!(
            built.json_nesting < MAX_JSON_NESTING,
            "{name}: {}",
            built.json_nesting
        );
    }
}

#[test]
fn test_markup_in_markdown_nested_without_end_builds_to_a_page() {
    // Given
    let opening: String = (0..LEVELS).map(|_| "*a **b ").collect();
    let text = format!("{opening}core{}\n", "***".repeat(LEVELS));

    // When
    let built = on_a_small_stack("Markdown emphasis", move || build(parse("deep.md", &text)));

    // Then
    assert!(
        built.html.contains("<em>a <strong>b <em>a"),
        "{}",
        built.html
    );
    assert!(built.html.contains("core"));
    assert!(built.json_nesting < MAX_JSON_NESTING);
}

#[test]
fn test_inline_content_nested_to_the_json_bound_is_refused_when_read_back() {
    // Given — the objects and arrays of a text around the emphases, two each
    let levels = MAX_JSON_NESTING / 2 - 4;
    let json = format!(
        r#"{}{{"Text":"core"}}{}"#,
        r#"[{"Strong":"#.repeat(levels) + "[",
        "]".to_string() + &"}]".repeat(levels)
    );
    assert!(json_nesting(&json) <= MAX_JSON_NESTING);

    // When
    let read = on_a_small_stack("read back", move || {
        let mut reader = serde_json::Deserializer::from_str(&json);
        reader.disable_recursion_limit();
        Vec::<InlineNode>::deserialize(&mut reader).map_err(|error| error.to_string())
    });

    // Then
    let error = read.expect_err("deeper than the parser writes");
    assert!(error.contains("inline markup nests more than"), "{error}");
}
