//! What is completed in Markdown, beside the same place in reStructuredText.

use super::bazel_manifest_tests::{bazel_workspace, granted, library, manifest};
use super::test_support::*;
use crate::completion::TextFormat;
use lsp_types::{CompletionItem, CompletionTextEdit};

/// A label above a title, a heading, a term, a class and a picture beside it.
const GUIDE: &str = "(install)=\n# Installing\n\n## First steps\n\n\
    ```{glossary}\nbread\n  Food.\n```\n\n\
    ```{py:class} Oven\n```\n";

/// The configuration of the library: the extensions some places need.
const CONFIG: &str = "[myst]\nheading_anchors = 2\n\
    enable_extensions = [\"colon_fence\", \"substitution\", \"dollarmath\"]\n\
    [myst.substitutions]\nproduct = \"rinx\"\n";

/// A server over the documents `guide.md`, `sub/a.md` and `sub/b.rst`.
fn server(name: &str) -> (Workspace, ServerState) {
    let sources = ["guide.md", "sub/a.md", "sub/b.rst"];
    let library = library(
        "//:docs",
        &sources,
        &serde_json::json!({"parse_config": {"source": "parser.toml"}}),
    );
    let manifest = manifest("//:site", vec![library]);
    let files = [
        ("guide.md", GUIDE),
        ("sub/a.md", "# A\n"),
        ("sub/b.rst", "B\n=\n"),
        ("sub/my pic.png", ""),
        ("parser.toml", CONFIG),
        ("site.lsp_manifest.json", &manifest),
    ];
    let workspace = bazel_workspace(name, &files);
    let state = granted(&workspace).with_completion_format(TextFormat::Snippet);
    (workspace, state)
}

/// The items at the `¦` of `marked`, the text of `file`, when `trigger` was typed.
pub(super) fn items_in(
    (workspace, state): &mut (Workspace, ServerState),
    file: &str,
    marked: &str,
    trigger: Option<&str>,
) -> Vec<CompletionItem> {
    let (before, _) = marked.split_once('¦').expect("a cursor");
    let line = before.matches('\n').count();
    let units = before
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .encode_utf16();
    let at = lsp_types::Position::new(line.try_into().unwrap(), units.count().try_into().unwrap());
    let text = marked.replacen('¦', "", 1);
    handle_notification(state, workspace.open(file, &text));
    match state.complete(&workspace.uri(file), at, trigger) {
        Some(lsp_types::CompletionResponse::List(list)) => list.items,
        _ => Vec::new(),
    }
}

/// `marked` once the item labelled `label` is chosen at its `¦`, its tab stops
/// left in, or `None` when none is offered.
fn chosen(
    server: &mut (Workspace, ServerState),
    file: &str,
    marked: &str,
    label: &str,
) -> Option<String> {
    let items = items_in(server, file, marked, None);
    let item = items.into_iter().find(|item| item.label == label)?;
    let Some(CompletionTextEdit::Edit(edit)) = item.text_edit else {
        panic!("no plain edit");
    };
    let mut edits = item.additional_text_edits.unwrap_or_default();
    edits.push(edit);
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.range.start));
    let text = marked.replacen('¦', "", 1);
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    for edit in edits {
        let line = &mut lines[edit.range.start.line as usize];
        let units: Vec<u16> = line.encode_utf16().collect();
        let part = |units: &[u16]| String::from_utf16(units).expect("whole characters");
        let start = part(&units[..edit.range.start.character as usize]);
        let end = part(&units[edit.range.end.character as usize..]);
        *line = start + &edit.new_text + &end;
    }
    Some(lines.join("\n"))
}

/// A place that both formats complete, the text in each once `label` is chosen.
struct Twin {
    label: &'static str,
    rst: (&'static str, &'static str),
    markdown: (&'static str, &'static str),
}

