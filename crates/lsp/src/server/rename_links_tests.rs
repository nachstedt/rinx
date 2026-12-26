//! What a rename must leave as it is: where every link of the project leads. Each
//! edit is applied, the project read again and every link followed.

use std::collections::BTreeMap;

use super::test_support::*;
use lsp_types::{GotoDefinitionResponse, TextEdit};

/// A page with something of each kind that can have a name, and with two labels
/// and an equation to rename: `titled`, `plain` and `gauss`.
const THINGS: &str = "# Things\n\n(titled)=\n## Setup\n\n(plain)=\nText\n\n## Other\n\n\
    ```{glossary}\nmyterm\n  A term.\n```\n\n```{py:function} myfunc()\n```\n\n\
    $$\na\n$$ (euler)\n\n$$\nb\n$$ (gauss)\n\n{#block}\nText\n";

/// What the things of the project are called, what none is, and what some links
/// cannot write.
const NAMES: [&str; 10] = [
    "setup",
    "Other",
    "MyTerm",
    "myfunc",
    "euler",
    "block",
    "page",
    "free name",
    "50%",
    "a&amp;b",
];

/// Each way to write a link to `N`.
const LINKS: [&str; 10] = [
    "[t](#N)",
    "[t](N)",
    "[t](things.md#N)",
    "<project:#N>",
    "{any}`N`",
    "{ref}`t <N>`",
    "{eq}`N`",
    "{term}`N`",
    "{py:func}`N`",
    "{doc}`N`",
];

/// What a link starts with, up to where its target stands.
const OPENERS: [&str; 10] = [
    "](",
    "<project:",
    "{any}`",
    "{ref}`",
    "{eq}`",
    "{term}`",
    "{py:func}`",
    "{doc}`",
    ":any:`",
    ":ref:`",
];

fn server(name: &str, files: &[(&str, String)]) -> (Workspace, ServerState) {
    let conf = "extensions = ['myst_parser']\nmyst_enable_extensions = ['dollarmath', \
                'attrs_block']\nmyst_heading_anchors = 3\n";
    let mut all = vec![("conf.py", conf)];
    all.extend(files.iter().map(|(file, text)| (*file, text.as_str())));
    let (workspace, mut state) = scanned(&format!("rename_links_{name}"), &all);
    for (file, text) in files {
        handle_notification(&mut state, workspace.open(file, text));
    }
    (workspace, state)
}

/// The line and the column of `offset` in `text`, which is ASCII.
fn place(text: &str, offset: usize) -> (u32, u32) {
    let before = &text[..offset];
    let start = before.rfind('\n').map_or(0, |found| found + 1);
    let number = |it: usize| u32::try_from(it).expect("few");
    (number(before.matches('\n').count()), number(offset - start))
}

/// Where each link of `files` leads: a file and a line, that of the title where
/// a label stands above one.
fn destinations(name: &str, files: &[(&str, String)]) -> Vec<Option<(String, u32)>> {
    let (workspace, mut state) = server(name, files);
    let mut found = Vec::new();
    for (file, text) in files {
        let mut links: Vec<usize> = OPENERS
            .iter()
            .flat_map(|opener| text.match_indices(opener).map(|(at, _)| at + opener.len()))
            .collect();
        links.sort_unstable();
        for at in links {
            let (line, column) = place(text, at);
            let to = definition_at(&mut state, workspace.uri(file), line, column);
            found.push(to.map(|to| {
                let to = match to {
                    GotoDefinitionResponse::Scalar(to) => to,
                    GotoDefinitionResponse::Array(mut to) => to.remove(0),
                    GotoDefinitionResponse::Link(_) => panic!("no links were asked for"),
                };
                let is = |(file, _): &&(&str, String)| workspace.uri(file) == to.uri;
                let line = to.range.start.line;
                let below = files.iter().find(is).and_then(|(_, text)| {
                    let mut below = text.lines().skip(line as usize);
                    let is_label = below.next()?.ends_with(")=");
                    (is_label && below.next()?.starts_with('#')).then_some(line + 1)
                });
                (to.uri.to_string(), below.unwrap_or(line))
            }));
        }
    }
    found
}

