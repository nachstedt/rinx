//! What reads files or feeds another phase, from documents in reStructuredText
//! and in Markdown: the same content gives every phase the same bytes, which is
//! what the caches of the costly steps depend on.
//!
//! `mixed_formats/all.rst` and `all.md` are one document in both formats. It has
//! one of everything that a phase takes out of a document, or that the parser
//! reads a file for, and it includes `part.md` and `part.rst`, which have some of
//! it again.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const ALL_RST: &str = include_str!("mixed_formats/all.rst");
const ALL_MARKDOWN: &str = include_str!("mixed_formats/all.md");
const PART_RST: &str = include_str!("mixed_formats/part.rst");
const PART_MARKDOWN: &str = include_str!("mixed_formats/part.md");

/// The files the document names.
const FILES: &[(&str, &str)] = &[
    ("entities.toml", include_str!("mixed_formats/entities.toml")),
    (
        "needs.json",
        r#"{"current_version": "1", "versions": {"1": {"needs": {"R3": {"id": "R3", "type": "req", "title": "Imported"}}}}}"#,
    ),
    ("part.md", PART_MARKDOWN),
    ("part.rst", PART_RST),
    ("d.csv", "a,b\n"),
    ("c.py", "def f():\n    return 1\n"),
    (
        "p.svg",
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\"/>",
    ),
    ("prolog.rst", ".. |pro| replace:: PROLOG\n"),
    ("site.toml", "project = \"P\"\n"),
    (
        "page.html",
        "{% if prev %}<a rel=prev href=\"{{ prev.href }}\">{% endif %}{% if next %}<a rel=next href=\"{{ next.href }}\">{% endif %}<nav>{% for group in nav_groups %}{{ group.caption }}{% for entry in group.entries recursive %}{% if entry.is_current %}<b>{{ entry.title }}</b>{% endif %}{{ loop(entry.children) }}{% endfor %}{% endfor %}</nav>{{ body }}",
    ),
];

/// A folder of documents and [`FILES`], in which `rinx` runs.
struct Folder(PathBuf);