const TWINS: &[Twin] = &[
    Twin {
        label: "note",
        rst: (".. no¦", ".. note::\n\n   $0"),
        markdown: ("```{no¦", "```{note}\n$0\n```"),
    },
    Twin {
        label: "image",
        rst: (".. ¦", ".. image:: $1$0"),
        markdown: ("```{¦}", "```{image} $1\n```$0"),
    },
    Twin {
        label: "align",
        rst: (".. image:: a.png\n   :al¦", ".. image:: a.png\n   :align: "),
        markdown: (
            "```{image} a.png\n:al¦\n```",
            "```{image} a.png\n:align: \n```",
        ),
    },
    Twin {
        label: "center",
        rst: (
            ".. image:: a.png\n   :align: ce¦",
            ".. image:: a.png\n   :align: center",
        ),
        markdown: (
            "```{image} a.png\n:align: ce¦\n```",
            "```{image} a.png\n:align: center\n```",
        ),
    },
    Twin {
        label: "my pic.png",
        rst: (".. image:: my¦", ".. image:: my pic.png"),
        markdown: ("```{image} my¦\n```", "```{image} my pic.png\n```"),
    },
    Twin {
        label: "term",
        rst: ("é😀 :te¦", "é😀 :term:`$1`$0"),
        markdown: ("é😀 {te¦", "é😀 {term}`$1`$0"),
    },
    Twin {
        label: "install",
        rst: ("é😀 :ref:`in¦` b", "é😀 :ref:`install` b"),
        markdown: ("é😀 {ref}`in¦` b", "é😀 {ref}`install` b"),
    },
    Twin {
        label: "install",
        rst: (":ref:`Text <ins¦", ":ref:`Text <install"),
        markdown: ("{ref}`Text <ins¦", "{ref}`Text <install"),
    },
    Twin {
        label: "../guide",
        rst: (":doc:`¦`", ":doc:`../guide`"),
        markdown: ("{doc}`¦`", "{doc}`../guide`"),
    },
    Twin {
        label: "bread",
        rst: (":term:`b¦", ":term:`bread"),
        markdown: ("{term}`b¦", "{term}`bread"),
    },
    Twin {
        label: "Oven",
        rst: (":py:class:`O¦`", ":py:class:`Oven`"),
        markdown: ("{py:class}`O¦`", "{py:class}`Oven`"),
    },
    Twin {
        label: "toctree.missing-document",
        rst: (".. noqa: to¦", ".. noqa: toctree.missing-document"),
        markdown: ("% noqa: to¦", "% noqa: toctree.missing-document"),
    },
];

#[test]
fn test_what_completes_in_rst_completes_in_markdown_in_its_spelling() {
    // Given
    let mut server = server("markdown_twins");

    for twin in TWINS {
        for (file, (marked, expected)) in [("sub/b.rst", twin.rst), ("sub/a.md", twin.markdown)] {
            // When
            let completed = chosen(&mut server, file, marked, twin.label);

            // Then
            assert_eq!(completed.as_deref(), Some(expected), "{marked:?}");
        }
    }
}

#[test]
fn test_no_spelling_completes_in_the_other_format() {
    // Given
    let mut server = server("markdown_no_twins");

    for twin in TWINS {
        for (file, (marked, _)) in [("sub/a.md", twin.rst), ("sub/b.rst", twin.markdown)] {
            // An option's line in Markdown starts as a role's name does in RST.
            if file == "sub/b.rst" && marked.contains("\n:") {
                continue;
            }
            for trigger in [None, Some("{"), Some("`"), Some(":"), Some(" ")] {
                // When
                let items = items_in(&mut server, file, marked, trigger);

                // Then
                assert_eq!(items, [], "{file}: {marked:?}");
            }
        }
    }
}

