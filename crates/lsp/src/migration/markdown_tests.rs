//! Migrating projects that are written in Markdown, or in both formats.

use std::path::Path;

use super::finding::{ExportedFile, MigrationFinding};
use super::init::{InitOptions, init_from_sphinx};
use super::plan::MigrationPlan;
use super::test_support::{created, temp_tree, written};

const PNG: (&str, &str) = ("_static/logo.png", "png");

fn plan(root: &Path) -> MigrationPlan {
    init_from_sphinx(root, &InitOptions::default()).expect("a plan")
}

fn messages(plan: &MigrationPlan, root: &Path) -> Vec<String> {
    let root = format!("{}/", root.display());
    plan.findings
        .iter()
        .map(|finding| finding.message().replace(&root, ""))
        .collect()
}

#[test]
fn test_a_markdown_project_is_declared_with_all_its_files() {
    // Given — each way in which Markdown names a file, `<img>` through the
    // front matter
    let root = temp_tree(
        "markdown",
        &[
            (
                "conf.py",
                "extensions = ['myst_parser', 'sphinx.ext.intersphinx', 'sphinx.ext.mathjax']\n\
                 exclude_patterns = ['README.md', 'parts']\n\
                 smartquotes = False\n\
                 myst_enable_extensions = ['deflist', 'colon_fence']\n\
                 myst_heading_anchors = 2\n\
                 myst_substitutions = {'who': 'world'}\n",
            ),
            (
                "index.md",
                "---\nmyst:\n  enable_extensions: [html_image]\n---\n# Home\n\n\
                 ```{toctree}\nguide\nold\n```\n\n\
                 [Notes](notes.txt), [data](path:data/b.csv), [the guide](guide.md), \
                 [gone](gone.txt), [web](https://example.org/a.txt)\n\n\
                 ![Logo](_static/logo.png) and <img src=\"_static/other.png\">\n\n\
                 ```{include} parts/part.md\n```\n\n\
                 ```{literalinclude} code.py\n```\n\n\
                 ```{uml} flow.puml\n```\n\n\
                 ```{csv-table}\n:file: data/a.csv\n```\n",
            ),
            ("guide.md", "# Guide\n"),
            ("old.rst", "Old\n===\n"),
            ("README.md", "# Not a page\n"),
            ("parts/part.md", "A part.\n"),
            ("notes.txt", "notes\n"),
            ("data/a.csv", "a,b\n"),
            ("data/b.csv", "a,b\n"),
            ("code.py", "x = 1\n"),
            ("flow.puml", "A -> B\n"),
            ("_static/other.png", "png"),
            PNG,
        ],
    );

    // When
    let plan = plan(&root);

    // Then
    assert_eq!(messages(&plan, &root), Vec::<String>::new());
    let build = created(&plan, &root, "BUILD.bazel");
    for lines in [
        "        [\"**/*.md\", \"**/*.rst\"],\n        exclude = [\n            \"README.md\",\n            \
         \"bazel-*/**\",\n            \"parts/**\",\n        ],\n",
        "    parse_data = [\n        \"code.py\",\n        \"data/a.csv\",\n        \"flow.puml\",\n        \"parts/part.md\",\n    ],\n",
        "    diagrams = True,\n",
        "    images = [\n        \"_static/logo.png\",\n        \"_static/other.png\",\n    ],\n",
        "    downloads = [\n        \"data/b.csv\",\n        \"notes.txt\",\n    ],\n",
        "    parse_config = \"rinx_parser.toml\",\n",
    ] {
        assert!(build.contains(lines), "{lines:?} missing from:\n{build}");
    }
    assert_eq!(
        created(&plan, &root, "rinx_parser.toml"),
        "smartquotes = false\n\n[myst]\nenable_extensions = [\"colon_fence\", \"deflist\"]\n\
         heading_anchors = 2\n\n[myst.substitutions]\nwho = \"world\"\n"
    );
}

