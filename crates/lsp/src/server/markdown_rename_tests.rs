//! Renaming what Markdown names: labels, equations and entities, in documents
//! of both formats at once. Each edit is applied and the project read again.

use std::collections::BTreeMap;

use super::test_support::*;
use lsp_types::{PrepareRenameResponse, TextEdit};

/// A document in reStructuredText that uses `install`.
const RST: &str = "See :ref:`install` or :ref:`it <install>`.\n";

/// A server over `files`, a `conf.py` project, all of them open.
fn server(name: &str, files: &[(&str, &str)]) -> (Workspace, ServerState) {
    let conf = "extensions = ['myst_parser']\nmyst_enable_extensions = ['dollarmath', \
                'attrs_inline', 'attrs_block', 'colon_fence']\n";
    let mut all = vec![("conf.py", conf)];
    all.extend(files);
    let (workspace, mut state) = scanned(name, &all);
    for (file, text) in files {
        handle_notification(&mut state, workspace.open(file, text));
    }
    (workspace, state)
}

/// The texts of `files` after renaming what stands at `at`, a text of the first
/// one, to `new`.
pub(super) fn renamed(
    name: &str,
    files: &[(&str, &str)],
    at: &str,
    new: &str,
) -> Result<Vec<String>, String> {
    let (workspace, mut state) = server(name, files);
    let (file, text) = files[0];
    let (line, column) = place(text, at);
    let edit = rename_at(&mut state, workspace.uri(file), line, column, new)?;
    let changes = edit.expect("an edit").changes.expect("changes");
    let mut by_uri: BTreeMap<String, Vec<TextEdit>> = changes
        .into_iter()
        .map(|(uri, edits)| (uri.as_str().to_string(), edits))
        .collect();
    let mut texts = Vec::new();
    for (file, text) in files {
        let edits = by_uri.remove(workspace.uri(file).as_str());
        texts.push(edited(text, edits.unwrap_or_default()));
    }
    assert!(by_uri.is_empty(), "{by_uri:?}");
    Ok(texts)
}

/// The line and the UTF-16 column of the first `at` in `text`.
pub(super) fn place(text: &str, at: &str) -> (u32, u32) {
    let offset = text.find(at).expect("the place");
    let line = text[..offset].matches('\n').count();
    let start = text[..offset].rfind('\n').map_or(0, |found| found + 1);
    let column = text[start..offset].encode_utf16().count();
    (
        u32::try_from(line).expect("a line"),
        u32::try_from(column).expect("a column"),
    )
}

/// The uses of what stands at `at` in the first of `files`, and the diagnostics
/// of all of them.
fn uses_and_problems(name: &str, files: &[(&str, &str)], at: &str) -> (usize, Vec<String>) {
    let (workspace, mut state) = server(name, files);
    let (line, column) = place(files[0].1, at);
    let uses = references_at(&mut state, workspace.uri(files[0].0), line, column, true);
    let published = render_all(&mut state);
    let codes = files
        .iter()
        .flat_map(|(file, _)| workspace.codes_for(&published, file).unwrap_or_default());
    (uses.map_or(0, |uses| uses.len()), codes.collect())
}

/// Every way to use a label, `install`, after text that is not ASCII.
const USES: &str = "# Uses\n\n\u{1f600}\u{e9} [](#install) [a](#install) [b](<#install>) \
    <project:#install> {ref}`install` {ref}`c <install>` [d](guide.md#install) \
    [e](project:guide.md#install) [f][r] [r] [g](install)\n\n\
    > ```{note} [](#install)\n> - [](#install)\n> ```\n\n| a |\n|---|\n| {ref}`install` |\n\n\
    [r]: #install \"title\"\n";

/// Each way to define `install`, above the uses in the other files.
const DEFINITIONS: [(&str, &str); 6] = [
    ("label", "(install)=\n# Guide\n"),
    ("quote", "# G\n\n> (install)=\n>\n> a\n"),
    ("inline", "# G\n\nThe [\u{1f600}]{#install} end.\n"),
    ("block", "# G\n\n{#install}\na\n"),
    (
        "option",
        "# G\n\n```{figure} a.png\n:name: install\n\nA caption\n```\n",
    ),
    (
        "yaml",
        "# G\n\n```{figure} a.png\n---\nname: install\n---\nA caption\n```\n",
    ),
];

