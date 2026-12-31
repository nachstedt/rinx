//! Substitutions, from the settings to the nodes of a page.

use rinx_ast::{Directive, Domain, InlineNode, Node, TokenKind, inline_plain_text};

use super::test_support::{parse_with, places, text};
use crate::context::{LoadedFile, ParseCtx, ParseFileLoader};
use crate::nesting::MAX_NESTING;
use crate::{Parsed, load_parser_config, parse, unplaced};

const EXTENSION: &str = "enable_extensions = [\"substitution\", \"dollarmath\", \"deflist\"]\n";

/// `source` read with the extension and `values`, lines of the table of
/// substitutions.
fn substituted(values: &str, source: &str) -> Parsed {
    parse_with(
        &format!("{EXTENSION}[myst.substitutions]\n{values}"),
        source,
    )
}

/// The nodes of `source` without their places.
fn nodes(values: &str, source: &str) -> Vec<Node> {
    unplaced(&substituted(values, source).document).nodes
}

/// What is reported in `source`, and at which line and column.
fn reported(values: &str, source: &str) -> Vec<(&'static str, u32, u32)> {
    places(&substituted(values, source).document.diagnostics)
}

/// An outline of `nodes`: `p`, `note` and such, and the text in them.
fn outline(nodes: &[Node]) -> String {
    let parts: Vec<_> = nodes.iter().map(outline_of).collect();
    parts.join(" ")
}

fn outline_of(node: &Node) -> String {
    match node {
        Node::Paragraph { content, .. } => format!("p({})", inline_plain_text(content)),
        Node::Heading { text, .. } => format!("h({})", inline_plain_text(text)),
        Node::Directive { directive, .. } => match directive {
            Directive::Admonition { body, .. } => format!("note[{}]", outline(body)),
            Directive::RefusedSource { source, .. } => format!("refused({source})"),
            directive => format!("{directive:?}"),
        },
        Node::BlockQuote { content, .. } => format!("quote[{}]", outline(content)),
        node => format!("{node:?}"),
    }
}

/// The outline of `source`.
fn shown(values: &str, source: &str) -> String {
    outline(&nodes(values, source))
}

/// The page `substitutions` of MyST-Parser's tests, up to its last blocks.
const PAGE: &str = r#"---
myst:
  substitutions:
    text: "- text"
    text_with_nest: >
      output
      with *Markdown*
      {{ nested }}
    nested: nested substitution
    admonition: |
      prefix

      ```{note}
      A note {{ nested }}
      ```
    inline_admonition: |
      ```{note}
      Inline note
      ```
    override: Overridden by front matter
    date: 2020-01-01
    nested_list:
      - item1
    nested_dict:
      key1: value1

---

{{ text_with_nest }}

{{ admonition }}

a {{ text }} b

c {{ text_with_nest }} d

e {{ inline_admonition }} f

{{ conf }}

{{ override }}

{{ env.docname | upper }}

{{ date.strftime("%b %d, %Y") }}

{{ nested_list.0 }}

{{ nested_dict.key1 }}
"#;

#[test]
fn test_the_page_of_myst_parser_reads_as_there() {
    // Given
    let values = "conf = 'This was from the conf'\noverride = 'From conf'";

    // When
    let page = substituted(values, PAGE).document;

    // Then — but for the note in a paragraph, which ends it here
    let expected = [
        "p(output with Markdown nested substitution)",
        "p(prefix)",
        "note[p(A note nested substitution)]",
        "p(a - text b)",
        "p(c output with Markdown nested substitution d)",
        "p(e)",
        "note[p(Inline note)]",
        "p(f)",
        "p(This was from the conf)",
        "p(Overridden by front matter)",
        "p(A)",
        "p(Jan 01, 2020)",
        "p(item1)",
        "p(value1)",
    ];
    assert_eq!(
        outline(&page.nodes).replace('\n', " ").replace("  ", " "),
        expected.join(" ")
    );
    assert_eq!(page.diagnostics, []);
    let other = shown(values, "# Other\n\n{{ override }}\n");
    assert_eq!(other, "h(Other) p(From conf)");
}

#[test]
fn test_a_name_with_a_dash_is_no_subtraction() {
    // Given
    let values = "foo-bar = 'Foobar'\nplain = 'Value'";

    // When / Then
    assert_eq!(
        shown(values, "{{foo-bar}}\n\na {{plain}}\n"),
        "p(Foobar) p(a Value)"
    );
}