/// `files` with the label `old` renamed to `new`.
fn renamed(
    name: &str,
    files: &[(&'static str, String)],
    old: &str,
    new: &str,
) -> Result<Vec<(&'static str, String)>, String> {
    let (workspace, mut state) = server(name, files);
    let (file, text) = &files[0];
    let (line, column) = place(text, text.find(&format!("({old})")).expect("a label") + 1);
    let edit = rename_at(&mut state, workspace.uri(file), line, column, new)?;
    let mut changes: BTreeMap<String, Vec<TextEdit>> = edit
        .and_then(|edit| edit.changes)
        .expect("changes")
        .into_iter()
        .map(|(uri, edits)| (uri.to_string(), edits))
        .collect();
    let texts = files.iter().map(|(file, text)| {
        let edits = changes.remove(&workspace.uri(file).to_string());
        (*file, edited(text, edits.unwrap_or_default()))
    });
    Ok(texts.collect())
}

/// The project whose other page has links to `old` and the link `link`.
fn project_with_link(old: &str, link: &str) -> Vec<(&'static str, String)> {
    let role = if old == "gauss" { "eq" } else { "ref" };
    let links = format!("# Page\n\n{{{role}}}`{old}` {{any}}`{old}`\n\n{link}\n");
    let rst = format!("T\n=\n\n:any:`{old}`\n");
    vec![
        ("things.md", format!("{THINGS}\n{link}\n")),
        ("page.md", links),
        ("index.rst", rst),
    ]
}

#[test]
fn test_after_a_rename_every_link_leads_where_it_did() {
    let (mut kept, mut refused) = (0, BTreeMap::<&str, usize>::new());
    for old in ["titled", "plain", "gauss"] {
        for new in NAMES {
            for link in LINKS {
                // Given
                let files = project_with_link(old, &link.replace('N', &new.replace(' ', "%20")));

                // When
                let after = match renamed("table", &files, old, new) {
                    Ok(after) => after,
                    Err(refusal) => {
                        assert!(refusal.contains(new), "{old} {new} {link}: {refusal}");
                        *refused.entry(new).or_default() += 1;
                        continue;
                    }
                };

                // Then
                let before = destinations("table", &files);
                assert!(before.len() == 5 && before[1].is_some(), "{before:?}");
                assert_eq!(
                    destinations("table", &after),
                    before,
                    "{old} {new} {link}: {after:?}"
                );
                kept += 1;
            }
        }
    }
    assert!(
        kept > 80 && refused.len() == NAMES.len(),
        "{kept} {refused:?}"
    );
}

#[test]
fn test_a_refused_rename_names_what_a_link_leads_to_and_the_link() {
    for (old, link, new, thing) in [
        (
            "plain",
            "[o](#page) [](#plain)",
            "page",
            "the label 'plain'",
        ),
        (
            "plain",
            "[o](#myterm)",
            "myterm",
            "the glossary term 'myterm'",
        ),
        ("titled", "{any}`euler`", "euler", "equation"),
        ("titled", "{any}`myfunc`", "myfunc", "the function 'myfunc'"),
        ("titled", "[s](page)", "page", "the document 'Page'"),
        (
            "titled",
            "{ref}`free name`",
            "free name",
            "leads nowhere now",
        ),
    ] {
        // Given
        let page = format!("# Page\n\n{{ref}}`{old}`\n\n{link}\n");
        let files = [("things.md", THINGS.to_string()), ("page.md", page)];

        // When
        let refusal = renamed("message", &files, old, new).expect_err("a refusal");

        // Then
        assert!(refusal.contains(thing), "{refusal}");
        assert!(refusal.contains("line 5 of "), "{refusal}");
        assert!(refusal.contains("page.md"), "{refusal}");
    }
}

#[test]
fn test_a_rename_asks_the_documents_that_include_what_it_changes() {
    // Given — a page that includes the label, and has a heading of the new name
    let files = |heading: &str| {
        vec![
            ("part.txt", "(plain)=\nText\n".to_string()),
            (
                "page.md",
                format!(
                    "# Page\n\n```{{include}} part.txt\n```\n\n## {heading}\n\n[](#setup) {{ref}}`t <plain>`\n"
                ),
            ),
        ]
    };
    let rename = |heading: &str| {
        let files = files(heading);
        let (workspace, mut state) = server("included", &files);
        rename_at(&mut state, workspace.uri("page.md"), 7, 20, "setup")
    };

    // When / Then
    let refusal = rename("Setup").expect_err("a refusal");
    assert!(refusal.contains("the heading 'Setup'"), "{refusal}");
}