#[test]
fn test_rename_rewrites_a_label_and_its_uses_in_both_formats() {
    for (name, guide) in DEFINITIONS {
        for new in ["set-up", "Set up", "set (up)", "a:b", "a&b"] {
            // Given
            let files = [("guide.md", guide), ("uses.md", USES), ("index.rst", RST)];
            let case = format!("md_rename_{name}");
            let (uses, problems) = uses_and_problems(&case, &files, "install");
            assert_eq!(uses, 17, "{name}: {problems:?}");

            // When
            let texts = match renamed(&case, &files, "install", new) {
                Ok(texts) => texts,
                Err(refusal) => {
                    // Then — an id in braces has no spaces
                    assert!(
                        matches!(name, "inline" | "block"),
                        "{name} {new}: {refusal}"
                    );
                    assert!(refusal.contains("would not be read"), "{refusal}");
                    continue;
                }
            };

            // Then
            let after: Vec<(&str, &str)> = files
                .iter()
                .zip(&texts)
                .map(|((file, _), text)| (*file, text.as_str()))
                .collect();
            assert!(!texts.concat().contains("install"), "{texts:?}");
            let found = uses_and_problems(&case, &after, new);
            assert_eq!(found, (uses, problems), "{name} {new}: {texts:?}");
        }
    }
}

#[test]
fn test_a_role_with_a_bang_is_no_use_and_keeps_its_text() {
    // Given — one use in each format, beside texts that look like one
    let files = [
        (
            "guide.md",
            "(install)=\n# Guide\n\n{ref}`install` {ref}`!install` {ref}`!a <install>`\n",
        ),
        (
            "index.rst",
            "Home\n====\n\n.. toctree::\n\n   guide\n\n:ref:`install` :ref:`!install` :any:`!install`\n",
        ),
    ];

    // When
    let (uses, _) = uses_and_problems("bang_uses", &files, "install");
    let texts = renamed("bang_rename", &files, "install", "set-up").expect("a rename");

    // Then — the definition counts as well
    assert_eq!(uses, 3);
    assert!(
        texts[0].ends_with("{ref}`set-up` {ref}`!install` {ref}`!a <install>`\n"),
        "{texts:?}"
    );
    assert!(
        texts[1].ends_with(":ref:`set-up` :ref:`!install` :any:`!install`\n"),
        "{texts:?}"
    );
}

#[test]
fn test_rename_writes_a_name_as_each_link_needs_it() {
    // Given
    let guide = "(install)=\n# Guide\n";
    let uses =
        "[a](#install) [b](<#install>) <project:#install> [r] [c](install)\n\n[r]: #install\n";
    let files = [("guide.md", guide), ("uses.md", uses)];

    // When
    let texts = renamed("md_rename_written", &files, "install", "a (b)");

    // Then
    assert_eq!(
        texts.map(|texts| texts[1].clone()),
        Ok(
            "[a](#a%20%28b%29) [b](<#a (b)>) <project:#a%20%28b%29> [r] [c](#a%20%28b%29)\n\n\
             [r]: #a%20%28b%29\n"
                .to_string()
        )
    );
}

#[test]
fn test_rename_rewrites_a_link_that_has_the_id_of_the_label() {
    // Given
    let uses = "[](guide.md#in-stall) [](guide.md#in%20stall)\n";
    let files = [("guide.md", "# G\n\n(in stall)=\na\n"), ("uses.md", uses)];

    // When
    let texts = renamed("md_rename_id", &files, "in stall", "set up").expect("a rename");

    // Then
    assert_eq!(texts[1], "[](guide.md#set%20up) [](guide.md#set%20up)\n");
}

#[test]
fn test_rename_of_an_equation_writes_only_what_its_label_can_be() {
    // Given
    let math = "# M\n\n$$\na\n$$ (euler)\n\n```{math}\n:label: gauss\n\nb\n```\n\n{eq}`euler` {eq}`gauss`\n";
    let rst = ":eq:`euler` :eq:`gauss`\n";
    let files = [("math.md", math), ("index.rst", rst)];

    for old in ["euler", "gauss"] {
        // When
        let texts = renamed("md_rename_equation", &files, old, "new-one").expect("a rename");

        // Then
        assert_eq!(texts[0], math.replace(old, "new-one"));
        assert_eq!(texts[1], rst.replace(old, "new-one"));
    }
    for unwritable in ["a)b", "two words"] {
        let refused = renamed("md_rename_equation", &files, "euler", unwritable);
        let refusal = refused.expect_err("a refusal");
        assert!(refusal.contains("would not be read as a name"), "{refusal}");
    }
}

