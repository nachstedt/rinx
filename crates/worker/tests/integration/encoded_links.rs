//! Links to files whose names hold what a URL gives a meaning: every link of a
//! whole site is followed as a browser does, from the page to the file.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use percent_encoding::percent_decode_str;

const TEMPLATE: &str = include_str!("../../../../templates/default.html");

const SCHEMA: &str = "\
[[entity_type]]
name = \"req\"
label = \"Requirement\"
argument = { fields = [\"title\"] }

[[entity_type.attribute]]
name = \"title\"
type = \"string\"

[[entity_type.relation]]
name = \"links\"
";

const INDEX: &str = "\
Home
====

.. toctree::
   :maxdepth: 2

   /fo#o 1%/a#b 50% c?
   /fo#o 1%/m&'d+ü

.. req:: First
   :id: REQ_001
   :links: REQ_002

.. entity-table::

.. entity-flow::
";

const RST: &str = "\
.. _lab:

Odd
===

:ref:`lab` :ref:`genindex` :doc:`/index` :any:`REQ_001` :download:`d#1 %41.txt`
:ref:`Markdown <sec>` :any:`odd.mod`

.. image:: p#1%41?.svg

.. button-ref:: sec

.. index:: something

.. py:module:: odd.mod

.. req:: Second
   :id: REQ_002
   :links: REQ_001
";

const MARKDOWN: &str = "\
# Markdown

(sec)=
## Section

[](<m&'d+ü.md>) [](#lab) [](../index.rst) [](#sec) {ref}`lab`
{download}`d#1 %41.txt` [](<path:e é'.txt>) ![](<p#1%41?.svg>)
";

/// The documents, as the paths of their sources.
const DOCUMENTS: [(&str, &str); 3] = [
    ("index.rst", INDEX),
    ("fo#o 1%/a#b 50% c?.rst", RST),
    ("fo#o 1%/m&'d+ü.md", MARKDOWN),
];

/// The files the documents name.
const DOWNLOADS: [&str; 2] = ["fo#o 1%/d#1 %41.txt", "fo#o 1%/e é'.txt"];
const IMAGE: &str = "fo#o 1%/p#1%41?.svg";

/// A folder holding a project, and in `site` what the build makes of it.
struct Site(PathBuf);

impl Site {
    /// Builds the documents as `rinx_site` does, for the test called `name`.
    fn built(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("rinx_encoded_links_{name}"));
        let _ = fs::remove_dir_all(&root);
        let site = Self(root);
        for (path, text) in DOCUMENTS {
            site.write(path, text);
        }
        site.write("entities.toml", SCHEMA);
        site.write("rinx.toml", "project = \"Odd\"\n");
        site.write("page.html", TEMPLATE);
        for path in [
            &format!("_downloads/{}", DOWNLOADS[0]),
            &format!("_downloads/{}", DOWNLOADS[1]),
            &format!("_images/{IMAGE}"),
            "default.css",
            "search.js",
        ] {
            site.write(&format!("site/{path}"), "");
        }
        site.build();
        site
    }

    fn build(&self) {
        let asts = DOCUMENTS.map(|(path, _)| format!("{path}.ast"));
        for ((path, _), ast) in DOCUMENTS.iter().zip(&asts) {
            self.rinx(
                "parse --diagrams --entity-schema entities.toml",
                &["--input", path, "--output", ast],
            );
        }
        let inputs: Vec<&str> = asts.iter().map(String::as_str).collect();
        self.rinx(
            "index --output p.index --entity-schema entities.toml --search \
             --domain-index py-modindex",
            &[
                &[
                    "--download",
                    DOWNLOADS[0],
                    "--download",
                    DOWNLOADS[1],
                    "--inputs",
                ],
                inputs.as_slice(),
            ]
            .concat(),
        );
        for page in ["genindex", "modindex", "search_page"] {
            let file = match page {
                "genindex" => "genindex.html",
                "modindex" => "py-modindex.html",
                _ => "search.html",
            };
            self.rinx(
                &format!("{page} --index p.index --config rinx.toml --template page.html"),
                &["--output", &format!("site/{file}")],
            );
        }
        self.rinx(
            "inventory --index p.index --config rinx.toml --output site/objects.inv",
            &[],
        );
        for ((path, _), ast) in DOCUMENTS.iter().zip(&asts) {
            let name = rinx_ast::SourceFormat::docname(path);
            let page = format!("site/{name}.html");
            self.write(&page, "");
            self.rinx(
                "render --index p.index --config rinx.toml --template page.html --search \
                 --entity-schema entities.toml --diagram-outdir site/diagrams --strict-links",
                &["--input", ast, "--doc-path", name, "--output", &page],
            );
        }
    }

    fn write(&self, path: &str, text: &str) {
        let target = self.0.join(path);
        fs::create_dir_all(target.parent().expect("a parent")).expect("create a directory");
        fs::write(target, text).expect("write a file");
    }

    /// Runs `rinx` with the words of `command` and then `arguments`.
    fn rinx(&self, command: &str, arguments: &[&str]) {
        let output = Command::new(env!("CARGO_BIN_EXE_rinx"))
            .current_dir(&self.0)
            .args(command.split_whitespace())
            .args(arguments)
            .output()
            .expect("run rinx");
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{command}: {said}");
    }

    /// The text of the page at `path` in the site.
    fn page(&self, path: &str) -> String {
        fs::read_to_string(self.0.join("site").join(path)).expect("a page")
    }

    /// Whether a browser showing the page at `page` finds what `href` leads
    /// to: the file, and in it the anchor.
    fn leads_somewhere(&self, page: &str, href: &str) -> bool {
        let (path, fragment) = href.split_once('#').unwrap_or((href, ""));
        let path = path.split('?').next().unwrap_or_default();
        let decoded = |text| percent_decode_str(text).decode_utf8().expect("UTF-8");
        let target = if path.is_empty() {
            page.to_string()
        } else {
            let folder = Path::new(page).parent().expect("a folder");
            resolved(&folder.join(&*decoded(path)))
        };
        if target.starts_with("_images/") && target != format!("_images/{IMAGE}") {
            // A diagram, which another action compiles.
            return !target.contains(['#', '%']);
        }
        fs::read_to_string(self.0.join("site").join(&target)).is_ok_and(|text| {
            fragment.is_empty() || text.contains(&format!("id=\"{}\"", decoded(fragment)))
        })
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `path` without its `..` components.
fn resolved(path: &Path) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for component in path.components() {
        match component {
            Component::ParentDir => drop(parts.pop().expect("a place in the site")),
            component => parts.push(component.as_os_str().to_str().expect("UTF-8")),
        }
    }
    parts.join("/")
}

/// The addresses in `page`, unescaped, of every attribute that holds one.
fn addresses(page: &str) -> Vec<String> {
    ["href=\"", "src=\"", "data-page=\"", "data-root=\""]
        .iter()
        .flat_map(|attribute| page.split(attribute).skip(1))
        .map(|rest| rest.split('"').next().unwrap_or_default())
        .map(|address| address.replace("&amp;", "&").replace("&#x27;", "'"))
        .filter(|address| !address.ends_with("../") && address != "./")
        .collect()
}

#[test]
fn test_every_link_of_a_site_with_odd_file_names_leads_somewhere() {
    // Given
    let site = Site::built("followed");
    let odd = "fo#o 1%/a#b 50% c?.html";
    let pages = [
        "index.html",
        odd,
        "fo#o 1%/m&'d+ü.html",
        "genindex.html",
        "py-modindex.html",
        "search.html",
    ];

    for page in pages {
        // When
        let addresses = addresses(&site.page(page));

        // Then
        let broken: Vec<_> = addresses
            .iter()
            .filter(|address| !site.leads_somewhere(page, address))
            .collect();
        assert!(broken.is_empty(), "on {page}: {broken:#?}");
        let to_odd = addresses
            .iter()
            .filter(|address| address.contains("a%23b%2050%25%20c%3F.html"));
        assert!(to_odd.count() > 0, "{page} links no odd name");
    }
}

#[test]
fn test_diagrams_and_the_inventory_encode_file_names() {
    // Given
    let site = Site::built("spelled");

    // When
    let diagrams: String = fs::read_dir(site.0.join("site/diagrams"))
        .expect("the diagrams")
        .map(|file| fs::read_to_string(file.expect("a file").path()).expect("a diagram"))
        .collect();
    let inventory = fs::read(site.0.join("site/objects.inv")).expect("the inventory");
    let inventory = rinx_inventory::read_inventory(&inventory).expect("an inventory");

    // Then — as Sphinx 9.0.4 spells them
    assert!(
        diagrams.contains("[[fo%23o%201%25/a%23b%2050%25%20c%3F.html#entity-REQ_002]]"),
        "{diagrams}"
    );
    let uris: Vec<&str> = inventory
        .inventory
        .entries
        .iter()
        .filter(|entry| entry.entry_type.as_str() == "std:doc")
        .map(|entry| entry.uri.as_str())
        .collect();
    assert_eq!(
        uris,
        [
            "fo%23o%201%25/a%23b%2050%25%20c%3F.html",
            "fo%23o%201%25/m%26%27d%2B%C3%BC.html",
            "index.html"
        ]
    );
}