#[test]
fn test_markdown_completes_what_only_it_has() {
    // Given
    let mut server = server("markdown_only");
    let cases = [
        // Fences that hold another become longer, and quotes and lists go on.
        (
            "```{note}\n```{ti¦\n```",
            "tip",
            "````{note}\n```{tip}\n$0\n```\n````",
        ),
        ("> - ~~~{ti¦", "tip", "> - ~~~{tip}\n>   $0\n>   ~~~"),
        (":::{ti¦", "tip", ":::{tip}\n$0\n:::"),
        ("```{ev¦", "eval-rst", "```{eval-rst}\n$0\n```"),
        ("```{no¦te} T\n```", "tip", "```{tip} T\n```"),
        // A block that has its end keeps it, also when it was one of code.
        ("```{¦}\na\n```\n\nb", "note", "```{note}\na\n```\n\nb"),
        ("```{¦\na\n```\n\nb", "note", "```{note}\na\n```\n\nb"),
        ("```{no¦}\n```", "note", "```{note}\n```"),
        (
            "```{¦}\n\n```python\na\n```",
            "note",
            "```{note}\n$0\n```\n\n```python\na\n```",
        ),
        // What follows a role that is not closed yet stays.
        (
            "{ref}`¦ and {ref}`install`",
            "install",
            "{ref}`install and {ref}`install`",
        ),
        ("{ref}`in¦ and `a`", "install", "{ref}`install and `a`"),
        ("{ref}`in¦x y` and `a`", "install", "{ref}`install` and `a`"),
        ("{ref}``in¦ `x``", "install", "{ref}``install``"),
        (
            "```{include} a\n:hea¦\n```",
            "heading-offset",
            "```{include} a\n:heading-offset: \n```",
        ),
        (
            "```{image} a\n---\nal¦\n---\n```",
            "align",
            "```{image} a\n---\nalign: \n---\n```",
        ),
        (
            "```{image} a\n---\nalign: ¦\n---\n```",
            "left",
            "```{image} a\n---\nalign: left\n---\n```",
        ),
        // Links.
        ("é😀 [a](¦) b", "../guide.md", "é😀 [a](../guide.md) b"),
        ("[a](b¦", "b.rst", "[a](b.rst"),
        ("[a](/¦", "/guide.md", "[a](/guide.md"),
        (
            "[a](../guide.md#fi¦)",
            "../guide.md#first-steps",
            "[a](../guide.md#first-steps)",
        ),
        (
            "[a](../guide.md#in¦)",
            "../guide.md#install",
            "[a](../guide.md#install)",
        ),
        (
            "## My part\n\n[a](#m¦)",
            "my-part",
            "## My part\n\n[a](#my-part)",
        ),
        ("[a](#in¦)", "install", "[a](#install)"),
        ("[a](my¦)", "my pic.png", "[a](my%20pic.png)"),
        ("[a](<my p¦>)", "my pic.png", "[a](<my pic.png>)"),
        ("![a](m¦)", "my pic.png", "![a](my%20pic.png)"),
        ("[a]: ../g¦", "../guide.md", "[a]: ../guide.md"),
        ("<pro¦", "project:", "<project:"),
        ("<project:#in¦>", "install", "<project:#install>"),
        ("<project:../g¦>", "../guide.md", "<project:../guide.md>"),
        ("<path:m¦>", "my pic.png", "<path:my%20pic.png>"),
        // The rest.
        ("{{¦", "product", "{{ product }}"),
        (
            "---\nmyst:\n  substitutions:\n    own: 1\n---\n\na {{ o¦ }}",
            "own",
            "---\nmyst:\n  substitutions:\n    own: 1\n---\n\na {{ own }}",
        ),
        ("---\nor¦\n---\n", "orphan", "---\norphan: \n---\n"),
        ("---\nor¦", "orphan", "---\norphan: "),
        ("```py¦\n```", "python", "```python\n```"),
        (
            "> ```{eval-rst}\n> :re¦\n> ```",
            "ref",
            "> ```{eval-rst}\n> :ref:`$1`$0\n> ```",
        ),
        (
            "```{eval-rst}\n:ref:`in¦\n```",
            "install",
            "```{eval-rst}\n:ref:`install\n```",
        ),
        (
            "```{eval-rst}\n.. image:: a\n   :al¦\n```",
            "align",
            "```{eval-rst}\n.. image:: a\n   :align: \n```",
        ),
    ];

    for (marked, label, expected) in cases {
        // When
        let completed = chosen(&mut server, "sub/a.md", marked, label);

        // Then
        assert_eq!(completed.as_deref(), Some(expected), "{marked:?}");
    }
}