#[test]
fn test_rename_refuses_a_name_that_changes_the_markup_around_it() {
    // Given — a `|` ends a cell of a table
    let uses = "| a | b |\n|---|---|\n| {ref}`install` | c |\n";
    let files = [("guide.md", "(install)=\n# Guide\n"), ("uses.md", uses)];

    // When
    let refusal = renamed("md_rename_markup", &files, "install", "a|b").expect_err("a refusal");

    // Then
    assert!(
        refusal.contains("would not be read as a name in"),
        "{refusal}"
    );
    assert!(refusal.contains("uses.md"), "{refusal}");
}

#[test]
fn test_rename_refuses_a_name_no_link_can_write() {
    // Given
    let guide = ("guide.md", "(install)=\n# Guide\n");
    let linked = [guide, ("uses.md", "[a](#install) {ref}`install`\n")];
    let named = [guide, ("uses.md", "{ref}`install`\n")];

    for new in ["50%", "a&amp;b", "%41", "&copy;"] {
        // When
        let refused = renamed("md_rename_unlinkable", &linked, "install", new);
        let written = renamed("md_rename_unlinkable", &named, "install", new);

        // Then
        let refusal = refused.expect_err("a refusal");
        assert!(refusal.contains("a link of Markdown"), "{refusal}");
        let expected = format!("{{ref}}`{new}`\n");
        assert_eq!(written.map(|texts| texts[1].clone()), Ok(expected));
    }
}

#[test]
fn test_rename_refuses_the_slug_of_a_heading_and_a_name_that_is_one() {
    // Given
    let guide = "# Guide\n\n(install)=\n## Installing\n\n## Other\n";
    let uses = "[](#install) [](guide.md#installing) [](#other)\n\n## Other\n";
    let files = [("uses.md", uses), ("guide.md", guide)];

    // When / Then — a slug is made of the title
    let slug = renamed("md_rename_slug", &files, "installing", "setup");
    let refusal = slug.expect_err("a refusal");
    assert!(refusal.contains("give it a label"), "{refusal}");
    // `#other` leads to a heading of the page that has the link
    let taken = renamed("md_rename_slug", &files, "install", "other");
    let refusal = taken.expect_err("a refusal");
    assert!(
        refusal.contains("the heading 'Other' on line 1 of"),
        "{refusal}"
    );
    // but the label's own heading may have its name.
    let own = renamed("md_rename_slug", &files, "install", "installing");
    assert!(own.is_ok(), "{own:?}");
}

#[test]
fn test_prepare_rename_shows_the_name_of_a_link_through_a_definition() {
    // Given
    let uses = "[t][r] [](#in%20stall)\n\n[r]: #in%20stall\n";
    let files = [("uses.md", uses), ("guide.md", "(in stall)=\n# Guide\n")];
    let (workspace, mut state) = server("md_rename_prepare", &files);

    for (column, start, end) in [(1, 0, 6), (13, 11, 21)] {
        // When
        let prepared = prepare_rename_at(&mut state, workspace.uri("uses.md"), 0, column);

        // Then
        let Ok(Some(PrepareRenameResponse::RangeWithPlaceholder { range, placeholder })) = prepared
        else {
            panic!("a name: {prepared:?}");
        };
        assert_eq!(placeholder, "in stall");
        assert_eq!((range.start.character, range.end.character), (start, end));
    }
}

/// Entities in both ways to write options, in an `{eval-rst}`, and their uses.
const ENTITIES: &str = "# Needs\n\n```{req} Brakes\n:id: R_1\n:priority: high\n```\n\n\
    > ```{spec} Pads\n> ---\n> id: S_1\n> implements: R_1\n> ---\n> a\n> ```\n\n\
    ```{spec} Discs\n:id: S_2\n:implements: S_1, R_1\n```\n\n\
    ```{eval-rst}\n.. spec:: Oil\n   :id: S_3\n   :implements: R_1\n```\n\n\
    {need}`R_1` [](#R_1) [](needs.md#R_1)\n";

/// A server over [`ENTITIES`] and a document in the other format.
fn entity_files() -> [(&'static str, &'static str); 2] {
    [("needs.md", ENTITIES), ("index.rst", "See :need:`R_1`.\n")]
}