#[test]
fn test_only_the_formats_with_documents_are_globbed_for() {
    // Given — Bazel refuses a pattern without a match
    let markdown = temp_tree(
        "markdown_only",
        &[
            ("conf.py", "extensions = ['myst_parser']\n"),
            ("index.md", "# Home\n"),
        ],
    );
    let rst = temp_tree(
        "readme_beside_rst",
        &[
            ("conf.py", "myst_heading_anchors = 2\n"),
            ("index.rst", "Home\n====\n"),
            ("README.md", "# Not a page\n"),
        ],
    );

    // When
    let build = |root: &Path| created(&plan(root), root, "BUILD.bazel").to_string();

    // Then
    let excluding_bazel = "        exclude = [\"bazel-*/**\"],\n";
    assert!(build(&markdown).contains(&format!("        [\"**/*.md\"],\n{excluding_bazel}")));
    assert!(build(&rst).contains(&format!("        [\"**/*.rst\"],\n{excluding_bazel}")));
    assert!(!written(&plan(&rst), &rst).contains(&"rinx_parser.toml".to_string()));
}

#[test]
fn test_what_conf_py_says_in_vain_is_named_with_its_line() {
    // Given
    let root = temp_tree(
        "markdown_findings",
        &[
            (
                "conf.py",
                "extensions = ['myst_parser']\n\
                 myst_gfm_only = True\n\
                 myst_heading_anchors = depth()\n\
                 myst_enable_extensions = ['deflist', 'fieldlist']\n\
                 myst_substitutions = {'a': None, 'b': 'c'}\n\
                 source_suffix = {'.md': 'markdown', '.ipynb': 'jupyter_notebook'}\n\
                 language = 'german'\n",
            ),
            ("index.md", "# Home\n"),
        ],
    );

    // When
    let plan = plan(&root);

    // Then
    let messages = messages(&plan, &root);
    for (message, start) in messages.iter().zip([
        "conf.py:2: `myst_gfm_only` is not supported by rinx: ",
        "conf.py:3: `myst_heading_anchors` is not a literal",
        "conf.py:4: ",
        "conf.py:6: rinx reads no notebooks, so `.ipynb`",
        "conf.py:7: ",
        "conf.py:5: the substitution `a` has a value TOML cannot hold",
    ]) {
        assert!(message.starts_with(start), "{start}: {messages:#?}");
    }
    assert_eq!(messages.len(), 6, "{messages:#?}");
    assert_eq!(
        created(&plan, &root, "rinx_parser.toml"),
        "[myst]\nenable_extensions = [\"deflist\"]\n\n[myst.substitutions]\nb = \"c\"\n"
    );
}

#[test]
fn test_the_substitutions_that_can_be_read_are_carried_over() {
    // Given
    let root = temp_tree(
        "partial_substitutions",
        &[
            (
                "conf.py",
                "extensions = ['myst_parser']\n\
                 myst_substitutions = {\n    'name': 'Acme',\n    'version': f(),\n    \
                 'in': {'a': (1, 2), 'b': f()},\n    **more,\n}\n",
            ),
            ("index.md", "# Home\n"),
        ],
    );

    // When
    let plan = plan(&root);

    // Then
    let messages = messages(&plan, &root);
    for (message, start) in messages.iter().zip([
        "conf.py:4: rinx cannot read the value of `version` in `myst_substitutions`",
        "conf.py:5: rinx cannot read the value of `in.b` in `myst_substitutions`",
        "conf.py:6: rinx cannot tell which names this adds to `myst_substitutions`",
    ]) {
        assert!(message.starts_with(start), "{start}: {messages:#?}");
    }
    assert_eq!(messages.len(), 3, "{messages:#?}");
    assert_eq!(
        created(&plan, &root, "rinx_parser.toml"),
        "[myst.substitutions]\nname = \"Acme\"\n\n[myst.substitutions.in]\na = [1, 2]\n"
    );
}