#[test]
fn test_a_label_no_link_can_name_is_offered_where_a_role_names_it() {
    // Given
    let mut server = server("markdown_unlinkable");
    let label = "50% off";
    handle_notification(
        &mut server.1,
        server.0.open("guide.md", "(50% off)=\n# G\n"),
    );

    for (marked, offered) in [
        ("{ref}`5¦`", true),
        ("[a](#5¦)", false),
        ("[a](<#5¦>)", false),
        ("<project:#5¦>", false),
    ] {
        // When
        let items = items_in(&mut server, "sub/a.md", marked, None);

        // Then
        let found = items.iter().any(|item| item.label == label);
        assert_eq!(found, offered, "{marked}");
    }
}

#[test]
fn test_a_space_opens_no_list_in_a_role() {
    // Given
    let mut server = server("markdown_space");
    handle_notification(
        &mut server.1,
        server.0.open("guide.md", "(in stall)=\n# G\n"),
    );
    let asked = items_in(&mut server, "sub/a.md", "{ref}`in ¦`", None);
    assert!(asked.iter().any(|item| item.label == "in stall"));

    for marked in ["{ref}`in ¦`", "{ref}`T ¦<install>`", "{re ¦}", "{ref}`¦"] {
        // When
        let items = items_in(&mut server, "sub/a.md", marked, Some(" "));

        // Then
        assert_eq!(items, [], "{marked:?}");
    }
}

#[test]
fn test_nothing_pops_up_in_prose_or_where_markdown_reads_no_markup() {
    // Given
    let mut server = server("markdown_prose");
    let cases = [
        ("```¦", "`"),
        ("a `¦", "`"),
        ("a <¦", "<"),
        ("a < ¦", " "),
        ("Note:¦", ":"),
        (":¦", ":"),
        (":::¦", ":"),
        ("and/¦", "/"),
        ("end.¦", "."),
        ("(¦", "("),
        ("#¦", "#"),
        ("a word ¦", " "),
        ("```{note} ¦", " "),
        ("```python\n{¦", "{"),
        ("```{eval-rst}\n{¦\n```", "{"),
        ("$a_{¦$", "{"),
        ("% {¦", "{"),
        ("$$\n{¦\n$$", "{"),
        ("---\ntitle: ¦\n---", " "),
        // An attribute list.
        ("[x]{¦}", "{"),
        ("![x](a.png){¦}", "{"),
        ("`a`{¦", "{"),
    ];

    for (marked, trigger) in cases {
        // When
        let items = items_in(&mut server, "sub/a.md", marked, Some(trigger));

        // Then
        assert_eq!(items, [], "{marked:?}");
    }
}

#[test]
fn test_nothing_is_offered_in_a_code_span_wherever_it_starts_and_ends() {
    // Given
    let mut server = server("markdown_code_spans");
    let cases = [
        // It ends below, on the cursor's line, or both on this one.
        "`a\n{¦\nb` c",
        "`a {¦\nb` c",
        "`a\n{¦ b` c",
        "`a\n{re¦}`x`\nb` c",
        "``a\n{re¦}`x\nb`` c",
        "``a\n{re¦\n`b`\nc`` d",
        "``a {re¦}`x b`` c",
        "`\\`\\\n`a\n{¦\nb` c",
        "> `a\n> {¦\n> b` c",
        "- `a\n  {¦\n  b` c",
        "- `a\n{¦\nb` c",
        "`a\n{¦\nb` c\n===",
        // What else completes.
        "``a\n{ref}`in¦\nb`` c",
        "``a\n{ref}`in¦`\nb`` c",
        "``a {ref}`in¦b`` c`d",
        "`a\n{{ pr¦\nb` c",
        "`a {{ pr¦ | upper }}` c",
        "`a\n[b](¦\nc` d",
        "`a\n[b](#in¦)\nc` d",
        "`[a](b¦` c",
        "`<project:#in¦` c",
        "`a\n<project:#in¦\nb` c",
        "```{no¦te} text```",
        "```{no¦} `x` b```",
        "```{no¦} `x`",
        "> ```{no¦} title `x` b",
        "````{no¦te} a ``` b````",
        "```{image} im¦g.png```",
        "```py¦``` a",
        // Math that ends below is no text either.
        "$a\n{¦\nb$ c",
    ];

    for marked in cases {
        // When
        let items = items_in(&mut server, "sub/a.md", marked, None);

        // Then
        let labels: Vec<_> = items.iter().take(3).map(|item| &item.label).collect();
        assert!(labels.is_empty(), "{marked:?}: {labels:?}");
    }
}