/// `files` below the configuration of a sphinx-needs project, all open.
fn needs_server(name: &str, files: &[(&str, &str)]) -> (Workspace, ServerState) {
    let conf = CONF.replace("extensions = [", "extensions = ['myst_parser', ");
    let mut all = vec![("conf.py", conf.as_str()), ("ubproject.toml", UBPROJECT)];
    all.extend(files);
    let (workspace, mut state) = scanned(name, &all);
    for (file, text) in files {
        handle_notification(&mut state, workspace.open(file, text));
    }
    (workspace, state)
}

#[test]
fn test_an_entity_is_hovered_and_renamed_at_every_place_it_is_written() {
    // Given
    let files = entity_files();
    let (workspace, mut state) = needs_server("md_rename_entity", &files);
    let uri = workspace.uri("needs.md");
    let places: Vec<(u32, u32)> = ENTITIES
        .match_indices("R_1")
        .map(|(at, _)| {
            let line = ENTITIES[..at].matches('\n').count();
            let start = ENTITIES[..at].rfind('\n').map_or(0, |found| found + 1);
            let number = |it: usize| u32::try_from(it).expect("few");
            (number(line), number(at - start))
        })
        .collect();
    assert_eq!(places.len(), 7);

    for (line, column) in places {
        // When
        let shown = hover_markdown(&mut state, uri.clone(), line, column + 1);
        let edit = rename_at(&mut state, uri.clone(), line, column + 1, "REQ_9");

        // Then
        let shown = shown.expect("a hover");
        assert!(
            shown.starts_with("**Requirement** R\\_1"),
            "{line}: {shown}"
        );
        let changes = edit.expect("a rename").expect("an edit").changes;
        let mut changes = changes.expect("changes");
        for (file, text) in files {
            let edits = changes.remove(&workspace.uri(file)).expect("edits");
            assert_eq!(edited(text, edits), text.replace("R_1", "REQ_9"), "{line}");
        }
    }
}

#[test]
fn test_rename_of_an_equation_s_name_rewrites_a_link_by_its_id() {
    // Given
    let text = "```{math}\n:name: The One\n\nx\n```\n\n[t](#the-one) {eq}`The One`\n";

    // When
    let after = renamed("math_name_id", &[("a.md", text)], "The One", "New");

    // Then
    let expected = "```{math}\n:name: New\n\nx\n```\n\n[t](#New) {eq}`New`\n";
    assert_eq!(after, Ok(vec![expected.to_string()]));
}

#[test]
fn test_rename_from_a_label_or_a_name_that_are_alike_changes_that_one() {
    // Given
    let text = |label: &str, name: &str| {
        format!(
            "```{{math}}\n:label: {label}\n:name: {name}\n\nx\n```\n\n\
             {{eq}}`{label}` {{any}}`{label}` {{ref}}`t <{name}>`\n"
        )
    };
    let before = text("same", "same");
    let files = [("a.md", before.as_str())];

    // When
    let label = renamed("math_alike_label", &files, "same\n:name", "new");
    let name = renamed("math_alike_name", &files, "same\n\nx", "new");

    // Then — `any` shows the equation, which its label names
    assert_eq!(label, Ok(vec![text("new", "same")]));
    assert_eq!(name, Ok(vec![text("same", "new")]));
}

/// Each way to write a list of ids in YAML that ends in `R_1`.
const LISTS: [&str; 14] = [
    ">\n  S_1,\n  R_1",
    ">-\n  S_1, R_1",
    ">+\n  S_1,\n\n  R_1\n",
    ">2-\n  S_1,\n    R_1",
    "|\n  S_1,\n  R_1",
    "|-\n    S_1,\n    R_1",
    "|+\n  S_1, R_1\n",
    "|2\n    S_1,\n  R_1",
    "| # a comment\n  R_1",
    "\"S_1,\n  R_1\"",
    "\"S_1,\\\n  R_1\"",
    "'S_1,\n  R_1'",
    "S_1,\n  R_1",
    "\n  R_1",
];