#[test]
fn test_a_value_that_uses_itself_is_reported_and_shown_as_written() {
    // Given
    let values = "a = 'x {{ b }}'\nb = 'y {{ a }}'\nc = '{{ c }}'";
    let source = "{{ a }}\n\nz {{ a }}\n\n{{ c }}\n";

    // When / Then
    assert_eq!(
        shown(values, source),
        "p(x y {{ a }}) p(z x y {{ a }}) refused({{ c }})"
    );
    let code = "substitution.circular-reference";
    assert_eq!(
        reported(values, source),
        [(code, 1, 1), (code, 3, 3), (code, 5, 1)]
    );
}

#[test]
fn test_what_cannot_be_evaluated_is_reported_and_shown_as_written() {
    // Given
    let cases = [
        ("{{ missing }}", "substitution.undefined"),
        ("{{ a.b }}", "substitution.undefined"),
        ("{{ env.srcdir }}", "substitution.undefined"),
        ("{{ a | nothing }}", "substitution.invalid-expression"),
        ("{{ a + }}", "substitution.invalid-expression"),
        ("{{ 1 // 0 }}", "substitution.invalid-expression"),
        ("{{ env }}", "substitution.invalid-expression"),
    ];

    for (source, code) in cases {
        // When
        let block = shown("a = 'x'", source);
        let inline = shown("a = 'x'", &format!("é {source} b"));

        // Then
        assert_eq!(block, format!("refused({source})"));
        assert_eq!(inline, format!("p(é {source} b)"));
        assert_eq!(reported("a = 'x'", source), [(code, 1, 1)]);
        assert_eq!(
            reported("a = 'x'", &format!("> é {source} b")),
            [(code, 1, 5)]
        );
    }
}

#[test]
fn test_what_a_value_holds_is_reported_where_it_is_used() {
    // Given — a link that may not be, and a directive there is not
    let values = "a = '[b](javascript:c)'\nd = '''\nx\n\n```{nothing}\n```\n'''";
    let source = "a {{ a }}\n\n- {{ d }}\n";

    // When / Then
    assert_eq!(
        reported(values, source),
        [
            ("link.refused-destination", 1, 3),
            ("directive.unknown", 3, 3)
        ]
    );
}

#[test]
fn test_markup_within_a_value_is_read_in_its_place() {
    // Given
    let values = "a = '*b*'\ne = 1.50\nf = true\nm = '$x$'";

    // When
    let content = |source| match &nodes(values, source)[..] {
        [Node::Paragraph { content, .. }] => content.clone(),
        nodes => panic!("one paragraph: {nodes:?}"),
    };

    // Then
    let b = InlineNode::Emphasis(vec![text("b")]);
    assert_eq!(
        content("**{{ a }}**"),
        [InlineNode::Strong(vec![b.clone()])]
    );
    assert_eq!(content("x {{ a }}y"), [text("x "), b, text("y")]);
    assert_eq!(content("x {{ e }} {{ f }}"), [text("x 1.5 True")]);
    assert_eq!(
        content("`{{ a }}` \\{{ a }}"),
        [InlineNode::Literal("{{ a }}".to_string()), text(" {{ a }}")]
    );
    assert!(matches!(
        content("x {{ m }}")[..],
        [_, InlineNode::Math { .. }]
    ));
}

#[test]
fn test_a_directive_stands_in_a_paragraph_or_cell_only() {
    // Given
    let values = "n = '''\n```{note}\nx\n```'''";
    let refused = "substitution.misplaced-directive";

    // When / Then
    assert_eq!(shown(values, "a {{ n }}\n"), "p(a) note[p(x)]");
    assert_eq!(shown(values, "{{ n }} {{ n }}\n"), "note[p(x)] note[p(x)]");
    let table = nodes(values, "| a |\n|---|\n| b {{ n }} |\n");
    let table = format!("{table:?}");
    assert!(table.contains("Admonition"), "{table}");
    for (source, column) in [("# a {{ n }}\n", 5), ("a *{{ n }}*\n", 4)] {
        assert_eq!(reported(values, source), [(refused, 1, column)]);
        assert!(shown(values, source).contains("{{ n }}"));
    }
}