#[test]
fn test_what_is_chosen_takes_the_place_of_what_an_editor_closed() {
    // Given
    let mut server = server("markdown_replaced_closers");
    let cases = [
        ("```{no¦}`", "note", "```{note}\n$0\n```"),
        ("```{no¦}```", "note", "```{note}\n$0\n```"),
        (":::{no¦}:::", "note", ":::{note}\n$0\n:::"),
        ("~~~{no¦}~~~", "note", "~~~{note}\n$0\n~~~"),
        // A block that has its end below gets no second one.
        ("```{no¦}`\na\n```", "note", "```{note}\na\n```"),
        ("```{no¦}```\na\n```", "note", "```{note}\na\n```"),
        ("```{no¦`\na\n```", "note", "```{note}\na\n```"),
        ("~~~{no¦}~~~\na\n~~~", "note", "~~~{note}\na\n~~~"),
        (":::{no¦}:::\na\n:::", "note", ":::{note}\na\n:::"),
        ("> ```{no¦}`\n> a\n> ```", "note", "> ```{note}\n> a\n> ```"),
        (
            "````{tip}\n```{no¦}`\na\n```\n````",
            "note",
            "````{tip}\n```{note}\na\n```\n````",
        ),
        (
            "::::{tip}\n:::{no¦}:::\na\n:::\n::::",
            "note",
            "::::{tip}\n:::{note}\na\n:::\n::::",
        ),
        // The end below is not its own.
        (
            "````{tip}\n```{no¦}`\n````",
            "note",
            "````{tip}\n```{note}\n$0\n```\n````",
        ),
        (
            "```{no¦}`\n\n```python\na\n```",
            "note",
            "```{note}\n$0\n```\n\n```python\na\n```",
        ),
        ("```{no¦}`\n\na", "note", "```{note}\n$0\n```\n\na"),
        ("~~~{no¦}~~~\n\na", "note", "~~~{note}\n$0\n~~~\n\na"),
        (":::{no¦}:::\n\na", "note", ":::{note}\n$0\n:::\n\na"),
        ("```py¦`", "python", "```python"),
        ("```{image} m¦`", "my pic.png", "```{image} my pic.png"),
    ];

    for (marked, label, expected) in cases {
        // When
        let completed = chosen(&mut server, "sub/a.md", marked, label);

        // Then
        assert_eq!(completed.as_deref(), Some(expected), "{marked:?}");
    }
}

#[test]
fn test_what_an_editor_closes_by_itself_leaves_the_list_of_a_fence() {
    // Given
    let mut server = server("markdown_paired_fences");
    // Helix and Emacs' markdown-ts-mode write one backtick behind three,
    // nvim-autopairs three, and Emacs' gfm-mode a blank and a block's end.
    let closers: fn(&str) -> &'static [&'static str] = |fence| match fence.chars().next() {
        Some('~') => &["", "~~~"],
        Some(':') => &["", ":::"],
        _ => &["", "`", "``", "```", "````", " `"],
    };

    for fence in [
        "```", "````", "~~~", "~~~~~", ":::", "::::", "``` ", "> ```", "- ```",
    ] {
        for closer in closers(fence.trim_start_matches(['>', '-', ' '])) {
            for (typed, behind, label, trigger) in [
                ("{", "}", "note", Some("{")),
                ("{", "", "note", Some("{")),
                ("{", "}", "note", None),
                ("{no", "}", "note", None),
                ("{no", "", "note", None),
                ("{image} ", "", "my pic.png", Some(" ")),
                ("{image} m", "", "my pic.png", None),
                ("py", "", "python", None),
            ] {
                // Colons fence no code, and a name goes on with a colon.
                if fence.starts_with(':') && (typed == "py" || behind.is_empty()) {
                    continue;
                }
                let marked = format!("{fence}{typed}¦{behind}{closer}");

                // When
                let items = items_in(&mut server, "sub/a.md", &marked, trigger);

                // Then
                assert!(items.iter().any(|it| it.label == label), "{marked:?}");
            }
        }
    }
}

