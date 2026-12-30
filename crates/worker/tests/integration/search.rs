//! `rinx index --search` and what the site's search is made of after it:
//! `rinx search_symbols` and `rinx search_page`, run as the build runs them.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use rinx_ast::SourceFormat;
use serde_json::Value;

const GUIDE: &str = "\
Guide
=====

See :ref:`search` and :pep:`8`.

.. _setup:

Setup
-----

.. index:: garbage collection
   see: gc; garbage collection

.. glossary::

   Straße
      A way.

Setup
-----

.. py:function:: load(path)
                 loads(text)

.. py:function:: hidden()
   :no-index:

.. c:function:: int run(void)

.. program:: tool

.. option:: -v, --verbose

.. req:: Stop </script>
   :id: REQ_001

.. req::
   :id: REQ_002
";

const API: &str = "\
First
=====

Below
-----

Second
======

.. py:function:: load(path)

.. glossary::

   Straße
      A road.
";

const SCHEMA: &str = "\
[[entity_type]]
name = \"req\"
label = \"Requirement\"
argument = { fields = [\"title\"] }

[[entity_type.attribute]]
name = \"title\"
type = \"string\"
";

/// A project in a directory of its own, taken through the build's phases.
struct Site {
    root: PathBuf,
}

impl Site {
    /// Parses and indexes `documents`, the index with `index_flags`.
    fn indexed(name: &str, documents: &[(&str, &str)], index_flags: &[&str]) -> Self {
        let root = std::env::temp_dir().join(format!("rinx_search_{name}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("sub")).expect("create a directory");
        let site = Self { root };
        site.write("entities.toml", SCHEMA);
        site.write("rinx.toml", "project = \"Demo\"\n");
        site.write(
            "page.html",
            "{% if search %}[{{ search.root }}|{{ search.script }}|{{ search.page_href }}]{% endif %}{{ body }}",
        );
        let mut index = vec!["index", "--output", "project.index"];
        index.extend(["--entity-schema", "entities.toml"]);
        index.extend(index_flags);
        index.push("--inputs");
        let asts: Vec<String> = documents
            .iter()
            .map(|(doc_path, text)| {
                site.write(doc_path, text);
                let ast = format!("{doc_path}.ast");
                site.run(&[
                    "parse",
                    "--input",
                    doc_path,
                    "--output",
                    &ast,
                    "--entity-schema",
                    "entities.toml",
                ]);
                ast
            })
            .collect();
        index.extend(asts.iter().map(String::as_str));
        site.run(&index);
        site
    }

    fn write(&self, path: &str, text: &str) {
        fs::write(self.root.join(path), text).expect("write a file");
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).expect("read a file")
    }

    /// Runs the binary with `args` in the project, returning its messages.
    fn run(&self, args: &[&str]) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_rinx"))
            .current_dir(&self.root)
            .args(args)
            .output()
            .expect("run rinx");
        let messages = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{args:?}: {messages}");
        messages
    }

    /// The page of the document at `doc_path`, and what rendering it said.
    fn page(&self, doc_path: &str) -> (String, String) {
        let messages = self.run(&[
            "render",
            "--input",
            &format!("{doc_path}.ast"),
            "--index",
            "project.index",
            "--doc-path",
            SourceFormat::docname(doc_path),
            "--output",
            "out.html",
            "--config",
            "rinx.toml",
            "--template",
            "page.html",
            "--entity-schema",
            "entities.toml",
        ]);
        (self.read("out.html"), messages)
    }

    /// What the full-text search reads of the document at `doc_path`, whose
    /// page is drawn with `template`.
    fn search_document(&self, doc_path: &str, template: &str) -> String {
        self.write("other.html", template);
        self.run(&[
            "render",
            "--input",
            &format!("{doc_path}.ast"),
            "--index",
            "project.index",
            "--doc-path",
            SourceFormat::docname(doc_path),
            "--output",
            "out.html",
            "--search-output",
            "out.search.html",
            "--config",
            "rinx.toml",
            "--template",
            "other.html",
            "--entity-schema",
            "entities.toml",
        ]);
        self.read("out.search.html")
    }

    /// The page the subcommand `name` writes from the index.
    fn special_page(&self, name: &str) -> String {
        self.run(&[
            name,
            "--index",
            "project.index",
            "--output",
            "out.html",
            "--config",
            "rinx.toml",
            "--template",
            "page.html",
        ]);
        self.read("out.html")
    }

    /// The text of `search_symbols.js`.
    fn symbols(&self) -> String {
        self.run(&[
            "search_symbols",
            "--index",
            "project.index",
            "--output",
            "search_symbols.js",
            "--entity-schema",
            "entities.toml",
        ]);
        self.read("search_symbols.js")
    }
}

/// The argument of the script's one call.
fn argument(script: &str) -> Value {
    let json = script
        .strip_prefix("rinxSearchSymbols(")
        .and_then(|rest| rest.strip_suffix(");\n"))
        .expect("one call");
    serde_json::from_str(json).expect("JSON")
}

const DOCUMENTS: [(&str, &str); 2] = [("sub/guide.rst", GUIDE), ("api.rst", API)];

#[test]
fn test_search_symbols_lists_what_a_project_defines_at_anchors_its_pages_have() {
    // Given
    let site = Site::indexed("symbols", &DOCUMENTS, &["--search"]);

    // When
    let script = site.symbols();

    // Then
    assert!(!script.contains("</script>"), "{script}");
    let symbols = argument(&script);
    assert_eq!(
        symbols["pages"],
        serde_json::json!([["api.html", "First"], ["sub/guide.html", "Guide"]])
    );
    let entries = symbols["entries"].as_array().expect("entries");
    let listed: BTreeSet<(&str, &str, u64)> = entries
        .iter()
        .map(|entry| {
            let kind = usize::try_from(entry[1].as_u64().unwrap()).unwrap();
            (
                symbols["kinds"][kind][0].as_str().unwrap(),
                entry[0].as_str().unwrap(),
                entry[2].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        BTreeSet::from([
            // Defined twice: in each document.
            ("term", "Straße", 0),
            ("term", "Straße", 1),
            ("function", "load", 0),
            ("function", "load", 1),
            ("function", "loads", 1),
            ("C function", "run", 1),
            ("option", "tool.-v", 1),
            ("option", "tool.--verbose", 1),
            ("Requirement", "REQ_001", 1),
            ("Requirement", "REQ_002", 1),
            ("section", "Below", 0),
            ("section", "Second", 0),
            ("section", "Setup", 1),
            ("index entry", "garbage collection", 1),
        ])
    );
    let titles: Vec<&Value> = entries.iter().filter_map(|entry| entry.get(4)).collect();
    assert_eq!(titles, ["Stop </script>"]);

    // … and every anchor is an id of its page.
    let pages = [site.page("api.rst").0, site.page("sub/guide.rst").0];
    for entry in entries {
        let page = usize::try_from(entry[2].as_u64().unwrap()).unwrap();
        let id = format!("id=\"{}\"", entry[3].as_str().unwrap());
        assert!(pages[page].contains(&id), "{entry}: {}", pages[page]);
    }
}

#[test]
fn test_search_symbols_do_not_depend_on_the_order_of_the_documents() {
    // Given
    let reversed: Vec<_> = DOCUMENTS.into_iter().rev().collect();
    let one = Site::indexed("order", &DOCUMENTS, &["--search"]);
    let other = Site::indexed("order_reversed", &reversed, &["--search"]);

    // When / Then
    assert_eq!(one.symbols(), other.symbols());
}

/// The sections `search_symbols.js` lists for the document `text` alone.
fn sections_of(name: &str, text: &str) -> Vec<(String, String)> {
    let site = Site::indexed(name, &[("a.rst", text)], &["--search"]);
    let symbols = argument(&site.symbols());
    let html = site.page("a.rst").0;
    symbols["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .map(|entry| {
            let (title, id) = (entry[0].as_str().unwrap(), entry[3].as_str().unwrap());
            assert!(html.contains(&format!("id=\"{id}\"")), "{id}: {html}");
            (title.to_string(), id.to_string())
        })
        .collect()
}

fn listed(title: &str, id: &str) -> (String, String) {
    (title.to_string(), id.to_string())
}

#[test]
fn test_a_title_is_no_section_though_its_id_is_not_that_of_its_displayed_text() {
    // Given — an apostrophe, typeset after the id was made of the typed one
    let text = "What's new\n==========\n\nBelow\n-----\n\nOlder\n=====\n";

    // When / Then
    assert_eq!(
        sections_of("title_apostrophe", text),
        [listed("Below", "below"), listed("Older", "older")]
    );
}

#[test]
fn test_a_subsection_titled_like_its_page_is_a_section() {
    // Given — the page's lone title typed otherwise than the section below it
    let text = "What's new\n==========\n\nWhat’s new\n----------\n";

    // When / Then
    assert_eq!(
        sections_of("title_repeated", text),
        [listed("What’s new", "whats-new")]
    );
}

#[test]
fn test_a_title_whose_id_an_earlier_label_took_is_no_section() {
    // Given
    let text = ".. _setup:\n\nA paragraph.\n\nSetup\n=====\n\nOther\n=====\n";

    // When / Then
    assert_eq!(
        sections_of("title_id_taken", text),
        [listed("Other", "other")]
    );
}

#[test]
fn test_every_kind_of_page_offers_the_search() {
    // Given
    let site = Site::indexed(
        "pages",
        &DOCUMENTS,
        &["--search", "--domain-index", "py-modindex"],
    );
    let at_the_root = "[./|search.js|search.html]";

    // When / Then
    let (nested, messages) = site.page("sub/guide.rst");
    assert!(
        nested.starts_with("[../|../search.js|../search.html]"),
        "{nested}"
    );
    assert!(
        nested.contains("<a href=\"../search.html\">Search Page</a>"),
        "{nested}"
    );
    assert!(!messages.contains("broken"), "{messages}");
    assert!(site.page("api.rst").0.starts_with(at_the_root));
    for page in ["genindex", "modindex", "search_page"] {
        let html = site.special_page(page);
        assert!(html.starts_with(at_the_root), "{page}: {html}");
    }
}

#[test]
fn test_a_site_without_search_offers_none() {
    // Given
    let site = Site::indexed("off", &DOCUMENTS, &[]);

    // When
    let (html, messages) = site.page("sub/guide.rst");

    // Then
    assert!(!html.contains("search.js"), "{html}");
    assert!(messages.contains("broken ref 'search'"), "{messages}");
}

const HOME: &str = "\
Home
====

Welcome.

.. toctree::
   :caption: Chapters
   :numbered:

   first
   second
";

const FIRST: &str = "\
First
=====

.. contents::

Install *it*
------------

.. math::
   :label: euler

   e = 1

.. py:function:: pkg.run(path)

   Runs.
";

const SECOND: &str = "\
Second
======

Usage
-----

Use it.
";

#[test]
fn test_search_document_is_the_text_of_the_body_and_nothing_around_it() {
    // Given
    let site = Site::indexed(
        "document",
        &[
            ("index.rst", HOME),
            ("first.rst", FIRST),
            ("second.rst", SECOND),
        ],
        &["--search"],
    );

    // When
    let home = site.search_document("index.rst", "{{ body }}");
    let first = site.search_document("first.rst", "{{ body }}");
    let page = site.read("out.html");
    let templated = site.search_document("first.rst", "<nav>{{ nav_tree }}</nav>{{ body }}");

    // Then
    assert!(
        home.ends_with("<h1 id=\"home\">Home</h1>\n<p>Welcome.</p>\n</body></html>\n"),
        "{home}"
    );
    assert!(page.contains("section-number"), "{page}");
    assert!(page.contains("class=\"headerlink\""), "{page}");
    assert!(page.contains("class=\"contents topic\""), "{page}");
    for left_out in ["section-number", "headerlink", "eqno", "contents topic"] {
        assert!(!first.contains(left_out), "{left_out}: {first}");
    }
    assert!(first.starts_with("<!DOCTYPE html>\n<html "), "{first}");
    assert!(
        first.contains("<title data-pagefind-meta=\"title\">First</title>"),
        "{first}"
    );
    assert!(first.contains(">Install <em>it</em>"), "{first}");
    assert!(first.contains("data-pagefind-title=\"pkg.run\""), "{first}");
    assert_eq!(templated, first);
}

#[test]
fn test_search_documents_do_not_change_with_the_navigation() {
    // Given — the chapters in another order, so that each number changes
    let documents = |home| {
        [
            ("index.rst", home),
            ("first.rst", FIRST),
            ("second.rst", SECOND),
        ]
    };
    let reordered = HOME.replace("   first\n   second\n", "   second\n   first\n");
    let before = Site::indexed("order_before", &documents(HOME), &["--search"]);
    let after = Site::indexed("order_after", &documents(&reordered), &["--search"]);

    for doc_path in ["index.rst", "first.rst", "second.rst"] {
        // When
        let [before, after] = [&before, &after].map(|site| {
            let search_document = site.search_document(doc_path, "{{ body }}");
            (search_document, site.read("out.html"))
        });

        // Then
        assert_ne!(before.1, after.1, "the page of {doc_path}");
        assert_eq!(before.0, after.0, "the search document of {doc_path}");
    }
}

#[test]
fn test_a_site_without_search_writes_no_search_document() {
    // Given
    let site = Site::indexed("document_off", &[("first.rst", FIRST)], &[]);

    // When
    let (page, _) = site.page("first.rst");
    let output = Command::new(env!("CARGO_BIN_EXE_rinx"))
        .current_dir(&site.root)
        .args([
            "render",
            "--input",
            "first.rst.ast",
            "--index",
            "project.index",
        ])
        .args([
            "--doc-path",
            "first",
            "--output",
            "out.html",
            "--config",
            "rinx.toml",
        ])
        .args([
            "--template",
            "page.html",
            "--search-output",
            "out.search.html",
        ])
        .output()
        .expect("run rinx");

    // Then
    assert!(!page.contains("data-pagefind"), "{page}");
    assert!(!output.status.success());
    let messages = String::from_utf8_lossy(&output.stderr);
    assert!(messages.contains("written with --search"), "{messages}");
}

#[test]
fn test_a_no_search_document_is_found_by_its_objects_only() {
    // Given
    let guide = format!(":no-search:\n\n{GUIDE}");
    let documents = [("sub/guide.rst", guide.as_str()), ("api.rst", API)];
    let left_out = Site::indexed("no_search", &documents, &["--search"]);
    let searched = Site::indexed("no_search_without", &DOCUMENTS, &["--search"]);

    // When
    let symbols = argument(&left_out.symbols());

    // Then — the page itself is the same, without the field
    assert_eq!(
        left_out.search_document("sub/guide.rst", "{{ body }}"),
        "<!DOCTYPE html>\n<html lang=\"en\"><body>\n</body></html>\n"
    );
    assert_eq!(
        symbols["pages"],
        serde_json::json!([["api.html", "First"], ["sub/guide.html", ""]])
    );
    let names: BTreeSet<&str> = symbols["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter(|entry| entry[2] == 1)
        .map(|entry| entry[0].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        BTreeSet::from([
            "REQ_001",
            "REQ_002",
            "load",
            "loads",
            "run",
            "tool.--verbose",
            "tool.-v",
        ])
    );
    assert_eq!(
        left_out.page("sub/guide.rst").0,
        searched.page("sub/guide.rst").0
    );
}

#[test]
fn test_every_page_and_search_file_names_the_sites_language() {
    // Given
    let site = Site::indexed("language", &DOCUMENTS, &["--search"]);
    site.write("rinx.toml", "language = \"pt_BR\"\n");
    site.write("page.html", "{{ language }}");

    // When / Then
    assert_eq!(site.page("api.rst").0, "pt-BR");
    for page in ["genindex", "modindex", "search_page"] {
        assert_eq!(site.special_page(page), "pt-BR", "{page}");
    }
    assert!(
        site.search_document("api.rst", "")
            .starts_with("<!DOCTYPE html>\n<html lang=\"pt-BR\">")
    );
}

/// Raw HTML as people write it, and as one may try to speak to the search.
const PAGE_WITH_HTML: &str = "\
---
myst:
  enable_extensions: [deflist, dollarmath, strikethrough, tasklist]
---
# An orchard & its trees

Apples <kbd data-pagefind-ignore>K</kbd> ripen.

<div data-pagefind-body>

## Pears

</div>
</body>

<script>const quince = 1;</script>

After a stray end tag.

- [x] water ~~often~~ daily, $x^2$ litres

quince
: a fruit
: a script

<!-- a comment nobody closes
";

#[test]
fn test_a_markdown_page_is_searched_by_its_titles_and_its_text() {
    // Given
    let documents = [("api.rst", API), ("sub/orchard.md", PAGE_WITH_HTML)];
    let site = Site::indexed("markdown", &documents, &["--search"]);

    // When
    let symbols = argument(&site.symbols());
    let read = site.search_document("sub/orchard.md", "{{ body }}");
    let page = site.page("sub/orchard.md").0;

    // Then
    assert_eq!(
        symbols["pages"][1],
        serde_json::json!(["sub/orchard.html", "An orchard & its trees"])
    );
    let entries = symbols["entries"].as_array().expect("entries");
    let pears = entries.iter().find(|entry| entry[0] == "Pears");
    assert_eq!(pears.expect("the section")[3], "pears");
    assert!(page.contains("id=\"pears\""), "{page}");

    assert!(
        read.contains(
            "<title data-pagefind-meta=\"title\">An orchard &amp; its trees</title></head>"
        ),
        "{read}"
    );
    assert_eq!(read.matches("data-pagefind-").count(), 1, "{read}");
    assert_eq!(read.matches("</body>").count(), 1, "{read}");
    assert!(read.contains("After a stray end tag."), "{read}");
    assert!(read.contains("water <s>often</s> daily"), "{read}");
    assert!(
        read.contains("<mi>x</mi>") && !read.contains("x^2"),
        "{read}"
    );
    assert!(
        read.contains("a fruit") && read.contains("a script"),
        "{read}"
    );
    // The page itself has what the author wrote.
    assert!(page.contains("<div data-pagefind-body>"), "{page}");
}
