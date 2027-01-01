//! Paths that lead above the source root, in the build and in the editor: each
//! construct that names a file refuses one, and never takes the file's namesake
//! below the root instead.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// A project in `docs`, with `files` and every [`SHARED`] file both in it and
/// above it.
struct Project {
    top: PathBuf,
}

/// The files that the pages name.
const SHARED: [&str; 7] = [
    "a.png",
    "a.txt",
    "a.rst",
    "a.md",
    "a.csv",
    "a.puml",
    "needs.json",
];

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let top = std::env::temp_dir().join(format!("rinx_above_source_root_{name}"));
        let _ = fs::remove_dir_all(&top);
        let project = Self { top };
        for file in SHARED {
            project.write(file, "Text\n");
            project.write(&format!("docs/{file}"), "Text\n");
        }
        for (path, text) in files {
            project.write(path, text);
        }
        project
    }

    fn write(&self, path: &str, text: &str) {
        let target = self.top.join(path);
        fs::create_dir_all(target.parent().expect("a parent")).expect("create a directory");
        fs::write(target, text).expect("write a file");
    }

    fn rinx(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rinx"))
            .current_dir(self.top.join("docs"))
            .args(args)
            .output()
            .expect("rinx runs")
    }

    /// What `rinx parse` of `page` prints, with whether it succeeded.
    fn parse(&self, page: &str) -> (bool, String) {
        let output = self.rinx(&[
            "parse",
            "--input",
            page,
            "--output",
            "page.ast",
            "--diagrams",
        ]);
        let printed = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.success(), printed)
    }

    /// The codes that `rinx lsp --check` reports on `page`.
    fn editor_codes(&self, page: &str) -> BTreeSet<String> {
        let folder = self.top.join("docs");
        self.editor_codes_in(folder.to_str().expect("a UTF-8 path"), page)
    }

    /// The codes that `rinx lsp --check` reports on `page` with `folder` opened, a
    /// path from `docs`.
    fn editor_codes_in(&self, folder: &str, page: &str) -> BTreeSet<String> {
        let output = self.rinx(&["lsp", "--check", folder]);
        let check: Value = serde_json::from_slice(&output.stdout).expect("--check prints JSON");
        let published = check["published"].as_object().expect("a map of publishes");
        let of_page = published
            .iter()
            .find(|(uri, _)| Path::new(uri.as_str()).ends_with(page))
            .map(|(_, diagnostics)| diagnostics.as_array().expect("an array"));
        let codes = of_page.into_iter().flatten();
        codes
            .filter_map(|diagnostic| Some(diagnostic["code"].as_str()?.to_string()))
            .collect()
    }
}

/// Each construct naming the file `{}` in a page of each format, and the code it
/// is reported under.
const CONSTRUCTS: [(&str, &str, &str, &str); 9] = [
    (
        "a.png",
        ".. image:: {}\n",
        "![a]({})\n",
        "image.above-source-root",
    ),
    (
        "a.png",
        ".. figure:: {}\n\n   Caption\n",
        "```{figure} {}\nCaption\n```\n",
        "image.above-source-root",
    ),
    (
        "a.png",
        "An |a|.\n\n.. |a| image:: {}\n",
        "- ```{image} {}\n  ```\n",
        "image.above-source-root",
    ),
    (
        "a.txt",
        "* :download:`a <{}>`\n",
        "> [a](path:{})\n",
        "download.above-source-root",
    ),
    (
        "a.rst",
        ".. include:: {}\n",
        "```{include} {}\n:parser: rst\n```\n",
        "include.file-unreadable",
    ),
    (
        "a.txt",
        ".. literalinclude:: {}\n",
        "```{literalinclude} {}\n```\n",
        "include.file-unreadable",
    ),
    (
        "a.txt",
        ".. literalinclude:: a.txt\n   :diff: {}\n",
        "```{literalinclude} a.txt\n:diff: {}\n```\n",
        "literalinclude.diff-unreadable",
    ),
    (
        "a.csv",
        ".. csv-table::\n   :file: {}\n",
        "```{csv-table}\n:file: {}\n```\n",
        "csv.file-unreadable",
    ),
    (
        "a.puml",
        ".. uml:: {}\n",
        "```{uml} {}\n```\n",
        "uml.file-unreadable",
    ),
];