#[test]
fn test_a_directive_is_offered_in_front_of_what_follows_its_name() {
    // Given
    let mut server = server("markdown_named_fences");
    let cases = [
        "```{no¦}Title",
        "```{¦}python",
        "```{ima¦ge}a.png",
        ":::{no¦}b",
        "~~~{no¦}b",
        // The backtick that the editor wrote is still there.
        "```{ima¦ge} a.png`",
        "``` {no¦}\n\n```",
        "```{no¦}`\n\n```{tip}\n```",
    ];

    for marked in cases {
        // When
        let items = items_in(&mut server, "sub/a.md", marked, None);

        // Then
        assert!(items.iter().any(|it| it.label == "note"), "{marked:?}");
    }
}

#[test]
fn test_backticks_that_make_no_code_leave_what_is_offered() {
    // Given
    let mut server = server("markdown_no_code_spans");
    let cases = [
        // Nothing closes them, or something of another length.
        ("a ` b {re¦", "ref"),
        ("a ` b\n{re¦\nc", "ref"),
        ("a `` b\n{re¦\nc ` d", "ref"),
        ("a `` b\n{re¦}`x\nc ` d", "ref"),
        ("a `` b\n{ref}`in¦\nc", "install"),
        // The block ends before they do.
        ("`a\n{re¦\n\nb`", "ref"),
        ("`a\n\n{re¦\nb`", "ref"),
        ("- `a\n- {re¦\n- b`", "ref"),
        ("- a ` {re¦\n- b`", "ref"),
        ("> a ` {re¦\n\nb`", "ref"),
        ("# a ` {re¦\nb`", "ref"),
        ("a `\n# {re¦\nb`", "ref"),
        ("a ` {re¦\n# b`", "ref"),
        // A backslash takes the first one away, but closes as any other does.
        ("\\`a\n{re¦\nb` c", "ref"),
        ("`a\\`\n{re¦\nb` c", "ref"),
        // The code ends before the cursor or starts behind it.
        ("`a\nb` {re¦", "ref"),
        ("`a\nb` {ref}`in¦", "install"),
        ("`a\nb` {ref}`in¦`\n`c`", "install"),
        ("`a\nb` [c](#in¦", "install"),
        ("`a\nb` {{ pr¦", "product"),
        ("{re¦ `a\nb`", "ref"),
        ("{re¦\n`a` b", "ref"),
        ("{re¦}`a\nb` c", "ref"),
        ("{ref}`in¦\n`a` b", "install"),
        ("{{ pr¦ | upper }} `a`", "product"),
    ];

    for (marked, label) in cases {
        // When
        let items = items_in(&mut server, "sub/a.md", marked, None);

        // Then
        assert!(items.iter().any(|it| it.label == label), "{marked:?}");
    }
}