#[test]
fn test_rename_rewrites_an_id_in_a_value_over_several_lines() {
    let block = LISTS.map(|list| {
        format!(
            "# A\n\n> ```{{spec}} Pads\n> ---\n> id: S_2\n> implements: {}\n> ---\n> a\n> ```\n",
            list.replace('\n', "\n> ")
        )
    });
    let update = "# A\n\n```{entity-update} S_1\n---\n+implements: >\n  R_1\n---\n```\n";
    let embedded =
        "# A\n\n```{eval-rst}\n.. spec:: A\n   :id: S_2\n   :implements: S_1,\n      R_1\n```\n";
    let pages = block.iter().map(String::as_str).chain([update, embedded]);
    for page in pages {
        // Given
        let needs = "# Needs\n\n```{req} Brakes\n---\nid: >\n  R_1\n---\n```\n\n```{spec} Pads\n:id: S_1\n```\n";
        let files = [("a.md", page), ("needs.md", needs)];
        let (workspace, mut state) = needs_server("md_rename_folded", &files);

        for (file, text) in files {
            let (line, column) = place(text, "R_1");
            let uri = workspace.uri(file);
            for column in [column, column + 3] {
                // When
                let shown = hover_markdown(&mut state, uri.clone(), line, column);
                let edit = rename_at(&mut state, uri.clone(), line, column, "REQ_9");

                // Then
                assert!(file == "needs.md" || shown.is_some(), "{page}");
                let edit = edit.unwrap_or_else(|refusal| panic!("{page}: {refusal}"));
                let mut changes = edit.expect(page).changes.expect("changes");
                for (file, text) in files {
                    let edits = changes.remove(&workspace.uri(file)).expect("edits");
                    assert_eq!(edited(text, edits), text.replace("R_1", "REQ_9"), "{page}");
                }
            }
            let uses = references_at(&mut state, uri, line, column, true).expect("uses");
            assert_eq!(uses.len(), 2, "{page}");
        }
    }
}

#[test]
fn test_rename_says_when_an_escape_writes_the_id() {
    for list in ["\"S_1, \\x52_1\"", "\"R_\\x31\"", "\"S_1, R\\\n  _1\""] {
        // Given
        let page = format!("# A\n\n```{{spec}} Pads\n---\nid: S_2\nimplements: {list}\n---\n```\n");
        let needs = "```{req} Brakes\n:id: R_1\n```\n";
        let files = [("needs.md", needs), ("a.md", page.as_str())];
        let (workspace, mut state) = needs_server("md_rename_escaped", &files);

        // When
        let refusal = rename_at(&mut state, workspace.uri("needs.md"), 1, 6, "R_9");

        // Then
        let refusal = refusal.expect_err("a refusal");
        assert!(
            refusal.starts_with("'R_1' is written with an escape in what starts on line 6 of "),
            "{list}: {refusal}"
        );
    }
}

#[test]
fn test_rename_says_when_an_escape_writes_an_entity_s_own_id() {
    for id in ["\"R\\x5f1\"", "\"R_\\x31\"", "\"R_\\\n  1\""] {
        // Given
        let needs = format!("```{{req}} Brakes\n---\nid: {id}\n---\n```\n");
        let page = "```{spec} Pads\n:id: S_2\n:implements: R_1\n```\n";
        let files = [("needs.md", needs.as_str()), ("a.md", page)];
        let (workspace, mut state) = needs_server("md_rename_escaped_id", &files);

        for (file, line, column) in [("a.md", 2, 14), ("needs.md", 2, 5)] {
            // When
            let refusal = rename_at(&mut state, workspace.uri(file), line, column, "R_9");

            // Then
            let refusal = refusal.expect_err("a refusal");
            assert!(
                refusal.starts_with("'R_1' is written with an escape in what starts on line 3 of "),
                "{id} from {file}: {refusal}"
            );
        }
    }
}

/// A page with a label `my label`, before a heading it does not share its id
/// with, followed by `body`.
fn labelled(body: &str) -> String {
    format!("(my label)=\n# Setup\n\n{body}\n")
}

/// What renaming `name` in `guide.md` to `new` says, over `files`.
fn renaming(case: &str, files: &[(&str, &str)], name: &str, new: &str) -> Result<(), String> {
    renamed(case, files, name, new).map(|_| ())
}

