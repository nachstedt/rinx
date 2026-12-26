//! The quick fix writing a `noqa` comment, in and around every directive there
//! is: the finding goes, none comes, and the page stays as it is.

use super::preview_tests::{page_of, preview};
use super::test_support::*;
use lsp_types::{CodeAction, Range};

const CONF: &str = "extensions = ['myst_parser', 'sphinx_needs', 'sphinx_design']\n\
                    myst_enable_extensions = ['dollarmath']\nneeds_from_toml = 'needs.toml'\n";
const NEEDS: &str = "[[needs.types]]\ndirective = \"req\"\ntitle = \"Requirement\"\n";

/// What directives are given, with `R` for a reference that leads nowhere: the
/// argument and the lines below. Those that take rows, entries, terms, a caption or
/// a table have one of them each.
const CONTENTS: [(&str, &str); 11] = [
    ("", "a R"),
    ("a.png", "a R\n\nb"),
    ("a.png", "a\n\nb R"),
    ("a", "- - b\n  - R"),
    ("a", "term R\n  a"),
    ("a", "term\n  a R\n\n  b"),
    ("a", "term\n  a\n\n  b R"),
    ("a", "\n| a |\n|---|\n| R |"),
    ("a R", "| a |\n|---|\n| R |"),
    ("a", "=====\na\n=====\nb R\n====="),
    ("a", "index\n\n- a R"),
];

/// The name of every directive, that of a domain with it, and an entity's.
fn names() -> Vec<String> {
    let mut names: Vec<String> = rinx_parser::directive_specs()
        .flat_map(|spec| spec.names.iter().map(ToString::to_string))
        .collect();
    names.extend(
        rinx_parser::domain_directive_specs().flat_map(|(domain, spec)| {
            let name = move |name: &&str| format!("{}:{name}", domain.as_str());
            spec.names.iter().map(name).collect::<Vec<_>>()
        }),
    );
    names.push("req".to_string());
    names
}

/// A page with the directive `name` in Markdown or reStructuredText.
fn page(suffix: &str, name: &str, (argument, content): (&str, &str)) -> String {
    let filled = |text: &str, reference: &str| text.replace('R', reference);
    if suffix == "md" {
        let reference = "{ref}`nope`";
        let (argument, content) = (filled(argument, reference), filled(content, reference));
        return format!("# T\n\na\n\n````{{{name}}} {argument}\n{content}\n````\n\nb\n");
    }
    let (argument, content) = (
        filled(argument, ":ref:`nope`"),
        filled(content, ":ref:`nope`"),
    );
    let content = content.replace('\n', "\n   ").replace("\n   \n", "\n\n");
    format!("T\n=\n\na\n\n.. {name}:: {argument}\n\n   {content}\n\nb\n")
}

/// What is found on a page, sorted, and what the page is.
type Rendered = (Vec<String>, String);

/// A server with one page, whose text is exchanged.
struct OnePage {
    workspace: Workspace,
    state: ServerState,
    file: String,
    version: i32,
}

impl OnePage {
    fn new(suffix: &str) -> Self {
        let file = format!("page.{suffix}");
        let files = [("conf.py", CONF), ("needs.toml", NEEDS), (&file, "")];
        let (workspace, mut state) = scanned(&format!("noqa_directives_{suffix}"), &files);
        handle_notification(&mut state, workspace.open(&file, ""));
        Self {
            workspace,
            state,
            file,
            version: 1,
        }
    }

    fn rendered(&mut self, text: &str) -> Rendered {
        self.version += 1;
        let change = self.workspace.change(&self.file, self.version, text);
        let mut published = handle_notification(&mut self.state, change);
        published.extend(render_all(&mut self.state));
        let codes = self.workspace.codes_for(&published, &self.file);
        let mut codes = codes.unwrap_or_default();
        codes.sort();
        let uri = self.workspace.uri(&self.file);
        let html = page_of(&handle_request(&mut self.state, preview(uri)));
        (codes, html)
    }

    /// Every fix offered for `text`, the page's text: its code, how many findings
    /// it is for, and the text with it.
    fn fixed(&mut self, text: &str) -> Vec<(String, usize, String)> {
        let uri = self.workspace.uri(&self.file);
        let at = |line| lsp_types::Position::new(line, 0);
        let actions: Vec<CodeAction> =
            self.state
                .code_actions(&uri, Range::new(at(0), at(99)), None);
        let fixes = actions.into_iter().filter_map(|action| {
            let code = action.title.strip_prefix("Suppress ")?.split(' ').next()?;
            let edits = action.edit?.changes?.remove(&uri)?;
            let count = action.diagnostics.map_or(0, |found| found.len());
            Some((code.to_string(), count, edited(text, edits)))
        });
        fixes.collect()
    }
}

#[test]
fn test_a_fix_beside_any_directive_silences_its_finding_and_nothing_else_in_markdown() {
    check_every_fix("md");
}

#[test]
fn test_a_fix_beside_any_directive_silences_its_finding_and_nothing_else_in_rst() {
    check_every_fix("rst");
}

/// Makes each fix offered on a page with a directive, for every directive and what
/// it may be given, and compares the page and its findings before and after.
fn check_every_fix(suffix: &str) {
    let names = names();
    let mut faults = Vec::new();
    let mut server = OnePage::new(suffix);
    let mut asked = 0;
    for (name, content) in names
        .iter()
        .flat_map(|name| CONTENTS.map(|content| (name, content)))
    {
        // Given
        let text = page(suffix, name, content);
        let (codes, html) = server.rendered(&text);

        // When
        for (code, count, fixed) in server.fixed(&text) {
            // Then — a comment before a directive covers all of it
            let (left, shown) = server.rendered(&fixed);
            let others = |found: &[String]| -> Vec<String> {
                found.iter().filter(|it| **it != code).cloned().collect()
            };
            let silenced = codes.len().saturating_sub(left.len());
            if others(&left) != others(&codes) || silenced < count || shown != html {
                faults.push(format!("{code}: {codes:?} -> {left:?}\n{fixed}"));
            }
            asked += 1;
        }
    }
    assert!(asked > 3 * names.len(), "{asked}");
    assert!(faults.is_empty(), "{}: {}", faults.len(), faults.join("\n"));
}