#[test]
fn test_a_trigger_opens_the_list_where_something_may_follow() {
    // Given
    let mut server = server("markdown_triggers");
    let cases = [
        ("```{¦", "{"),
        ("a {¦", "{"),
        ("a {{¦", "{"),
        ("a {{ ¦", " "),
        ("{ref}`¦", "`"),
        ("{ref}`a <¦", "<"),
        ("[a](¦", "("),
        ("[a](<¦", "<"),
        ("[a](#¦", "#"),
        ("[a](/¦", "/"),
        ("[a]: ¦", " "),
        ("<project:¦", ":"),
        ("```{image} ¦", " "),
        ("```{image} a\n:¦", ":"),
        ("```{image} a\n:align: ¦", " "),
        ("% noqa: ¦", " "),
    ];

    for (marked, trigger) in cases {
        // When
        let items = items_in(&mut server, "sub/a.md", marked, Some(trigger));

        // Then
        assert!(!items.is_empty(), "{marked:?}");
    }
}

/// A page whose front matter says `settings` under `myst`, above `body`.
fn page_with(settings: &str, body: &str) -> String {
    format!("---\nmyst:\n  substitutions: {{own: 1}}\n  {settings}\n---\n\n{body}")
}

#[test]
fn test_the_delimiters_of_a_page_open_its_substitutions_and_no_others() {
    // Given
    let mut server = server("markdown_page_delimiters");
    let brackets = "sub_delimiters: ['[', ']']";
    let bars = "sub_delimiters: ['|', '|']";
    let cases = [
        (brackets, "a [[¦", Some("a [[ own ]]")),
        (brackets, "a [[ o¦ ]]", Some("a [[ own ]]")),
        (brackets, "a [[o¦]", Some("a [[own]]")),
        (brackets, "a {{ o¦ }}", None),
        (bars, "|| o¦", Some("|| own ||")),
        (bars, "|| o¦|", Some("|| own ||")),
        (bars, "|| o¦ |", Some("|| own ||")),
        (bars, "|| o¦|.", Some("|| own ||.")),
        (bars, "|| o¦||", Some("|| own||")),
        (bars, "|| o¦ || b", Some("|| own || b")),
        // A name behind a `|` is a filter, closed or not.
        (bars, "|| o¦ | upper ||", Some("|| own | upper ||")),
        (bars, "|| o¦ | upper", Some("|| own | upper")),
        (
            "title_to_header: true",
            "{{ o¦ | upper }}",
            Some("{{ own | upper }}"),
        ),
        (
            "title_to_header: true",
            "{{ o¦ | upper",
            Some("{{ own | upper"),
        ),
        // What the parser refuses leaves those of the library.
        ("sub_delimiters: ['[[', ']]']", "{{ o¦", Some("{{ own }}")),
        ("sub_delimiters: ['[[', ']]']", "[[ o¦", None),
        ("sub_delimiters: ['[',", "[[ pro¦", None),
    ];

    for (settings, marked, expected) in cases {
        // When
        let completed = chosen(&mut server, "sub/a.md", &page_with(settings, marked), "own");

        // Then
        let expected = expected.map(|text| page_with(settings, text));
        assert_eq!(completed, expected, "{settings}: {marked}");
    }
}

#[test]
fn test_front_matter_that_cannot_be_read_leaves_the_delimiters_of_the_library() {
    // Given
    let mut server = server("markdown_broken_front_matter");
    let broken = [
        "---\nmyst:\n  sub_delimiters: ['[',\n---\n\n",
        "---\nmyst:\n  sub_delimiters: ['[', ']']\n\n",
    ];

    for head in broken {
        // When
        let completed = chosen(
            &mut server,
            "sub/a.md",
            &format!("{head}{{{{ pro¦"),
            "product",
        );

        // Then
        assert_eq!(completed, Some(format!("{head}{{{{ product }}}}")));
    }
}

#[test]
fn test_a_space_behind_the_delimiters_of_a_page_opens_the_list() {
    // Given
    let mut server = server("markdown_delimiter_trigger");
    let marked = page_with("sub_delimiters: ['[', ']']", "a [[ ¦");
    let setting = "---\nmyst:\n  title_to_header: ¦\n---\n";

    // When
    let names = labels(items_in(&mut server, "sub/a.md", &marked, Some(" ")));
    let values = labels(items_in(&mut server, "sub/a.md", setting, Some(" ")));

    // Then
    assert_eq!(names, ["own", "product"]);
    assert_eq!(values, ["false", "true"]);
}