#[test]
fn test_the_items_of_lists_that_can_be_read_are_carried_over() {
    // Given
    let root = temp_tree(
        "partial_lists",
        &[
            (
                "conf.py",
                "extensions = [\n    'myst_parser',\n    'mine',\n    MORE,\n]\n\
                 exclude_patterns = ['drafts', VENV]\n\
                 myst_enable_extensions = ['deflist', X]\n\
                 myst_substitutions = {'versions': ['1.0', release], 'name': 'Acme'}\n\
                 modindex_common_prefix = ['a.', X]\n",
            ),
            ("index.md", "# Home\n"),
            ("drafts/a.md", "# Draft\n"),
        ],
    );

    // When
    let plan = plan(&root);

    // Then — a list without one of its items would be another one
    assert_eq!(
        created(&plan, &root, "rinx_parser.toml"),
        "[myst]\nenable_extensions = [\"deflist\"]\n\n[myst.substitutions]\nname = \"Acme\"\n"
    );
    let build = created(&plan, &root, "BUILD.bazel");
    assert!(build.contains("drafts"), "{build}");
    let config = created(&plan, &root, "rinx.toml");
    assert!(config.contains("[\"a.\"]"), "{config}");
    let messages = messages(&plan, &root);
    for (message, start) in messages.iter().zip([
        "conf.py:4: rinx cannot read this item of `extensions`",
        "conf.py:6: rinx cannot read this item of `exclude_patterns`",
        "conf.py:7: rinx cannot read this item of `myst_enable_extensions`",
        "conf.py:8: rinx cannot read the value of `versions[1]` in `myst_substitutions`",
        "conf.py:9: this item of `modindex_common_prefix` is computed",
        "conf.py:3: rinx does not know the extension `mine`",
        "conf.py:8: not every item of the substitution `versions` can be read",
    ]) {
        assert!(message.starts_with(start), "{start}: {messages:#?}");
    }
    assert_eq!(messages.len(), 7, "{messages:#?}");
}

#[test]
fn test_what_is_not_known_of_a_table_takes_no_default_from_it() {
    // Given
    let cases = [
        ("source_suffix = {**base, '.txt': 'restructuredtext'}\n", ""),
        ("source_suffix = {'.rst': RST, '.md': 'markdown'}\n", ""),
        (
            "myst_url_schemes = {'https': None, 'wiki': BASE + '/{{path}}'}\n",
            "[myst.url_schemes.https]\n\n[myst.url_schemes.wiki]\n",
        ),
        ("source_suffix = ['.txt', X]\n", ""),
        (
            "myst_url_schemes = {**base, 'wiki': 'w'}\n",
            "[myst.url_schemes.ftp]\n\n[myst.url_schemes.http]\n\n[myst.url_schemes.https]\n\n\
             [myst.url_schemes.mailto]\n\n[myst.url_schemes.wiki]\nurl = \"w\"\n",
        ),
    ];

    for (index, (conf, config)) in cases.into_iter().enumerate() {
        let conf = format!("extensions = ['myst_parser']\n{conf}");
        let root = temp_tree(
            &format!("default_entries_{index}"),
            &[
                ("conf.py", &conf),
                ("index.rst", "Home\n====\n"),
                ("a.md", "# A\n"),
            ],
        );

        // When
        let plan = plan(&root);

        // Then
        let build = created(&plan, &root, "BUILD.bazel");
        assert!(
            build.contains("[\"**/*.md\", \"**/*.rst\"]"),
            "{conf}: {build}"
        );
        if config.is_empty() {
            assert!(!written(&plan, &root).contains(&"rinx_parser.toml".to_string()));
        } else {
            assert_eq!(created(&plan, &root, "rinx_parser.toml"), config);
        }
        assert_eq!(messages(&plan, &root).len(), 1, "{conf}");
    }
}

#[test]
fn test_documents_of_another_suffix_are_one_finding_for_each() {
    // Given
    let root = temp_tree(
        "other_suffixes",
        &[
            (
                "conf.py",
                "extensions = ['myst_parser']\n\
                 source_suffix = {'.txt': 'restructuredtext', '.markdown': 'markdown', \
                 '.md': 'markdown'}\n",
            ),
            ("index.md", "# Home\n"),
            ("a.txt", "A\n=\n"),
            ("b.txt", "B\n=\n"),
            ("c.markdown", "# C\n"),
        ],
    );

    // When
    let plan = plan(&root);

    // Then
    let finding = |suffix: &str, to: &str, names: &[&str]| MigrationFinding::UnsupportedSuffix {
        suffix: suffix.to_string(),
        rename_to: to.to_string(),
        documents: names.iter().map(|name| root.join(name)).collect(),
    };
    assert_eq!(
        plan.findings,
        [
            finding(".markdown", ".md", &["c.markdown"]),
            finding(".txt", ".rst", &["a.txt", "b.txt"]),
        ]
    );
    assert!(created(&plan, &root, "BUILD.bazel").contains("[\"**/*.md\"]"));
}