#[test]
fn test_rename_is_refused_where_html_links_the_name() {
    // Given — the raw HTML of the page, each with the line of its tag
    let cases = [
        ("<a href=\"#my-label\">b</a>", 4),
        ("Text <a href=\"#my-label\">b</a> on.", 4),
        ("<a href='#my-label'>b</a>", 4),
        ("<a href=#my-label>b</a>", 4),
        ("<A HREF=\"#my-label\">b</A>", 4),
        ("<a class=\"x\" title=\"t\" href=\"#my-label\">b</a>", 4),
        (
            "<div>\n<p>\n<a\n  href=\"#my-label\"\n>b</a>\n</p>\n</div>",
            6,
        ),
        ("Text <a\nhref=\"#my-label\">b</a> on.", 4),
        ("<map><area href=\"#my-label\"></map>", 4),
        ("<a href=\"#my%2Dlabel\">b</a>", 4),
        ("<a href=\"&#35;my&#x2d;label\">b</a>", 4),
        ("<a href=\" guide.html?x#my-label \">b</a>", 4),
        ("<a href=\"./guide.html#my-label\">b</a>", 4),
        ("<a href=\"/guide.html#my-label\">b</a>", 4),
        // HTML that ends within a piece still has the links before it.
        (
            "<div>\n<a href=\"#my-label\">b</a>\n<script>\nfoo();\n\nbar();\n</script>\n</div>",
            5,
        ),
        ("<a href=\"#my-label\">b</a>\n<!-- x\n\ny -->", 4),
        ("<a href=\"#my-label\">b</a>\n<img alt=\"a\n\nb\">", 4),
    ];
    for (index, (body, line)) in cases.iter().enumerate() {
        let guide = labelled(body);
        let case = format!("md_rename_html_{index}");

        // When
        let refused = renaming(&case, &[("guide.md", &guide)], "my label", "other");

        // Then
        let refusal = refused.expect_err(body);
        let expected = format!("'my label' is in what line {line} of ");
        assert!(refusal.starts_with(&expected), "{body}: {refusal}");
        assert!(refusal.contains("writes in HTML"), "{body}: {refusal}");
    }
}

#[test]
fn test_rename_is_refused_where_html_of_another_file_links_the_name() {
    // Given — another page, a page in a folder, and a fragment a page includes
    let guide = labelled("Text.");
    let cases: [&[(&str, &str)]; 3] = [
        &[("page.md", "# P\n\n<a href=\"guide.html#my-label\">b</a>\n")],
        &[(
            "sub/page.md",
            "# P\n\n<a href=\"../guide.html#my-label\">b</a>\n",
        )],
        &[
            ("page.md", "# P\n\n```{include} part.txt\n```\n"),
            ("part.txt", "\n\n<a href=\"guide.html#my-label\">b</a>\n"),
        ],
    ];
    for (index, others) in cases.iter().enumerate() {
        let mut files = vec![("guide.md", guide.as_str())];
        files.extend_from_slice(others);
        let case = format!("md_rename_html_other_{index}");

        // When
        let refused = renaming(&case, &files, "my label", "other");

        // Then
        let refusal = refused.expect_err("a refusal");
        let holder = others[others.len() - 1].0;
        assert!(refusal.contains("line 3 of "), "{refusal}");
        assert!(refusal.contains(holder), "{refusal}");
    }
}

#[test]
fn test_rename_is_refused_where_html_links_an_equation_or_a_substitution_does() {
    // Given — and a substitution that inserts such a link
    let equation = "# G\n\n$$\nx\n$$ (euler)\n\n<a href=\"#equation-euler\">b</a>\n";
    let substituted = "---\nmyst:\n  enable_extensions: [substitution]\n  substitutions:\n    \
                       s: '<a href=\"#my-label\">b</a>'\n---\n\n(my label)=\n# Setup\n\n{{ s }}\n";
    for (case, guide, name) in [
        ("equation", equation, "euler"),
        ("substitution", substituted, "my label"),
    ] {
        // When
        let case = format!("md_rename_html_{case}");
        let refused = renaming(&case, &[("guide.md", guide)], name, "other");

        // Then
        let refusal = refused.expect_err("a refusal");
        assert!(refusal.contains("writes in HTML"), "{refusal}");
    }
}