/// The labels of `items`, sorted.
pub(super) fn labels(items: Vec<CompletionItem>) -> Vec<String> {
    let mut labels: Vec<String> = items.into_iter().map(|item| item.label).collect();
    labels.sort();
    labels
}

/// Whatever a table of the parser gains completes in both formats, or this fails.
#[test]
fn test_every_name_option_and_value_completes_in_both_formats() {
    // Given
    let mut server = server("markdown_generated_twins");
    let mut both = |rst: &str, markdown: &str| {
        let rst = labels(items_in(&mut server, "sub/b.rst", rst, None));
        (
            rst,
            labels(items_in(&mut server, "sub/a.md", markdown, None)),
        )
    };

    // When / Then
    let (rst, mut markdown) = both(".. ¦", "```{¦");
    markdown.retain(|name| name != "eval-rst");
    assert_eq!(rst, markdown);
    let (rst, markdown) = both(":¦", "{¦");
    assert!(rst.len() > 20);
    assert_eq!(rst, markdown);
    for role in [
        "ref", "doc", "term", "any", "numref", "eq", "py:class", "option",
    ] {
        let (rst, markdown) = both(&format!(":{role}:`¦`"), &format!("{{{role}}}`¦`"));
        assert_eq!(rst, markdown, "{role}");
    }
    for spec in rinx_parser::directive_specs() {
        let name = spec.names[0];
        let (rst, markdown) = both(
            &format!(".. {name}:: a\n   :¦"),
            &format!("```{{{name}}} a\n:¦\n```"),
        );
        let in_both = |option: &&rinx_parser::OptionSpec<'_>| {
            option.is_taken_in(rinx_ast::SourceFormat::Rst)
                && option.is_taken_in(rinx_ast::SourceFormat::Markdown)
        };
        for option in spec.option_specs().filter(in_both) {
            let named = option.name.to_string();
            assert!(
                rst.contains(&named) && markdown.contains(&named),
                "{name}: {named}"
            );
            let (rst, markdown) = both(
                &format!(".. {name}:: a\n   :{named}: ¦"),
                &format!("```{{{name}}} a\n---\n{named}: ¦\n---\n```"),
            );
            assert_eq!(rst, markdown, "{name}: {named}");
        }
    }
}

#[test]
fn test_no_cursor_in_the_repositorys_markdown_asks_for_many_parses() {
    // Given
    let files = repository_files("md");
    assert!(files.len() > 20);

    for file in files {
        let text = std::fs::read_to_string(&file).expect("a text");
        for line in text.lines() {
            for cursor in 0..=line.chars().count() {
                // When — each opening costs a parse
                let found = crate::completion::openings(line, cursor, ('{', '}'), false, 3);

                // Then
                assert!(found.len() <= 4, "{}: {line}", file.display());
            }
        }
    }
}

#[test]
fn test_completion_answers_all_over_the_repositorys_markdown() {
    // Given
    let (workspace, mut state) = server("markdown_repository");

    for (seed, file) in repository_files("md").into_iter().enumerate() {
        let text = std::fs::read_to_string(&file).expect("a text");
        // What costs no parse is asked above; a long page would take minutes.
        let places: Vec<lsp_types::Position> = text
            .lines()
            .zip(0..)
            .flat_map(|(line, number)| {
                let opens = |&(_, c): &(u32, char)| "{`(<[:%#".contains(c);
                let units = line.chars().scan(0, |at, c| {
                    *at += u32::try_from(c.len_utf16()).unwrap_or(1);
                    Some((*at, c))
                });
                units
                    .filter(opens)
                    .map(move |(at, _)| lsp_types::Position::new(number, at))
            })
            .collect();
        handle_notification(&mut state, workspace.open("sub/a.md", &text));
        let step = (places.len() / 20).max(1);
        for at in places.into_iter().skip(seed % step).step_by(step) {
            // When — the test is that this neither panics nor hangs
            let _ = state.complete(&workspace.uri("sub/a.md"), at, None);
        }
    }
}