#[test]
fn test_of_two_files_for_one_document_the_first_is_taken() {
    // Given
    let root = temp_tree(
        "same_document",
        &[
            ("conf.py", "extensions = ['myst_parser']\n"),
            ("index.rst", "Home\n====\n"),
            ("a/page.rst", "A\n=\n"),
            ("a/page.md", "# A\n"),
        ],
    );

    // When
    let plan = plan(&root);

    // Then
    assert_eq!(
        plan.findings,
        [MigrationFinding::SameDocument {
            path: root.join("a/page.rst"),
            used: root.join("a/page.md"),
        }]
    );
    let build = created(&plan, &root, "BUILD.bazel");
    assert!(build.contains("            \"a/page.rst\",\n"), "{build}");
    assert!(!build.contains("page.md"), "{build}");
}

#[test]
fn test_a_library_without_documents_is_not_written_in_silence() {
    // Given
    let page = ("index.md", "# Home\n");
    let empty = "has no document for the library, so its `srcs` match nothing, which Bazel refuses";
    let cases: [(&str, &str, &[&str]); 4] = [
        (
            "empty_appended",
            "extensions = []\nextensions.append('myst_parser')\n",
            &["changed here", "1 `.md` file is not read", empty],
        ),
        (
            "empty_added",
            "extensions = found(['myst_parser'])\n",
            &["is not a literal", "1 `.md` file is not read", empty],
        ),
        (
            "empty_without",
            "extensions = ['sphinx.ext.mathjax']\n",
            &["1 `.md` file is not read", empty],
        ),
        (
            "empty_nothing",
            "project = 'P'\n",
            &["its `.md` files are left out"],
        ),
    ];

    for (name, conf, expected) in cases {
        // When
        let root = temp_tree(name, &[("conf.py", conf), page]);
        let messages = messages(&plan(&root), &root);

        // Then
        assert_eq!(messages.len(), expected.len(), "{messages:#?}");
        for part in expected {
            assert!(
                messages.iter().any(|it| it.contains(part)),
                "{part}: {messages:#?}"
            );
        }
    }
}

#[test]
fn test_myst_nb_is_migrated_and_named_for_what_is_missing() {
    // Given
    let root = temp_tree(
        "myst_nb",
        &[
            (
                "conf.py",
                "extensions = ['myst_nb']\nmyst_heading_anchors = 2\n",
            ),
            ("index.md", "# Home\n"),
            ("b.rst", "B\n=\n"),
            ("c.ipynb", "{}"),
        ],
    );

    // When
    let plan = plan(&root);

    // Then
    let messages = messages(&plan, &root);
    assert_eq!(messages.len(), 1, "{messages:#?}");
    assert!(messages[0].contains("reads no notebooks"));
    assert!(created(&plan, &root, "BUILD.bazel").contains("[\"**/*.md\", \"**/*.rst\"]"));
    assert!(created(&plan, &root, "rinx_parser.toml").contains("heading_anchors = 2"));
}

#[test]
fn test_the_dropped_file_of_a_pair_declares_nothing() {
    // Given
    let root = temp_tree(
        "dropped_file",
        &[
            ("conf.py", "extensions = ['myst_parser']\n"),
            ("index.md", "# Home\n\n![](_static/logo.png)\n"),
            (
                "index.rst",
                "Home\n====\n\n.. image:: gone.png\n\n.. image:: other.png\n",
            ),
            ("other.png", "png"),
            PNG,
        ],
    );

    // When
    let plan = plan(&root);

    // Then
    assert_eq!(messages(&plan, &root).len(), 1);
    let build = created(&plan, &root, "BUILD.bazel");
    assert!(
        build.contains("logo.png") && !build.contains("other.png"),
        "{build}"
    );
}

#[test]
fn test_a_link_to_a_file_outside_the_directory_is_named() {
    // Given — a file above, one that is not there, a directory, and a way back
    // in, which the build does not take either
    let outside = temp_tree("linked_outside", &[("LICENSE.txt", "MIT\n")]);
    let root = temp_tree(
        "links_out",
        &[
            ("conf.py", "extensions = ['myst_parser']\n"),
            (
                "index.md",
                "# Home\n\n[License](../rinx_lsp_init_linked_outside/LICENSE.txt), \
                 [gone](../rinx_lsp_init_linked_outside/gone.txt), \
                 [all](../rinx_lsp_init_linked_outside), \
                 [self](../rinx_lsp_init_links_out/index.md)\n",
            ),
        ],
    );

    // When
    let plan = plan(&root);

    // Then
    assert_eq!(
        plan.findings,
        [outside.join("LICENSE.txt"), root.join("index.md")]
            .map(|path| MigrationFinding::OutsideSourceRoot { path, label: None })
    );
    assert!(!created(&plan, &root, "BUILD.bazel").contains("downloads"));
}

