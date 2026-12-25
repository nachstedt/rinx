//! The nodes rinx makes of Markdown, compared with docutils' nodes in
//! `MyST-Parser`'s own tests. `tests/myst/README.md` says where they are from.
//!
//! Compared are the kinds of the nodes, their order, their text and the
//! attributes rinx has, as a flat list. How deep a node nests, the ids and the
//! space around text are not: the unit tests of the lowering look at these.

use std::fmt::Write as _;

use rinx_parser::ParseCtx;
use serde_json::Value;

/// The cases of `docutil_syntax_elements.md` that differ, and why.
const DIFFERENT: &[(&str, &str)] = &[
    (
        "Fenced Code no language:",
        "the language is that of the page, as Sphinx takes it",
    ),
    (
        "Fenced Code no language with trailing whitespace:",
        "the language is that of the page, as Sphinx takes it",
    ),
    ("Image empty:", "reported, since no page can show it"),
    ("Sphinx Role containing backtick:", "step 11"),
    ("Target:", "step 12"),
    ("Target with whitespace:", "step 12"),
    ("Block Quotes:", "step 10"),
    ("Link Definition in directive:", "step 10"),
    ("Link Definition in nested directives:", "step 10"),
    ("Footnotes [APPLY TRANSFORMS]:", "#708"),
    ("Footnotes nested blocks [APPLY TRANSFORMS]:", "#708"),
    (
        "Footnotes non-numeric manual label sorted with numeric label [APPLY TRANSFORMS]:",
        "#708",
    ),
    ("Front Matter:", "step 11"),
    ("Front Matter Biblio:", "step 11"),
    ("Front Matter Bad Yaml:", "step 11"),
    ("Front Matter HTML Meta", "step 11"),
    ("Full Test:", "front matter and a target: steps 11 and 12"),
];

/// Those of `tables.md`.
const DIFFERENT_TABLES: &[(&str, &str)] = &[("Nested syntax:", "a role: step 11")];

/// The attributes of docutils' nodes that are compared, where not empty. Not the
/// `level` of a rubric, which Sphinx does not show.
const ATTRIBUTES: [&str; 6] = ["refuri", "reftitle", "uri", "alt", "title", "start"];

/// The title, text and nodes of each case in `file`.
fn cases(file: &str) -> Vec<(&str, &str, &str)> {
    let parts: Vec<_> = file.trim_end().split("\n.\n").collect();
    let parts = parts.iter().map(|part| part.trim_end_matches("\n."));
    let parts: Vec<_> = parts.collect();
    let (cases, _) = parts.as_chunks::<3>();
    cases
        .iter()
        .map(|[title, text, tree]| (title.trim(), *text, *tree))
        .collect()
}

/// docutils' `tree` in the form [`outline`] writes: without the attributes rinx
/// has no counterpart for, nor the text of a comment or what is for `LaTeX`.
fn docutils_outline(tree: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut skipped_at = None;
    for line in tree.lines().skip(1).filter(|line| !line.trim().is_empty()) {
        let content = line.trim_start();
        let depth = line.len() - content.len();
        if skipped_at.is_some_and(|skipped| depth > skipped) {
            continue;
        }
        skipped_at = None;
        let name = content.strip_prefix('<').map(|rest| {
            let end = rest.find([' ', '>']).unwrap_or(rest.len());
            &rest[..end]
        });
        let Some(name) = name else {
            lines.push(content.trim_end().to_string());
            continue;
        };
        if name == "comment" || content.contains("format=\"latex\"") {
            skipped_at = Some(depth);
        }
        if matches!(name, "tgroup" | "colspec") || content.contains("format=\"latex\"") {
            continue;
        }
        let mut shown = name.to_string();
        for key in ATTRIBUTES {
            push_attribute(&mut shown, key, attribute(content, key));
        }
        if matches!(name, "literal_block" | "entry") {
            push_attribute(&mut shown, "classes", attribute(content, "classes"));
        }
        lines.push(format!("<{shown}>"));
    }
    lines
}

/// The value of the attribute `key` in the tag `tag`.
fn attribute<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let (_, value) = tag.split_once(&format!(" {key}=\""))?;
    value.split('"').next()
}

/// Adds the attribute `key` to the tag `shown`, unless it is empty.
fn push_attribute(shown: &mut String, key: &str, value: Option<&str>) {
    if let Some(value) = value.filter(|value| !value.is_empty()) {
        let _ = write!(shown, " {key}=\"{value}\"");
    }
}

/// Writes nodes as docutils names them, one in a line.
#[derive(Default)]
struct Outline {
    lines: Vec<String>,
}

impl Outline {
    fn open(&mut self, name: &str, attributes: &[(&str, Option<&str>)]) {
        let mut shown = name.to_string();
        for (key, value) in attributes {
            push_attribute(&mut shown, key, *value);
        }
        self.lines.push(format!("<{shown}>"));
    }

    fn text(&mut self, text: &str) {
        let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
        self.lines.extend(lines.map(str::to_string));
    }

    fn blocks(&mut self, nodes: &Value) {
        for node in nodes.as_array().into_iter().flatten() {
            self.block(node);
        }
    }

    fn block(&mut self, node: &Value) {
        let (kind, fields) = variant(node);
        match kind {
            "Heading" => {
                self.open("section", &[]);
                self.open("title", &[]);
                self.inlines(&fields["text"]);
            }
            "Paragraph" => {
                self.open("paragraph", &[]);
                self.inlines(&fields["content"]);
            }
            "BulletList" => {
                self.open("bullet_list", &[]);
                self.items(&fields["items"]);
            }
            "EnumeratedList" => {
                let start = fields["start"]["ordinal"].to_string();
                let start = Some(start.as_str()).filter(|start| *start != "1");
                self.open("enumerated_list", &[("start", start)]);
                self.items(&fields["items"]);
            }
            "BlockQuote" => {
                self.open("block_quote", &[]);
                self.blocks(&fields["content"]);
            }
            "Table" => {
                self.open("table", &[]);
                self.rows("thead", &fields["header_rows"]);
                self.rows("tbody", &fields["body_rows"]);
            }
            "Transition" => self.open("transition", &[]),
            "Comment" => self.open("comment", &[]),
            "Directive" => self.directive(&fields["directive"]),
            _ => self.open(kind, &[]),
        }
    }