impl Folder {
    /// A new folder with `documents`, named after the test called `name`.
    fn new(name: &str, documents: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("rinx_mixed_formats_{name}"));
        let _ = fs::remove_dir_all(&root);
        let folder = Self(root);
        for (path, text) in FILES.iter().chain(documents) {
            let target = folder.0.join(path);
            fs::create_dir_all(target.parent().expect("a parent")).expect("create a directory");
            fs::write(target, text).expect("write a file");
        }
        folder
    }

    /// Runs `rinx` with `arguments`, which must succeed, and returns what it says.
    fn rinx(&self, arguments: &str) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_rinx"))
            .current_dir(&self.0)
            .args(arguments.split(' '))
            .output()
            .expect("run rinx");
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{arguments}: {said}");
        said
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).expect("a written file")
    }

    /// Every file of the folder `path`: its name and its text.
    fn read_all(&self, path: &str) -> BTreeMap<String, String> {
        let entries = fs::read_dir(self.0.join(path)).expect("a folder");
        let names = entries.map(|entry| entry.expect("an entry").file_name());
        names
            .map(|name| {
                let name = name.to_string_lossy().into_owned();
                let text = self.read(&format!("{path}/{name}"));
                (name, text)
            })
            .collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What the phases take out of the one document `document`, for the next ones.
#[derive(Debug, PartialEq)]
struct Outputs {
    /// What the doctests, the embedded images and the diagrams are made from.
    costly: [BTreeMap<String, String>; 3],
    search: String,
    page: String,
    reports: String,
}

/// Runs every phase over the document `text` in the format of `suffix`. The name
/// of the file is as that of a `.rst` in all of them.
fn outputs(name: &str, suffix: &str, text: &str) -> Outputs {
    outputs_with(name, suffix, text, &[])
}

/// [`outputs`] with `files` in place of those [`FILES`] of the same names.
fn outputs_with(name: &str, suffix: &str, text: &str, files: &[(&str, &str)]) -> Outputs {
    let document = format!("a.{suffix}");
    let documents = [files, &[(&document, text)]].concat();
    let folder = Folder::new(&format!("{name}_{suffix}"), &documents);
    let mut reports = folder.rinx(&format!(
        "parse --input {document} --output raw.ast --diagrams --entity-schema entities.toml \
         --jinja --jinja-context greeting=Hello --rst-prolog prolog.rst"
    ));
    for phase in [
        &format!("validate_toctree --input raw.ast --output a.ast --allowed {document}"),
        "index --inputs a.ast --output p.index --entity-schema entities.toml --download d.csv --search",
        "extract_doctests --input a.ast --output plan.json",
        "embed_assets --input a.ast --output embeds.json --image p.svg p.svg",
        "render --input a.ast --index p.index --doc-path a --output a.html --config site.toml \
         --template page.html --embeds embeds.json --diagram-outdir diagrams --search \
         --search-output search.html",
    ] {
        reports += &folder.rinx(phase);
    }
    let read = |path: &str| folder.read(path).replace("a.md", "a.rst");
    let alone = |path: &str| BTreeMap::from([(path.to_string(), read(path))]);
    Outputs {
        costly: [
            alone("plan.json"),
            alone("embeds.json"),
            folder.read_all("diagrams"),
        ],
        search: read("search.html"),
        page: read("a.html"),
        reports,
    }
}

#[test]
fn test_every_phase_gets_the_same_from_either_format() {
    // When
    let rst = outputs("phases", "rst", ALL_RST);
    let markdown = outputs("phases", "md", ALL_MARKDOWN);

    // Then
    assert_eq!(markdown.reports, "");
    assert_eq!(rst, markdown);
    let [plan, embeds, diagrams] = &markdown.costly;
    for code in [
        "1 + 1",
        "import math",
        "print(3)",
        "in a note",
        "f(1)",
        "2 + 2",
        "3 + 3",
    ] {
        assert!(plan["plan.json"].contains(code), "{plan:?}");
    }
    assert!(embeds["embeds.json"].contains("p.svg"), "{embeds:?}");
    // Two written ones, those of the included files and that of the entities.
    assert_eq!(diagrams.len(), 5);
    for shown in ["Hello, reader", "Imported", "return", "<td><p>a</p>"] {
        assert!(markdown.page.contains(shown), "{shown} is not on the page");
    }
}

/// [`ALL_MARKDOWN`] with fences of colons but for reStructuredText, which such
/// a fence does not hold.
fn all_with_colons() -> String {
    let mut rst_open = false;
    let lines = ALL_MARKDOWN.lines().map(|line| {
        let embedded = rst_open || line.starts_with("```{eval-rst}");
        rst_open = embedded && line != "```";
        let rest = line.trim_start_matches('`');
        let backticks = line.len() - rest.len();
        if embedded || backticks < 3 {
            format!("{line}\n")
        } else {
            format!("{}{rest}\n", ":".repeat(backticks))
        }
    });
    lines.collect()
}

#[test]
fn test_every_phase_gets_the_same_from_a_fence_of_colons() {
    // Given
    let extension = "---\nmyst:\n  enable_extensions: [colon_fence]\n---\n";
    let text = format!("{extension}{}", all_with_colons());

    // When
    let backticks = outputs("backticks", "md", ALL_MARKDOWN);
    let colons = outputs("colons", "md", &text);

    // Then
    assert!(!text.contains("```{note}") && text.contains(":::{testcode}"));
    assert_eq!(colons, backticks);
}

#[test]
fn test_an_edit_of_the_text_of_markdown_changes_nothing_a_costly_step_reads() {
    // Given — front matter, a comment and text, all of which move the rest down,
    // here and in the files it includes
    let edited = format!(
        "---\nauthor: B\n---\n\n% a comment\n\n{}\n\nMore *text*.\n",
        ALL_MARKDOWN.replace("A block:", "A block, and `more`\nof it:")
    );
    let part_markdown = format!("---\na: b\n---\n\n% a comment\n\nMore.\n\n{PART_MARKDOWN}");
    let part_rst = format!(".. a comment\n\nMore.\n\n{PART_RST}");
    let files = [
        ("part.md", part_markdown.as_str()),
        ("part.rst", part_rst.as_str()),
    ];

    // When
    let before = outputs("edit_before", "md", ALL_MARKDOWN);
    let after = outputs_with("edit_after", "md", &edited, &files);

    // Then
    assert_eq!(before.costly, after.costly);
    assert_ne!(before.search, after.search);
    assert_ne!(before.page, after.page);
}

#[test]
fn test_a_prolog_reaches_no_markdown() {
    // Given
    let text = "# T\n\n|pro|\n\n```{eval-rst}\n|pro|\n```\n";

    // When
    let rst = outputs("prolog", "rst", "T\n=\n\n|pro|\n");
    let markdown = outputs("prolog", "md", text);

    // Then
    assert!(rst.page.contains("PROLOG"));
    assert!(!markdown.page.contains("PROLOG"));
    assert!(
        markdown
            .reports
            .contains("a.md:6:1: substitution.undefined")
    );
}

/// The pages of a project with toctrees of every kind, each written in the format
/// that `suffix` gives its place in the list.
fn pages(name: &str, suffix: impl Fn(usize) -> &'static str) -> Vec<String> {
    let toctree = |suffix: &str, options: &str, entries: &str| match suffix {
        "rst" => format!(
            ".. toctree::\n{}\n",
            format!("   {options}\n{entries}").replace('\n', "\n   ")
        ),
        _ => format!("```{{toctree}}\n{options}\n{entries}\n```\n"),
    };
    let title = |suffix: &str, text: &str, line: &str| match suffix {
        "rst" => format!("{text}\n{}\n\n", line.repeat(text.len())),
        _ => format!("{} {text}\n\n", if line == "=" { "#" } else { "##" }),
    };
    let names = ["index", "a", "b", "c", "glob/x1", "glob/x2", "glob/y"];
    let documents: Vec<(String, String)> = names
        .iter()
        .enumerate()
        .map(|(place, name)| {
            let suffix = suffix(place);
            let mut text = title(suffix, &format!("Page {name}"), "=");
            text += &title(suffix, "Part", "-");
            text += &match *name {
                "index" => [
                    (
                        ":caption: First\n:numbered:\n:maxdepth: 2\n",
                        "a\nNamed <b>",
                    ),
                    (":hidden:\n", "c"),
                    (":glob:\n:reversed:\n:titlesonly:\n", "glob/x*\nglob/y"),
                    ("", "https://example.org\nself"),
                ]
                .map(|(options, entries)| toctree(suffix, options, entries))
                .join("\n"),
                _ => String::new(),
            };
            (format!("{name}.{suffix}"), text)
        })
        .collect();
    let borrowed: Vec<(&str, &str)> = documents
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let (html, said) = build(name, &borrowed, &[]);
    assert_eq!(said, "");
    html
}

/// Every page of `documents`, which may include `fragments`, and what the phases
/// say about them.
fn build(
    name: &str,
    documents: &[(&str, &str)],
    fragments: &[(&str, &str)],
) -> (Vec<String>, String) {
    let folder = Folder::new(name, &[documents, fragments].concat());
    let paths: Vec<&str> = documents.iter().map(|(path, _)| *path).collect();
    let allowed = paths.join(" ");
    let mut said = String::new();
    for path in &paths {
        said += &folder.rinx(&format!("parse --input {path} --output {path}.raw"));
        said += &folder.rinx(&format!(
            "validate_toctree --input {path}.raw --output {path}.ast --allowed {allowed}"
        ));
    }
    let asts = paths.iter().map(|path| format!("{path}.ast"));
    let asts = asts.collect::<Vec<_>>().join(" ");
    said += &folder.rinx(&format!("index --inputs {asts} --output p.index"));
    let html = paths.iter().map(|path| {
        let (name, _) = path.rsplit_once('.').expect("a suffix");
        said += &folder.rinx(&format!(
            "render --input {path}.ast --index p.index --doc-path {name} --output {name}.html \
             --config site.toml --template page.html"
        ));
        folder.read(&format!("{name}.html"))
    });
    let html = html.collect();
    (html, said)
}

/// The texts of the links in `html`, one after another.
fn links(html: &str) -> Vec<String> {
    let after_tag = |link: &str| link.split_once('>').map(|(_, rest)| rest.to_string());
    html.split("<a ")
        .skip(1)
        .filter_map(after_tag)
        .filter_map(|link| link.split_once("</a>").map(|(text, _)| text.to_string()))
        .map(|text| {
            text.replace("<span class=\"section-number\">", "")
                .replace("</span>", "")
        })
        .collect()
}

#[test]
fn test_a_page_goes_on_in_its_own_section_behind_an_embedded_text() {
    // Given — what Sphinx lists for it is what is expected below
    let documents = |options: &str| {
        [
            (
                "index.rst",
                format!("Home\n====\n\n.. toctree::\n{options}\n   lib/index\n   usage\n"),
            ),
            (
                "lib/index.rst",
                "Library\n=======\n\n.. include:: README.md\n   :parser: myst_parser.sphinx_\n\n\
                 Pages of the library:\n\n.. toctree::\n\n   apples\n   pears\n"
                    .to_string(),
            ),
            ("lib/apples.rst", "Apples\n======\n".to_string()),
            ("lib/pears.rst", "Pears\n=====\n".to_string()),
            (
                "usage.md",
                "# Usage\n\n```{eval-rst}\nEmbedded\n========\n```\n\n```{toctree}\nmore\n```\n"
                    .to_string(),
            ),
            ("more.md", "# More\n".to_string()),
        ]
    };
    let readme = [(
        "lib/README.md",
        "# The library\n\n## Install\n\n## License\n",
    )];
    let build = |name: &str, options: &str| {
        let documents = documents(options);
        let documents = documents
            .each_ref()
            .map(|(path, text)| (*path, text.as_str()));
        let (pages, said) = build(name, &documents, &readme);
        assert_eq!(said, "");
        pages
    };

    // When
    let numbered = build("numbered", "   :maxdepth: 2\n   :numbered:\n");
    let unlimited = build("unlimited", "");

    // Then
    assert_eq!(
        links(&numbered[0]),
        [
            "1. Library",
            "1.1. The library",
            "1.2. Apples",
            "1.3. Pears",
            "2. Usage",
            "2.1. Embedded",
            "2.2. More",
        ]
    );
    let library = "<li><a href=\"lib/index.html#the-library\">The library</a>\n<ul>\n  \
                   <li><a href=\"lib/index.html#install\">Install</a></li>\n  \
                   <li><a href=\"lib/index.html#license\">License</a></li>\n</ul>\n  </li>\n  \
                   <li><a href=\"lib/apples.html\">Apples</a></li>";
    assert!(unlimited[0].contains(library), "{}", unlimited[0]);
    // The sidebar shows the reader the page they are on.
    assert!(numbered[2].contains("<b>Apples</b>"), "{}", numbered[2]);
}

#[test]
fn test_toctrees_lead_through_pages_of_both_formats_alike() {
    // When
    let rst = pages("toctree_rst", |_| "rst");

    // Then
    for (name, suffix) in [
        ("toctree_from_rst", ["rst", "md"]),
        ("toctree_from_markdown", ["md", "rst"]),
        ("toctree_markdown", ["md", "md"]),
    ] {
        assert_eq!(pages(name, |place| suffix[place % 2]), rst, "{name}");
    }
    assert!(rst[0].contains("1.1. </span>"), "{}", rst[0]);
    for shown in [
        "rel=prev href=\"a.html\"",
        "rel=next href=\"c.html\"",
        "<nav>First",
    ] {
        assert!(rst[2].contains(shown), "{}", rst[2]);
    }
}

#[test]
fn test_toctrees_list_and_number_a_page_in_the_order_it_is_written() {
    // Given a page with a page above its title, one above its first section and
    // one in it, a page with two titles, and one with a toctree alone
    let rst = [
        (
            "index.rst",
            "I\n=\n\n.. toctree::\n   :numbered:\n\n   a\n   two\n   none\n",
        ),
        (
            "a.rst",
            ".. toctree::\n\n   p\n\nA\n=\n\n.. toctree::\n\n   q\n\nOne\n---\n\n\
             .. toctree::\n\n   r\n\nTwo\n---\n",
        ),
        ("two.rst", "First\n=====\n\nSecond\n======\n"),
        ("none.rst", ".. toctree::\n\n   s\n"),
        ("p.rst", "P\n=\n"),
        ("q.rst", "Q\n=\n"),
        ("r.rst", "R\n=\n"),
        ("s.rst", "S\n=\n"),
    ];
    let markdown = [
        (
            "index.md",
            "# I\n\n```{toctree}\n:numbered:\n\na\ntwo\nnone\n```\n",
        ),
        (
            "a.md",
            "```{toctree}\np\n```\n\n# A\n\n```{toctree}\nq\n```\n\n## One\n\n\
             ```{toctree}\nr\n```\n\n## Two\n",
        ),
        ("two.md", "# First\n\n# Second\n"),
        ("none.md", "```{toctree}\ns\n```\n"),
        ("p.md", "# P\n"),
        ("q.md", "# Q\n"),
        ("r.md", "# R\n"),
        ("s.md", "# S\n"),
    ];

    // When
    let (from_rst, _) = build("page_order_rst", &rst, &[]);
    let (from_markdown, _) = build("page_order_markdown", &markdown, &[]);

    // Then — as in Sphinx 9.0.4
    let expected = [
        "1. P",
        "2. A",
        "2.1. Q",
        "2.2. One",
        "2.2.1. R",
        "2.3. Two",
        "3. First",
        "4. Second",
        "5. S",
    ];
    for html in [&from_rst, &from_markdown] {
        let (_, body) = html[0].split_once("</nav>").expect("a sidebar");
        assert_eq!(links(body), expected);
        assert!(html[6].contains("2.2.1. </span>R</h1>"), "{}", html[6]);
    }
}

#[test]
fn test_a_page_that_another_includes_is_no_orphan() {
    // Given: each format includes a page of the other, and one is only shown
    let home =
        "Home\n====\n\n.. toctree::\n\n   guide\n\n.. include:: extra.md\n   :parser: myst\n";
    let guide =
        "# Guide\n\n```{include} rest.rst\n:parser: rst\n```\n\n```{literalinclude} b.rst\n```\n";
    let folder = Folder::new(
        "included_pages",
        &[
            ("index.rst", home),
            ("guide.md", guide),
            ("extra.md", "Text\n"),
            ("rest.rst", "Text\n"),
            ("b.rst", "Shown\n=====\n"),
        ],
    );
    let files = "--parse-file extra.md extra.md --parse-file rest.rst rest.rst \
                 --parse-file b.rst b.rst";
    let pages = ["index.rst", "guide.md", "extra.md", "rest.rst", "b.rst"];
    for (number, page) in pages.iter().enumerate() {
        folder.rinx(&format!(
            "parse --input {page} --output {number}.ast {files}"
        ));
    }

    // When
    let said = folder.rinx("index --output site.index --inputs 0.ast 1.ast 2.ast 3.ast 4.ast");

    // Then
    let orphans: Vec<&str> = said
        .lines()
        .filter(|line| line.contains("toctree.orphan-document"))
        .collect();
    assert_eq!(orphans.len(), 1, "{said}");
    assert!(orphans[0].contains("'b.rst'"), "{said}");
}