/// `source` with the attributes of blocks, `{{ n }}` being a note above a
/// paragraph and `{{ c }}` code: the classes of the nodes that have some, `#`
/// and the name of each target and `-` for any other node, and what is reported.
fn attributed(source: &str) -> (String, Vec<(&'static str, u32, u32)>) {
    let settings = "enable_extensions = [\"substitution\", \"attrs_block\"]
                    [myst.substitutions]
                    n = \"```{note}\\nx\\n```\\n\\ny\"
                    c = \"```{code-block} c\\nx\\n```\"\n";
    let parsed = parse_with(settings, source);
    let nodes = unplaced(&parsed.document).nodes;
    let shown = nodes.iter().map(|node| match node {
        Node::Target { name, .. } => format!("#{}", name.value().as_str()),
        Node::Paragraph { classes, .. } if !classes.is_empty() => classes.join("."),
        Node::Directive {
            directive: Directive::CodeBlock(code),
            ..
        } if !code.classes.is_empty() => code.classes.join("."),
        _ => "-".to_string(),
    });
    let shown: Vec<_> = shown.collect();
    (shown.join(" "), places(&parsed.document.diagnostics))
}

#[test]
fn test_each_part_of_a_paragraph_has_its_classes_and_no_block_between_them() {
    for (source, expected) in [
        ("{.a .b}\nc {{ n }}\n", "a.b - -"),
        ("{.a}\nc {{ n }} d {{ c }} e\n", "a - - a - a"),
        ("{.a}\n{{ c }} d\n", "- a"),
        ("{#i .a}\n{{ n }} d\n", "#i - - a"),
        ("- c\n\n{.a}\nc {{ c }} d\n", "- a - a"),
    ] {
        // Given / When / Then
        let expected = (expected.to_string(), vec![]);
        assert_eq!(attributed(source), expected, "{source}");
    }
}

#[test]
fn test_a_paragraph_of_directives_alone_keeps_its_name_but_no_class() {
    // Given
    let source = "{#i .a}\n{{ c }} {{ n }}\n";

    // When / Then — MyST-Parser sets the class on a paragraph around both
    let unused = vec![("attribute.unused", 1, 5)];
    assert_eq!(attributed(source), ("#i - - -".to_string(), unused));
}

#[test]
fn test_a_refused_substitution_beside_a_directive_stands_as_written() {
    // Given — a value that uses itself once the note is read
    let values = "n = '''\n```{note}\nx {{ n }}\n```'''";

    // When / Then
    assert_eq!(
        shown(values, "a {{ n }} b\n"),
        "p(a) note[p(x {{ n }})] p(b)"
    );
    assert_eq!(
        reported(values, "a {{ n }} b\n"),
        [("substitution.circular-reference", 1, 3)]
    );
}

#[test]
fn test_blocks_of_a_value_belong_to_the_page() {
    // Given — a heading with a list, a target and a link definition
    let values = "h = '''\n## H\n\n[r]: https://e.org\n'''";
    let source = "# T\n\n{{ h }}\n\n[a][r]\n\n{{ h }}\n";

    // When
    let page = substituted(values, source).document;

    // Then
    // The links beside it were read before it, as in MyST-Parser
    assert_eq!(outline(&page.nodes), "h(T) h(H) p([a][r]) h(H)");
    assert_eq!(page.diagnostics, [], "the same definition twice is one");
}

#[test]
fn test_an_empty_value_leaves_nothing_on_the_page() {
    // Given
    let source = "{{ e }}\n\n> {{ e }}\n\na{{ e }}\n\n> {{ e }} b\n";

    // When / Then
    assert_eq!(shown("e = ''", source), "p(a) quote[p( b)]");
}

#[test]
fn test_front_matter_in_a_value_is_left_out() {
    // Given
    let values = "h = '''\n---\norphan: true\n---\na\n'''";

    // When
    let page = substituted(values, "{{ h }}\n").document;

    // Then
    assert_eq!(outline(&page.nodes), "p(a)");
    assert!(page.metadata.is_empty());
}

#[test]
fn test_an_expression_knows_the_fields_of_the_page() {
    // Given
    let source = "---\nauthor: Ada\n---\n{{ env.metadata[env.docname].author }}\n";

    // When / Then
    assert_eq!(shown("", source), "p(Ada)");
}

#[test]
fn test_a_block_ends_behind_its_last_character() {
    // Given — a character of two bytes, with a value and without one
    let source = "{{ \"\u{e9}\" }}\n\n{{ \u{e9} }}\n";

    // When
    let page = substituted("", source);

    // Then
    let syntax = &page.source_map.syntax;
    let ends = syntax.tokens.iter().map(|token| token.span.end.column);
    assert_eq!(ends.collect::<Vec<_>>(), [10, 8]);
    let [refused] = &page.document.diagnostics[..] else {
        panic!("one report: {:?}", page.document.diagnostics);
    };
    let place = refused.span.as_ref().expect("a place");
    assert_eq!((place.start.column, place.end.column), (1, 8));
}

#[test]
fn test_nothing_is_replaced_without_the_extension() {
    // Given / When
    let page = parse_with("substitutions = { a = 'b' }", "{{ a }}\n").document;

    // Then
    assert_eq!(outline(&page.nodes), "p({{ a }})");
}

#[test]
fn test_other_delimiters_take_the_place_of_the_braces() {
    // Given
    let settings = "enable_extensions = ['substitution']\nsub_delimiters = ['[', ']']\n\
                    substitutions = { a = 'b [[ c ]]', c = 'd' }";

    // When
    let page = parse_with(settings, "[[ a ]] {{ a }}\n").document;

    // Then
    assert_eq!(outline(&page.nodes), "p(b d {{ a }})");
}

#[test]
fn test_substitutions_nest_no_deeper_than_blocks() {
    // Given — a chain, each value the next one's in a quote or in emphasis
    let chain = |before: &str, behind: &str| {
        let values = (0..100)
            .map(|index| format!("v{index} = '{before}{{{{ v{} }}}}{behind}'\n", index + 1));
        values.collect::<String>()
    };

    for (values, source) in [
        (chain("> ", ""), "{{ v0 }}\n"),
        (chain("*", "*"), "a {{ v0 }}\n"),
        (chain("", ""), "{{ v0 }}\n"),
    ] {
        // When
        let found = reported(&values, source);

        // Then
        let [.., (code, 1, _)] = found[..] else {
            panic!("a report: {found:?}");
        };
        assert_eq!(code, "substitution.depth-exceeded");
        assert!(found.len() <= 2, "{found:?}");
    }
    const { assert!(MAX_NESTING < 100) };
}

#[test]
fn test_what_a_value_repeats_is_reported_once() {
    // Given — the same fault three times in each of two values
    let values =
        "a = '''\n{{ b }}\n\n{{ b }}\n\n{{ b }}'''\nb = '''\n{{ c }}\n\n{{ c }}\n\n{{ d }}'''";

    // When / Then
    let code = "substitution.undefined";
    assert_eq!(reported(values, "{{ a }}\n"), [(code, 1, 1), (code, 1, 1)]);
}

#[test]
fn test_substitutions_that_multiply_are_stopped() {
    // Given — ten of the next in each of twelve values
    let values = (0..12).map(|index| {
        let next = format!("{{{{ v{} }}}} ", index + 1);
        format!("v{index} = 'x {}'\n", next.repeat(10))
    });
    let values = values.collect::<String>() + "v12 = 'x'\n";

    // When
    let found = reported(&values, "{{ v0 }}\n");

    // Then
    assert_eq!(found, [("substitution.total-exceeded", 1, 1)]);
}

#[test]
fn test_classes_that_multiply_by_the_parts_of_a_paragraph_are_stopped() {
    // Given — half the budget for each part behind the first
    let class = "a".repeat(8 * 1024 * 1024 - 1024);
    let source =
        format!("{{.{class}}}\nb {{{{ c }}}} d {{{{ c }}}} e {{{{ c }}}} f {{{{ c }}}} g\n");

    // When
    let (shown, reported) = attributed(&source);

    // Then
    let has_class: Vec<_> = shown.split(' ').map(|it| it.starts_with('a')).collect();
    let expected = [true, false, true, false, true, false, false, false, false];
    assert_eq!(has_class, expected);
    assert_eq!(reported, [("substitution.total-exceeded", 1, 2)]);
}

/// Files by their paths.
struct Files(&'static [(&'static str, &'static str)]);

impl ParseFileLoader for Files {
    fn load(&self, path: &str, _: Option<&str>) -> Result<LoadedFile, String> {
        let found = self.0.iter().find(|(known, _)| *known == path);
        let (id, text) = found.ok_or("there is no such file")?;
        Ok(LoadedFile {
            id: (*id).to_string(),
            text: (*text).to_string(),
        })
    }
}

#[test]
fn test_an_included_file_uses_the_values_of_the_page_unless_it_is_rst() {
    // Given — a file in each format, one included by a value
    let files = Files(&[
        (
            "b.md",
            "---\nsubstitutions: {a: 1}\n---\nb {{ a }} {{ c }}\n",
        ),
        (
            "c.rst",
            "c {{ a }}\n\n.. include:: b.md\n   :parser: myst_parser.sphinx_\n",
        ),
    ]);
    let settings = format!(
        "[myst]\n{EXTENSION}[myst.substitutions]\na = 'library'\nc = '!'\n\
         i = '''\n```{{include}} b.md\n```'''"
    );
    let config = load_parser_config(&settings).expect("a valid configuration");
    let ctx = ParseCtx::new(Domain::Py, &files).with_parser_config(&config);
    let source = "---\nmyst: {substitutions: {a: page}}\n---\n\
                  ```{include} b.md\n```\n\n```{eval-rst}\n.. include:: c.rst\n```\n\n{{ i }}\n";

    // When
    let page = parse("a.md", source, &ctx).document;

    // Then
    assert_eq!(
        outline(&page.nodes),
        "p(b page !) p(c {{ a }}) p(b library !) p(b page !)"
    );
    let codes = page.diagnostics.iter().map(|found| found.code.as_str());
    assert_eq!(
        codes.collect::<Vec<_>>(),
        ["front-matter.invalid-setting"; 3]
    );
}

#[test]
fn test_only_the_substitution_itself_is_recorded_for_an_editor() {
    // Given
    let values = "a = '# *b* [c][d] {{ e }}'\ne = 'f'\nn = '```{note}'";

    // When
    let page = substituted(values, "{{ a }}\n\n# e {{ e }}\n\nx {{ n }}\n");

    // Then
    let syntax = &page.source_map.syntax;
    let lines: Vec<_> = syntax.blocks.iter().map(|it| it.lines.start.line).collect();
    assert!(!lines.contains(&1), "{syntax:?}");
    let tokens = syntax.tokens.iter().map(|token| {
        assert_eq!(token.kind, TokenKind::Substitution);
        let (start, end) = (token.span.start, token.span.end);
        (start.line, start.column, end.column)
    });
    assert_eq!(
        tokens.collect::<Vec<_>>(),
        [(1, 1, 8), (3, 5, 12), (5, 3, 10)]
    );
}

#[test]
fn test_a_value_that_could_not_be_read_is_shown_as_written_and_not_reported() {
    // Given — a library that has `v` without knowing its value
    let mut config = load_parser_config(&format!(
        "[myst]\n{EXTENSION}[myst.substitutions]\nw = \"w {{{{ v }}}}\"\n"
    ))
    .expect("valid");
    config.myst.unread_substitutions.names = ["v".to_string()].into();
    let page = |source: &str| {
        let ctx = ParseCtx::new(Domain::Py, &crate::RejectParseFiles).with_parser_config(&config);
        let parsed = parse("a.md", source, &ctx);
        let nodes = unplaced(&parsed.document).nodes;
        (outline(&nodes), places(&parsed.document.diagnostics))
    };
    let front = "---\nmyst:\n  substitutions:\n    v: x\n---\n";

    // When
    let used = page("{{ v }}\n\na {{ v ~ 1 }} b\n\n{{ w }}\n");
    let undefined = page("{{ other }}\n");
    let set = page(&format!("{front}{{{{ v }}}}\n"));
    let beside = page(&format!("{front}a {{{{ v ~ other }}}}\n"));

    // Then
    let shown = "p({{ v }}) p(a {{ v ~ 1 }} b) p(w {{ v }})".to_string();
    assert_eq!(used, (shown, vec![]));
    assert_eq!(undefined.1, [("substitution.undefined", 1, 1)]);
    assert_eq!(set, ("p(x)".to_string(), vec![]));
    assert_eq!(beside.1, [("substitution.undefined", 6, 3)]);
}

#[test]
fn test_no_name_is_undefined_where_others_may_have_a_value() {
    // Given — a library that has `a`, and what else it has is not known
    let mut config = load_parser_config(&format!(
        "[myst]\n{EXTENSION}[myst.substitutions]\na = \"b\"\n"
    ))
    .expect("valid");
    config.myst.unread_substitutions.may_have_more = true;
    let ctx = ParseCtx::new(Domain::Py, &crate::RejectParseFiles).with_parser_config(&config);

    // When
    let parsed = parse("a.md", "{{ a }}\n\n{{ v }}\n\nx {{ a.v }}\n", &ctx);

    // Then
    assert_eq!(
        places(&parsed.document.diagnostics),
        [("substitution.undefined", 5, 3)]
    );
    let nodes = unplaced(&parsed.document).nodes;
    assert!(outline(&nodes).starts_with("p(b) p({{ v }})"));
}

#[test]
fn test_the_page_decides_whether_a_transition_is_at_its_edge() {
    // Given
    let values = "hr = \"---\"\ntwice = \"***\\n***\\n***\"\n";

    // When / Then
    assert_eq!(reported(values, "a\n\n{{ hr }}\n\nb\n"), []);
    assert_eq!(
        reported(values, "{{ hr }}\n\na\n"),
        [("transition.at-document-start", 1, 1)]
    );
    assert_eq!(
        reported(values, "a\n\n{{ hr }}\n"),
        [("transition.at-document-end", 3, 1)]
    );
    assert_eq!(
        reported(values, "a\n\n{{ twice }}\n\nb\n"),
        [("transition.adjacent", 3, 1)]
    );
}