    fn items(&mut self, items: &Value) {
        for item in items.as_array().into_iter().flatten() {
            self.open("list_item", &[]);
            self.blocks(&item["nodes"]);
        }
    }

    fn rows(&mut self, part: &str, rows: &Value) {
        let rows = rows.as_array().map_or(&[][..], Vec::as_slice);
        if rows.is_empty() {
            return;
        }
        self.open(part, &[]);
        for row in rows {
            self.open("row", &[]);
            for cell in row["cells"].as_array().into_iter().flatten() {
                let align = cell["align"].as_str().map(str::to_lowercase);
                let class = align.map(|align| format!("text-{align}"));
                self.open("entry", &[("classes", class.as_deref())]);
                self.blocks(&cell["content"]);
            }
        }
    }

    fn directive(&mut self, directive: &Value) {
        let (kind, fields) = variant(directive);
        match kind {
            "CodeBlock" => {
                let language = &fields["language"];
                let class = match language["Named"].as_str() {
                    Some(name) => format!("code {name}"),
                    None if language == "None" => "code".to_string(),
                    None => format!("code ({language})"),
                };
                self.open("literal_block", &[("classes", Some(&class))]);
                self.text(fields["content"].as_str().unwrap_or_default());
            }
            "Rubric" => {
                self.open("rubric", &[]);
                self.inlines(&fields["title"]);
            }
            _ => self.open(kind, &[]),
        }
    }

    fn inlines(&mut self, inlines: &Value) {
        // How the `.ast` has the content of a container that is one text.
        self.text(inlines.as_str().unwrap_or_default());
        for inline in inlines.as_array().into_iter().flatten() {
            let (kind, fields) = variant(inline);
            let text = fields.as_str().unwrap_or_default();
            match kind {
                "Text" => self.text(text),
                // MyST-Parser's is raw HTML.
                "LineBreak" => self.lines.extend(["<raw>", "<br>"].map(String::from)),
                "Literal" => {
                    self.open("literal", &[]);
                    self.text(text);
                }
                "Emphasis" | "Strong" => {
                    self.open(&kind.to_lowercase(), &[]);
                    self.inlines(fields);
                }
                "Hyperlink" => {
                    let target = &fields["target"]["Uri"];
                    let attributes = [
                        ("refuri", target["uri"].as_str()),
                        ("reftitle", target["title"].as_str()),
                    ];
                    self.open("reference", &attributes);
                    self.inlines(&fields["text"]);
                }
                "InlineImage" => {
                    let (_, uri) = variant(&fields["uri"]);
                    let attributes = [
                        ("uri", uri.as_str()),
                        ("alt", fields["alt"].as_str()),
                        ("title", fields["title"].as_str()),
                    ];
                    self.open("image", &attributes);
                }
                _ => self.open(kind, &[]),
            }
        }
    }
}

/// The name and the fields of a serialized enum's variant.
fn variant(value: &Value) -> (&str, &Value) {
    match value.as_object().and_then(|object| object.iter().next()) {
        Some((name, fields)) => (name, fields),
        None => (value.as_str().unwrap_or_default(), &Value::Null),
    }
}

/// The nodes rinx makes of the Markdown `text`.
fn outline(text: &str) -> Vec<String> {
    let parsed = rinx_parser::parse("index.md", text, &ParseCtx::default());
    let document = serde_json::to_value(&parsed.document).expect("the document serializes");
    let mut outline = Outline::default();
    outline.blocks(&document["nodes"]);
    outline.lines
}

/// Checks that the cases of `file` differ that `different` lists, and no other.
fn assert_same_nodes_but(file: &str, different: &[(&str, &str)]) {
    let mut unexpected = String::new();
    let mut seen = Vec::new();
    for (title, text, tree) in cases(file) {
        seen.push(title);
        let (expected, made) = (docutils_outline(tree), outline(text));
        let listed = different.iter().any(|(listed, _)| *listed == title);
        if (expected != made) != listed {
            let _ = writeln!(
                unexpected,
                "{title} (listed: {listed})\n{expected:#?}\n{made:#?}"
            );
        }
    }
    assert!(unexpected.is_empty(), "{unexpected}");
    for (title, _) in different {
        assert!(seen.contains(title), "no case is called {title}");
    }
}

#[test]
fn test_the_nodes_of_the_syntax_are_those_of_myst_parser() {
    // Given / When / Then
    assert_same_nodes_but(include_str!("myst/docutil_syntax_elements.md"), DIFFERENT);
}

#[test]
fn test_the_nodes_of_tables_are_those_of_myst_parser() {
    // Given / When / Then
    assert_same_nodes_but(include_str!("myst/tables.md"), DIFFERENT_TABLES);
}

#[test]
fn test_docutils_outline_keeps_what_rinx_has() {
    // Given
    let tree = "<document source=\"notset\">\n    <section ids=\"a\" names=\"a\">\n        <comment x=\"y\">\n            hidden\n        <reference refuri=\"b\" reftitle=\"\">\n            c \n";

    // When / Then
    assert_eq!(
        docutils_outline(tree),
        ["<section>", "<comment>", "<reference refuri=\"b\">", "c"]
    );
}