#[test]
fn test_the_prolog_is_no_document_where_txt_files_are() {
    // Given
    let root = temp_tree(
        "txt_prolog",
        &[
            (
                "conf.py",
                "source_suffix = ['.rst', '.txt']\nrst_prolog = 'Before'\nrst_epilog = 'After'\n",
            ),
            ("index.rst", "Home\n====\n"),
        ],
    );

    // When
    let plan = plan(&root);

    // Then
    assert_eq!(created(&plan, &root, "rst_prolog"), "Before\n");
    assert_eq!(created(&plan, &root, "rst_epilog"), "After\n");
    let build = created(&plan, &root, "BUILD.bazel");
    assert!(build.contains("rst_prolog = \"rst_prolog\""), "{build}");
}

#[test]
fn test_each_file_named_by_a_path_out_of_the_module_is_reported() {
    // Given — no path of them is one the build takes, whether the file has a
    // namesake inside (`a.png`) or lies inside itself (`b.csv`)
    let files = [
        ("a.png", ""),
        ("docs/a.png", ""),
        ("docs/b.csv", ""),
        ("c.txt", ""),
        ("d.rst", ""),
        ("docs/conf.py", "extensions = ['myst_parser']\n"),
        (
            "docs/index.md",
            "# Home\n\n![a](../a.png) [b](path:../docs/b.csv) [c](../c.txt) ![gone](../gone.png)\n\n\
             ```{include} ../d.rst\n```\n",
        ),
    ];
    let top = temp_tree("out_of_module", &files);

    // When
    let plan = plan(&top.join("docs"));

    // Then
    let outside = |name: &str| MigrationFinding::OutsideSourceRoot {
        path: top.join(name),
        label: None,
    };
    assert_eq!(
        plan.findings,
        [
            outside("a.png"),
            outside("c.txt"),
            outside("d.rst"),
            outside("docs/b.csv"),
            MigrationFinding::MissingFile {
                path: top.join("gone.png")
            },
        ]
    );
    let build = created(&plan, &top.join("docs"), "BUILD.bazel");
    for attribute in ["images", "downloads", "parse_data"] {
        assert!(!build.contains(attribute), "{build}");
    }
}

#[test]
fn test_files_above_a_package_are_declared_by_their_label() {
    // Given — each kind of file above, and an image back in the package, which a
    // file above shows
    let top = temp_tree(
        "above_package",
        &[
            ("MODULE.bazel", "module(name = \"m\")\n"),
            ("README.md", "![logo](docs/logo.png)\n"),
            ("assets/BUILD.bazel", ""),
            ("assets/a.png", ""),
            ("a.txt", "A\n"),
            ("b.txt", "B\n"),
            ("c.txt", "C\n"),
            ("docs/logo.png", ""),
            ("docs/conf.py", "extensions = ['myst_parser']\n"),
            (
                "docs/index.md",
                "# Home\n\n```{include} ../README.md\n:relative-images:\n```\n\n\
                 ```{literalinclude} ../c.txt\n```\n\n\
                 ![a](../assets/a.png) ![gone](../gone.png)\n\
                 [a](path:../a.txt) {download}`b <../b.txt>`\n",
            ),
        ],
    );

    // When
    let plan = plan(&top.join("docs"));

    // Then
    let build = created(&plan, &top.join("docs"), "BUILD.bazel");
    assert!(build.contains("images = [\"logo.png\"]"), "{build}");
    let named: Vec<String> = plan
        .findings
        .iter()
        .map(|finding| match finding {
            MigrationFinding::OutsideSourceRoot {
                label: Some(ExportedFile { package, name }),
                ..
            } => format!("//{package}:{name}"),
            MigrationFinding::MissingFile { path } => path.to_string_lossy().into_owned(),
            other => panic!("{other:?}"),
        })
        .collect();
    let gone = top.join("gone.png").to_string_lossy().into_owned();
    let expected = [
        "//:README.md",
        "//:c.txt",
        "//assets:a.png",
        &gone,
        "//:a.txt",
        "//:b.txt",
    ];
    assert_eq!(named, expected);
}