#[test]
fn test_rename_keeps_going_past_html_that_no_rename_breaks() {
    // Given — text that is no link, links to other places, and ids that HTML
    // writes, which name nothing
    let bodies = [
        "`<a href=\"#my-label\">`",
        "```html\n<a href=\"#my-label\">b</a>\n```",
        "<!-- <a href=\"#my-label\">b</a> -->",
        "Text <!-- <a href=\"#my-label\">b</a> --> on.",
        "<script>\n'<a href=\"#my-label\">'\n</script>",
        "<a href=\"#my-label-two\">b</a>",
        "<a href=\"#My-Label\">b</a>",
        "<a href=\"#my label\">b</a>",
        "<a href=\"page.html#my-label\">b</a>",
        "<a href=\"/page.html#my-label\">b</a>",
        "<a href=\"//example.org/guide.html#my-label\">b</a>",
        "![x <a href=\"#my-label\">b</a>](a.png)",
        "<a href=\"https://example.org/guide.html#my-label\">b</a>",
        "<a data-href=\"#my-label\">b</a>",
        "<link href=\"#my-label\">",
        "<a id=\"my-label\" name=\"my-label\">b</a>",
    ];
    let page = "# P\n\n<a href=\"#my-label\">b</a>\n";
    for (index, body) in bodies.iter().enumerate() {
        let guide = labelled(body);
        let files = [("guide.md", guide.as_str()), ("page.md", page)];
        let case = format!("md_rename_html_kept_{index}");

        // When
        let refused = renaming(&case, &files, "my label", "other");

        // Then
        assert_eq!(refused, Ok(()), "{body}");
    }
}

#[test]
fn test_rename_keeps_going_where_a_heading_keeps_the_id_html_links() {
    // Given — a label whose id is its heading's too
    let guide = "(setup)=\n# Setup\n\n<a href=\"#setup\">b</a>\n";

    // When
    let refused = renaming(
        "md_rename_html_heading",
        &[("guide.md", guide)],
        "setup",
        "other",
    );

    // Then
    assert_eq!(refused, Ok(()));
}

#[test]
fn test_rename_is_refused_where_html_links_a_page_by_its_folder() {
    // Given — links a server answers with a folder's `index.html`
    let guide = labelled("Text.");
    for (index, href) in ["./#my-label", "/#my-label"].iter().enumerate() {
        let page = format!("# P\n\n<a href=\"{href}\">b</a>\n");
        let files = [("index.md", guide.as_str()), ("page.md", page.as_str())];
        let case = format!("md_rename_html_folder_{index}");

        // When
        let refused = renaming(&case, &files, "my label", "other");

        // Then
        let refusal = refused.expect_err(href);
        assert!(refusal.contains("page.md"), "{refusal}");
    }
}

#[test]
fn test_rename_is_refused_where_html_links_an_entity() {
    // Given
    let guide = format!("{ENTITIES}\n<a href=\"#entity-R_1\">b</a>\n");
    let files = [("needs.md", guide.as_str())];
    let (workspace, mut state) = needs_server("md_rename_html_entity", &files);
    let (line, column) = place(&guide, "R_1");

    // When
    let refused = rename_at(&mut state, workspace.uri("needs.md"), line, column, "R_2");

    // Then
    let refusal = refused.map(|_| ()).expect_err("a refusal");
    let line = guide.lines().count();
    let expected = format!("'R_1' is in what line {line} of ");
    assert!(refusal.starts_with(&expected), "{refusal}");
}

#[test]
fn test_rename_keeps_going_where_the_id_html_links_stays() {
    // Given — a new spelling that the page gives the same id
    let label = labelled("<a href=\"#my-label\">b</a>");
    let equation = "# G\n\n$$\nx\n$$ (euler)\n\n<a href=\"#equation-euler\">b</a>\n";
    for (case, guide, old, new) in [
        ("case", label.as_str(), "my label", "My Label"),
        ("slug", label.as_str(), "my label", "my-label"),
        ("equation", equation, "euler", "Euler"),
    ] {
        // When
        let case = format!("md_rename_html_same_{case}");
        let refused = renaming(&case, &[("guide.md", guide)], old, new);

        // Then
        assert_eq!(refused, Ok(()), "{new}");
    }
}

#[test]
fn test_prepare_rename_offers_a_name_that_html_links() {
    // Given — whether the link breaks depends on the new name
    let guide = labelled("<a href=\"#my-label\">b</a>");
    let (workspace, mut state) = server("md_rename_html_prepare", &[("guide.md", &guide)]);

    // When
    let prepared = prepare_rename_at(&mut state, workspace.uri("guide.md"), 0, 1);

    // Then
    assert!(
        matches!(
            prepared,
            Ok(Some(PrepareRenameResponse::RangeWithPlaceholder { .. }))
        ),
        "{prepared:?}"
    );
}