#[test]
fn test_each_construct_refuses_a_path_above_the_source_root() {
    // Given — a path that climbs, one that climbs from `/`, and one that comes
    // back into the folder that is the source root
    for (number, (file, rst, markdown, code)) in CONSTRUCTS.into_iter().enumerate() {
        let conf = ("docs/conf.py", "extensions = ['myst_parser']\n");
        for (start, path) in ["../", "/../", "../docs/"].into_iter().enumerate() {
            let written = format!("{path}{file}");
            let rst = format!("Title\n=====\n\n{}", rst.replace("{}", &written));
            let markdown = format!("# Title\n\n{}", markdown.replace("{}", &written));
            let pages = [("docs/rst.rst", &*rst), ("docs/md.md", &*markdown), conf];
            let project = Project::new(&format!("{number}_{start}"), &pages);

            for page in ["rst.rst", "md.md"] {
                // When
                let (succeeded, printed) = project.parse(page);
                let editor = project.editor_codes(page);

                // Then
                assert!(!succeeded, "{page}: {code} {written}");
                assert!(!project.top.join("docs/page.ast").exists());
                let says = format!("'{written}': the path leads above the source root");
                assert!(printed.contains(&says), "{page}: {printed}");
                assert!(printed.contains(code), "{page}: {code}: {printed}");
                assert!(editor.contains(code), "{page}: {code}: {editor:?}");
            }
            let _ = fs::remove_dir_all(&project.top);
        }
    }
}

#[test]
fn test_a_path_within_the_source_root_is_taken_however_the_page_is_named() {
    // Given — every construct in a folder, with a path up to the root
    let blocks = CONSTRUCTS.map(|(file, rst, ..)| {
        let rst = rst.replace(" a.txt\n   :diff:", " ../a.txt\n   :diff:");
        rst.replace("{}", &format!("../{file}"))
    });
    let page = blocks.join("\n");
    let project = Project::new("within", &[("docs/guide/page.rst", &page)]);
    let absolute = project.top.join("docs/guide/page.rst");

    for named in [
        "guide/page.rst",
        "./guide/page.rst",
        "../docs/guide/page.rst",
        absolute.to_str().expect("a UTF-8 path"),
    ] {
        // When
        let (succeeded, printed) = project.parse(named);

        // Then
        assert!(succeeded, "{named}: {printed}");
        assert!(!printed.contains("leads above"), "{named}: {printed}");
    }
}

#[test]
fn test_a_plain_link_above_the_source_root_is_a_broken_link() {
    // Given — a file and a page, both also below the root
    let page = "# Title\n\n[a](../a.txt)\n[b](../index.md)\n";
    let files = [
        ("docs/conf.py", "extensions = ['myst_parser']\n"),
        ("docs/index.md", page),
        ("index.md", "# Above\n"),
    ];
    let project = Project::new("plain_link", &files);

    // When
    let (succeeded, printed) = project.parse("index.md");
    let editor = project.editor_codes("index.md");

    // Then — which the build reports as it renders
    assert!(succeeded, "{printed}");
    assert_eq!(editor, BTreeSet::from(["link.broken-markdown".to_string()]));
}

