//! The quick fix writing a `% noqa:` in Markdown: the comment stands in front of
//! the block, silences the finding, and changes nothing else that is found.

use super::code_action_tests::{actions_at, apply};
use super::test_support::*;
use lsp_types::TextEdit;

/// A project whose Markdown reads the extensions that nest text.
const CONF_PY: &str = "extensions = ['myst_parser']\nmyst_enable_extensions = ['colon_fence', \
                       'attrs_block', 'deflist', 'html_admonition', 'dollarmath']\n";

/// The codes that `text` shows, and the edits of the fixes offered on its line
/// `line` with their titles.
fn fixes(name: &str, text: &str, line: u32) -> (Vec<String>, Vec<(String, Vec<TextEdit>)>) {
    let files = [("conf.py", CONF_PY), ("index.md", text)];
    let (workspace, mut state) = scanned(name, &files);
    let mut published = handle_notification(&mut state, workspace.open("index.md", text));
    published.extend(render_all(&mut state));
    let codes = workspace.codes_for(&published, "index.md");
    let actions = actions_at(&mut state, &workspace, "index.md", line);
    let edits = actions.into_iter().map(|action| {
        let changes = action.edit.and_then(|edit| edit.changes);
        let mut changes = changes.expect("changes by URI");
        let edits = changes.remove(&workspace.uri("index.md"));
        (action.title, edits.expect("edits of the page"))
    });
    (codes.unwrap_or_default(), edits.collect())
}

/// `marked` without its `¦`, which stands in front of where the comment goes,
/// and with the comment there.
fn with_and_without(marked: &str, comment: &str) -> (String, String) {
    (marked.replace('¦', ""), marked.replace('¦', comment))
}

#[test]
fn test_a_finding_in_markdown_is_silenced_in_front_of_its_block() {
    // Given — each page, whose one broken link is in the block marked
    let cases = [
        "¦[a](#no)\n",
        "# T\n¦[a](#no)\n\nb\n",
        "a\n¦# T [a](#no)\n",
        "# T\n\n¦- a\n- [a](#no)\n",
        "# T\n\n- a\n\n¦  [a](#no)\n",
        "# T\n\n¦> [a](#no)\n",
        "> a\n>\n¦> [a](#no)\n>\n> b\n",
        "> > a\n> >\n¦> > [a](#no)\n",
        "# T\n\n```{note}\n¦[a](#no)\n```\n",
        "# T\n\n```{note}\n:class: x\n¦[a](#no)\n```\n",
        "# T\n\n```{note}\n---\nclass: x\n---\n¦[a](#no)\n```\n",
        "> ````{note}\n> ```{tip}\n¦> \u{1f600} [a](#no)\n> ```\n> ````\n",
        "# T\n\n:::{note}\n¦  [a](#no)\n:::\n",
        "# T\n\n¦|[a](#no)|\n|--|\n|b|\n",
        "# T\n\n¦{.x}\n[a](#no)\n",
        "(l)=\n¦# T [a](#no)\n",
        "# T\n\n¦a\n: [a](#no)\n",
        "---\na: b\n---\n¦[a](#no)\n",
    ];

    for marked in cases {
        let quote: String = marked[marked.find('¦').expect("a mark") + '¦'.len_utf8()..]
            .chars()
            .take_while(|c| " >".contains(*c))
            .collect();
        let (text, expected) =
            with_and_without(marked, &format!("{quote}% noqa: link.broken-markdown\n"));
        let line = text[..text.find("(#no)").expect("the link")]
            .matches('\n')
            .count();
        let line = u32::try_from(line).expect("a line");

        // When
        let (codes, offered) = fixes("md_noqa", &text, line);

        // Then
        assert_eq!(codes, ["link.broken-markdown"], "{text}");
        let [(title, edits)] = offered.as_slice() else {
            panic!("one fix: {offered:?} {text}");
        };
        assert_eq!(title, "Suppress link.broken-markdown with % noqa:");
        let fixed = apply(&text, edits);
        assert_eq!(fixed, expected);
        assert_eq!(fixes("md_noqa", &fixed, 0).0, [""; 0], "{fixed}");
    }
}

#[test]
fn test_a_listed_comment_is_extended_and_eval_rst_has_its_own() {
    // Given
    let listed = "% noqa: link.broken-markdown\n[a](#no) {nope}`b`\n";
    let rst = "```{eval-rst}\nA :ref:`no`.\n```\n";

    // When
    let (codes, extended) = fixes("md_noqa_listed", listed, 1);
    let (_, embedded) = fixes("md_noqa_rst", rst, 1);

    // Then
    assert_eq!(codes.len(), 1, "{codes:?}");
    let fixed = apply(listed, &extended[0].1);
    assert!(
        fixed.starts_with(&format!("% noqa: link.broken-markdown, {}\n", codes[0])),
        "{fixed}"
    );
    assert_eq!(fixes("md_noqa_listed", &fixed, 1).0, [""; 0]);
    assert_eq!(embedded[0].0, "Suppress link.broken-ref with .. noqa:");
    let fixed = apply(rst, &embedded[0].1);
    assert_eq!(
        fixed,
        "```{eval-rst}\n.. noqa: link.broken-ref\n\nA :ref:`no`.\n```\n"
    );
    assert_eq!(fixes("md_noqa_rst", &fixed, 3).0, [""; 0]);
}

#[test]
fn test_a_comment_ends_its_line_as_the_file_does() {
    // Given
    let text = "# T\r\n\r\n[a](#no)\r\n";

    // When
    let (_, offered) = fixes("md_noqa_crlf", text, 2);

    // Then
    assert_eq!(
        apply(text, &offered[0].1),
        "# T\r\n\r\n% noqa: link.broken-markdown\r\n[a](#no)\r\n"
    );
}

#[test]
fn test_no_comment_is_offered_in_html() {
    // Given
    let text = "<div class=\"admonition\">\n<p>a</p>\n[a](#no)\n</div>\n";

    // When
    let (codes, offered) = fixes("md_noqa_html", text, 0);

    // Then — the comment stands in front of all of it
    for (_, edits) in &offered {
        let fixed = apply(text, edits);
        assert!(fixed.starts_with("% noqa: "), "{fixed}");
        assert!(fixes("md_noqa_html", &fixed, 0).0.len() < codes.len());
    }
    assert_eq!(offered.is_empty(), codes.is_empty());
}