#[test]
fn test_an_opened_folder_alone_is_no_source_root() {
    // Given — pages two folders below `docs`, naming files in it and above it
    let page = ".. include:: ../../a.rst\n\n.. image:: ../../a.png\n";
    let above = ".. include:: ../../../a.rst\n\n.. image:: ../../../a.png\n";
    let pages = [("docs/a/b/page.rst", page), ("docs/a/b/above.rst", above)];
    let refused = ["image.above-source-root", "include.file-unreadable"];
    let refused = BTreeSet::from(refused.map(String::from));

    for (name, root, expected) in [
        ("conf", Some("docs/conf.py"), &refused),
        ("module", Some("docs/MODULE.bazel"), &refused),
        ("none", None, &BTreeSet::new()),
    ] {
        let files: Vec<_> = pages
            .into_iter()
            .chain(root.map(|root| (root, "")))
            .collect();
        let project = Project::new(&format!("opened_{name}"), &files);
        let absolute = project.top.join("docs/a/b");

        for folder in ["a/b", absolute.to_str().expect("a UTF-8 path")] {
            // When
            let below = project.editor_codes_in(folder, "page.rst");
            let above = project.editor_codes_in(folder, "above.rst");

            // Then
            assert_eq!(below, BTreeSet::new(), "{name}: {folder}");
            assert_eq!(&above, expected, "{name}: {folder}");
        }
    }
}

#[test]
fn test_an_included_file_and_a_template_lead_no_further() {
    // Given — the path in an included file starts at the folder of that file
    let project = Project::new(
        "included",
        &[
            ("docs/page.rst", ".. include:: parts/inner.rst\n"),
            ("docs/fine.rst", ".. include:: parts/fine.rst\n"),
            ("docs/parts/inner.rst", ".. include:: ../../a.rst\n"),
            ("docs/parts/fine.rst", ".. include:: ../a.rst\n"),
            ("docs/template.rst", "{% include \"../a.rst\" %}\n"),
        ],
    );

    // When
    let (included, printed) = project.parse("page.rst");
    let (fine, _) = project.parse("fine.rst");
    let template = project.rinx(&[
        "parse",
        "--input",
        "template.rst",
        "--output",
        "page.ast",
        "--jinja",
    ]);

    // Then
    assert!(!included && fine);
    assert!(
        printed.contains("cannot read '../../a.rst': the path leads above"),
        "{printed}"
    );
    let printed = String::from_utf8_lossy(&template.stderr);
    assert!(!template.status.success(), "{printed}");
    assert!(printed.contains("the path leads above"), "{printed}");
}

#[test]
fn test_no_noqa_lets_a_page_be_built_without_its_file() {
    // Given
    let page = ".. noqa: include.file-unreadable, image.above-source-root\n\n\
                .. include:: ../a.rst\n\n.. image:: ../a.png\n";
    let project = Project::new("noqa", &[("docs/page.rst", page)]);

    // When
    let (succeeded, _) = project.parse("page.rst");

    // Then
    assert!(!succeeded);
}

#[test]
fn test_an_import_key_above_the_source_root_is_refused_where_it_is_used() {
    // Given
    let schema = "[import_keys]\nshared = \"../needs.json\"\n\n[[entity_type]]\nname = \"req\"\n";
    let project = Project::new(
        "import_key",
        &[
            ("docs/entities.toml", schema),
            ("docs/page.rst", ".. needimport:: shared\n"),
            ("docs/direct.rst", ".. needimport:: ../needs.json\n"),
            ("docs/cfg/entities.toml", &schema.replace("../", "../../")),
            ("entities.toml", &schema.replace("../", "")),
        ],
    );

    let of_key = "key 'shared' of [import_keys]: cannot read";
    for (page, schema, expected) in [
        (
            "page.rst",
            "entities.toml",
            format!("{of_key} '../needs.json'"),
        ),
        (
            "page.rst",
            "cfg/entities.toml",
            format!("{of_key} '../../needs.json'"),
        ),
        // A schema above the root, which the build is given by hand
        (
            "page.rst",
            "../entities.toml",
            format!("{of_key} '../needs.json'"),
        ),
        (
            "direct.rst",
            "entities.toml",
            "needimport: cannot read '../needs.json'".to_string(),
        ),
    ] {
        // When
        let output = project.rinx(&[
            "parse",
            "--input",
            page,
            "--output",
            "page.ast",
            "--entity-schema",
            schema,
        ]);

        // Then
        let printed = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{page}: {printed}");
        assert!(
            printed.contains("needimport.file-unreadable"),
            "{page}: {printed}"
        );
        assert!(
            printed.contains(&format!("{expected}: the path leads above")),
            "{page}: {printed}"
        );
    }
}
