//! The nodes rinx makes of Markdown, compared with docutils' nodes in
//! `MyST-Parser`'s own tests. `tests/myst/README.md` says where they are from.
//!
//! Compared are the kinds of the nodes, their order, their text and the
//! attributes rinx has, as a flat list. How deep a node nests, the ids and the
//! space around text are not: the unit tests of the lowering look at these.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::sync::LazyLock;

use rinx_ast::{Directive, Node};
use rinx_parser::{ParseCtx, ParserConfig, load_parser_config};
use serde_json::Value;

/// The cases of `docutil_syntax_elements.md` that differ, and why.
const DIFFERENT: &[(&str, &str)] = &[
    ("Image empty:", "reported, since no page can show it"),
    ("Footnotes [APPLY TRANSFORMS]:", "#708"),
    ("Footnotes nested blocks [APPLY TRANSFORMS]:", "#708"),
    (
        "Footnotes non-numeric manual label sorted with numeric label [APPLY TRANSFORMS]:",
        "#708",
    ),
    (
        "Front Matter Biblio:",
        "a field has its text as written, whose markup only an abstract or a \
         dedication on the page has",
    ),
    (
        "Front Matter Bad Yaml:",
        "shown as written, so that nothing is lost",
    ),
    ("Front Matter HTML Meta", "rinx writes no `<meta>` elements"),
];

/// Those of `syntax_extensions.md`.
const DIFFERENT_EXTENSIONS: &[(&str, &str)] = &[(
    "[alert-code-fence] --myst-enable-extensions=alert",
    "docutils alone colours code in the nodes, Sphinx on the page as rinx does",
)];

/// Those of `settings.md`.
const DIFFERENT_SETTINGS: &[(&str, &str)] = &[
    (
        "[attrs_image] --myst-enable-extensions=attrs_image",
        "it is what the documentation says to be superseded, not each page",
    ),
    (
        "[url_schemes_list] --myst-url-schemes=ab",
        "`http:c` then names a path, which the index looks for and reports",
    ),
    (
        "[fence_as_directive] --myst-fence-as-directive=unknown,admonition --myst-enable-extensions=attrs_block",
        "the unknown directive is shown as written, and the admonition is the same",
    ),
];

/// Those of `docutil_directives.md`.
const DIFFERENT_DOCUTILS_DIRECTIVES: &[(&str, &str)] = &[
    (
        "[class] (`docutils.parsers.rst.directives.misc.Class`):",
        "a class of Python, as in Sphinx, whose default domain has the name",
    ),
    (
        "[role] (`docutils.parsers.rst.directives.misc.Role`) + raw (`docutils.parsers.rst.roles.raw_role`):",
        "no role may be made of `raw`",
    ),
];

/// Those of `sphinx_directives.md`.
const DIFFERENT_SPHINX_DIRECTIVES: &[(&str, &str)] = &[
    (
        "table wrapped caption:",
        "joined by a line break, as in reStructuredText, not a space",
    ),
    (
        "table caption, then a separate paragraph (not a wrapped caption):",
        "reported by a diagnostic, not a node",
    ),
    (
        "cmdoption (`sphinx.domains.std.Cmdoption`):",
        "a description has other nodes",
    ),
];

/// The directives of these files rinx does not have in either format.
const UNKNOWN: &[&str] = &[
    "acks",
    "centered",
    "codeauthor",
    "compound",
    "container",
    "default-domain",
    "epigraph",
    "footer",
    "header",
    "highlights",
    "hlist",
    "line-block",
    "moduleauthor",
    "object",
    "only",
    "parsed-literal",
    "pull-quote",
    "raw",
    "restructuredtext-test-directive",
    "rst:directive",
    "sectionauthor",
    "sidebar",
    "sourcecode",
    "tabularcolumns",
    "target-notes",
    "title",
    "topic",
];

/// A configuration with the extensions of the files for them.
static EXTENDED: LazyLock<ParserConfig> = LazyLock::new(|| {
    let text = "[myst]\nenable_extensions = [\"alert\", \"amsmath\", \"attrs_block\", \"attrs_inline\", \"colon_fence\", \"deflist\", \"dollarmath\", \
                \"gfm_autolink\", \"html_admonition\", \"html_image\", \"linkify\", \
                \"replacements\", \"smartquotes\", \"strikethrough\", \"substitution\", \
                \"tasklist\"]\nstrikethrough_single_tilde = true\n";
    load_parser_config(text).expect("a valid configuration")
});

/// The attributes of docutils' nodes that are compared, where not empty. Not the
/// `level` of a rubric, which Sphinx does not show.
const ATTRIBUTES: [&str; 14] = [
    "refuri", "reftitle", "uri", "alt", "title", "start", "checked", "disabled", "width", "height",
    "align", "target", "rel", "enumtype",
];

/// The nodes whose classes are compared.
const WITH_CLASSES: [&str; 13] = [
    "paragraph",
    "block_quote",
    "enumerated_list",
    "inline",
    "literal",
    "reference",
    "image",
    "literal_block",
    "entry",
    "container",
    "bullet_list",
    "list_item",
    "definition_list",
];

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
    // Behind the nodes some files have what docutils reports.
    let nodes = tree.lines().skip(1);
    let nodes = nodes.filter(|line| !line.trim().is_empty() && !line.starts_with("<string>:"));
    for line in nodes {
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
        // rinx draws on a page alone what is only drawn there.
        if content.contains("type=\"WARNING\"") {
            skipped_at = Some(depth);
            continue;
        }
        if name == "field_list" {
            skipped_at = Some(depth);
            lines.extend(docutils_fields(tree));
            continue;
        }
        if matches!(name, "comment" | "pending") || content.contains("format=\"latex\"") {
            skipped_at = Some(depth);
        }
        // What carries the id of an equation, which has it itself on the page.
        if content.starts_with("<target ids=\"equation-") {
            continue;
        }
        if matches!(name, "tgroup" | "colspec") || content.contains("format=\"latex\"") {
            continue;
        }
        let mut shown = name.to_string();
        for key in ATTRIBUTES {
            push_attribute(&mut shown, key, attribute(content, key));
        }
        if WITH_CLASSES.contains(&name) {
            push_attribute(&mut shown, "classes", attribute(content, "classes"));
        }
        // Sphinx's code blocks have an attribute for what is a class in docutils.
        let language = attribute(content, "language").filter(|_| name == "literal_block");
        match language {
            Some("default" | "none") => shown.push_str(" classes=\"code\""),
            Some(language) => {
                let _ = write!(shown, " classes=\"code {language}\"");
            }
            None => {}
        }
        lines.push(format!("<{shown}>"));
    }
    lines
}

/// The fields of the one field list in docutils' `tree`, in the order of their
/// names, each in the form [`outline`] writes.
fn docutils_fields(tree: &str) -> Vec<String> {
    let list = tree.split("<field_list>\n").nth(1).unwrap_or_default();
    let indentation = |line: &str| line.len() - line.trim_start().len();
    let depth = list.lines().next().map_or(0, indentation);
    let list: Vec<&str> = list
        .lines()
        .take_while(|line| line.trim().is_empty() || indentation(line) >= depth)
        .collect();
    let list = list.join("\n");
    let mut fields: Vec<String> = list
        .split("<field_name>")
        .skip(1)
        .map(|field| {
            let mut texts = field.lines().map(str::trim);
            let mut texts = texts.by_ref().filter(|line| !line.starts_with('<'));
            let name = texts.by_ref().find(|line| !line.is_empty());
            let text = texts.collect::<Vec<_>>().join(" ");
            shown_field(name.unwrap_or_default(), &text)
        })
        .collect();
    fields.sort();
    fields
}

/// How a metadata field is written in an outline.
fn shown_field(name: &str, text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    format!("field {name}: {}", words.join(" "))
}

/// The value of the attribute `key` in the tag `tag`.
fn attribute<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let (_, value) = tag.split_once(&format!(" {key}=\""))?;
    value.split('"').next()
}

/// The strings of the list `value`, in one.
fn strings(value: &Value) -> String {
    let strings = value.as_array().into_iter().flatten();
    let strings: Vec<_> = strings.filter_map(Value::as_str).collect();
    strings.join(" ")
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

    /// Opens the node `name` with the classes in `fields`.
    fn classified(&mut self, name: &str, fields: &Value) {
        let classes = strings(&fields["classes"]);
        self.open(name, &[("classes", Some(&classes))]);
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
                self.classified("paragraph", fields);
                self.inlines(&fields["content"]);
            }
            "BulletList" => {
                let items = fields["items"].as_array();
                let holds_tasks = items.is_some_and(|items| {
                    let mut items = items.iter();
                    items.any(|item| item["checkbox"].is_object())
                });
                let class = holds_tasks.then_some("contains-task-list");
                let classes = strings(&fields["classes"]);
                self.open("bullet_list", &[("classes", class.or(Some(&classes)))]);
                self.items(&fields["items"]);
            }
            "DefinitionList" => {
                let classes = strings(&fields["classes"]);
                self.open("definition_list", &[("classes", Some(&classes))]);
                for item in fields["items"].as_array().into_iter().flatten() {
                    self.open("definition_list_item", &[]);
                    self.open("term", &[]);
                    self.inlines(&item["term"]);
                    let further = item["further_definitions"].as_array();
                    for definition in [&item["definition"]]
                        .into_iter()
                        .chain(further.into_iter().flatten())
                    {
                        self.open("definition", &[]);
                        self.blocks(definition);
                    }
                }
            }
            "EnumeratedList" => {
                let start = fields["start"]["ordinal"].to_string();
                let start = Some(start.as_str()).filter(|start| *start != "1");
                let enumtype = fields["start"]["sequence"].as_str().map(str::to_lowercase);
                let classes = strings(&fields["classes"]);
                let attributes = [
                    ("start", start),
                    ("enumtype", enumtype.as_deref()),
                    ("classes", Some(classes.as_str())),
                ];
                self.open("enumerated_list", &attributes);
                self.items(&fields["items"]);
            }
            "BlockQuote" => {
                self.classified("block_quote", fields);
                self.blocks(&fields["content"]);
                self.title("attribution", &fields["attribution"]);
            }
            "Table" => {
                self.open("table", &[]);
                self.rows("thead", &fields["header_rows"]);
                self.rows("tbody", &fields["body_rows"]);
            }
            "Transition" => self.open("transition", &[]),
            "Comment" => self.open("comment", &[]),
            "Target" => self.open("target", &[]),
            "Directive" => self.directive(&fields["directive"]),
            _ => self.open(kind, &[]),
        }
    }

    fn items(&mut self, items: &Value) {
        for item in items.as_array().into_iter().flatten() {
            let checkbox = &item["checkbox"];
            let class = checkbox.is_object().then_some("task-list-item");
            self.open("list_item", &[("classes", class)]);
            let start = self.lines.len();
            self.blocks(&item["nodes"]);
            if checkbox.is_object() {
                let checked = checkbox["is_checked"] == true;
                let checked = if checked { " checked=\"checked\"" } else { "" };
                let input = format!("<input{checked} disabled=\"disabled\">");
                // In the paragraph that starts it.
                let at = start + 1;
                self.lines.splice(at..at, ["<raw>".to_string(), input]);
            }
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
                    // The language of the page, which the fixtures do not set.
                    None if language == "None" || language == "Inherit" => "code".to_string(),
                    None => format!("code ({language})"),
                };
                self.open("literal_block", &[("classes", Some(&class))]);
                self.text(fields["content"].as_str().unwrap_or_default());
            }
            "Rubric" => {
                self.open("rubric", &[]);
                self.inlines(&fields["title"]);
            }
            "Admonition" => {
                self.open(fields["kind"].as_str().unwrap_or_default(), &[]);
                self.title("title", &fields["title"]);
                self.blocks(&fields["body"]);
            }
            "Container" => {
                let class = fields["classes"][0].as_str();
                self.open("container", &[("classes", class)]);
                self.blocks(&fields["body"]);
            }
            "SeeAlso" => {
                self.open("seealso", &[]);
                self.blocks(&fields["body"]);
            }
            "VersionChange" => {
                self.open("versionmodified", &[]);
                self.open("paragraph", &[]);
                let (label, class) = match fields["kind"].as_str() {
                    Some("added") => ("Added in", "versionmodified added"),
                    Some("changed") => ("Changed in", "versionmodified changed"),
                    _ => ("Deprecated since", "versionmodified deprecated"),
                };
                self.open("inline", &[("classes", Some(class))]);
                let version = fields["version"].as_str().unwrap_or_default();
                self.lines.push(format!("{label} version {version}."));
                self.blocks(&fields["body"]);
            }
            "Image" => self.image(fields),
            "Figure" => {
                self.open("figure", &[]);
                self.image(&fields["image"]);
                self.title("caption", &fields["caption"]);
                if fields["legend"].as_array().is_some_and(|it| !it.is_empty()) {
                    self.open("legend", &[]);
                    self.blocks(&fields["legend"]);
                }
            }
            "Table" => {
                let align = fields["align"].as_str().map(str::to_lowercase);
                self.open("table", &[("align", align.as_deref())]);
                self.title("title", &fields["title"]);
                self.rows("thead", &fields["header_rows"]);
                self.rows("tbody", &fields["body_rows"]);
            }
            "DataTable" => {
                self.open("table", &[]);
                self.title("title", &fields["title"]);
                self.rows("tbody", &fields["rows"]);
            }
            "Glossary" => self.glossary(&fields["entries"]),
            "Contents" => {
                self.open("topic", &[]);
                self.title("title", &fields["title"]);
                self.open("pending", &[]);
            }
            "Sectnum" => self.open("pending", &[]),
            "Highlight" => self.open("highlightlang", &[]),
            "Math" => {
                self.open("math_block", &[]);
                for part in fields["parts"].as_array().into_iter().flatten() {
                    self.text(part.as_str().unwrap_or_default());
                }
            }
            "Index" => {
                self.open("index", &[]);
                self.open("target", &[]);
            }
            "Toctree" => {
                self.open("compound", &[]);
                self.open("toctree", &[]);
            }
            _ => self.open(kind, &[]),
        }
    }

    /// The node `name` of `title`, if there is one.
    fn title(&mut self, name: &str, title: &Value) {
        if !title.is_null() {
            self.open(name, &[]);
            self.inlines(title);
        }
    }

    fn image(&mut self, image: &Value) {
        let (_, uri) = variant(&image["uri"]);
        let align = image["align"].as_str().map(str::to_lowercase);
        let size = |key: &str| match variant(&image[key]) {
            ("Length", length) => length.as_str(),
            ("Percentage", percentage) => percentage.as_str(),
            (text, _) => Some(text),
        };
        let classes = strings(&image["classes"]);
        let attributes = [
            ("uri", uri.as_str()),
            ("alt", image["alt"].as_str()),
            ("title", image["title"].as_str()),
            ("width", size("width")),
            ("height", size("height")),
            ("align", align.as_deref()),
            ("classes", Some(&classes)),
        ];
        self.open("image", &attributes);
    }

    fn glossary(&mut self, entries: &Value) {
        self.open("glossary", &[]);
        self.open("definition_list", &[("classes", Some("glossary"))]);
        for entry in entries.as_array().into_iter().flatten() {
            self.open("definition_list_item", &[]);
            for term in entry["terms"].as_array().into_iter().flatten() {
                self.open("term", &[]);
                self.inlines(&term["text"]);
                self.open("index", &[]);
            }
            self.open("definition", &[]);
            self.blocks(&entry["definition"]);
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
                "Strikethrough" => {
                    self.lines.extend(["<raw>", "<s>"].map(String::from));
                    self.inlines(fields);
                    self.lines.extend(["<raw>", "</s>"].map(String::from));
                }
                "Emphasis" | "Strong" => {
                    self.open(&kind.to_lowercase(), &[]);
                    self.inlines(fields);
                }
                "Hyperlink" => {
                    let (_, target) = variant(&fields["target"]);
                    let own = &target["attributes"];
                    let classes = strings(&own["classes"]);
                    let attributes = [
                        ("refuri", target["uri"].as_str()),
                        ("reftitle", target["title"].as_str()),
                        ("target", own["target"].as_str()),
                        ("rel", own["rel"].as_str()),
                        ("classes", Some(classes.as_str())),
                    ];
                    let embedded = &fields["target"]["Embedded"]["destination"]["Uri"];
                    if embedded.is_string() {
                        let refuri = [("refuri", embedded.as_str())];
                        self.open("reference", &refuri);
                        self.inlines(&fields["text"]);
                        self.open("target", &refuri);
                        continue;
                    }
                    self.open("reference", &attributes);
                    self.inlines(&fields["text"]);
                }
                // What it leads to is looked up when the page is rendered.
                "MarkdownLink" => {
                    let classes = strings(&fields["classes"]);
                    let title = fields["title"].as_str();
                    self.open(
                        "reference",
                        &[("reftitle", title), ("classes", Some(&classes))],
                    );
                    self.inlines(&fields["text"]);
                }
                "InlineImage" => self.image(fields),
                "Math" => {
                    self.open("math", &[]);
                    self.text(fields["latex"].as_str().unwrap_or_default());
                }
                "Span" => {
                    let classes = strings(&fields["classes"]);
                    self.open("inline", &[("classes", Some(&classes))]);
                    self.inlines(&fields["content"]);
                }
                // An id, which docutils has on the node behind it.
                "InternalTarget" if fields["text"] == "" => {}
                "Code" => {
                    let classes = format!("{} code", strings(&fields["classes"]));
                    self.open("literal", &[("classes", Some(classes.trim()))]);
                    self.text(fields["text"].as_str().unwrap_or_default());
                }
                "Script" => {
                    self.open(
                        &fields["position"]
                            .as_str()
                            .unwrap_or_default()
                            .to_lowercase(),
                        &[],
                    );
                    self.text(fields["text"].as_str().unwrap_or_default());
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

/// The nodes rinx makes of the Markdown `text` with `config`.
fn outline(text: &str, config: &ParserConfig) -> Vec<String> {
    let ctx = ParseCtx::default().with_parser_config(config);
    let parsed = rinx_parser::parse("index.md", text, &ctx);
    let document = serde_json::to_value(&parsed.document).expect("the document serializes");
    let mut outline = Outline::default();
    let fields = document["metadata"].as_object().into_iter().flatten();
    outline
        .lines
        .extend(fields.map(|(name, text)| shown_field(name, text.as_str().unwrap_or_default())));
    outline.blocks(&document["nodes"]);
    outline.lines
}

/// The name of the first directive in the Markdown `text` rinx does not know.
fn unknown_directive(text: &str) -> Option<String> {
    let parsed = rinx_parser::parse("index.md", text, &ParseCtx::default());
    let mut name = None;
    rinx_ast::walk_nodes(&parsed.document.nodes, &mut |node| {
        if let Node::Directive {
            directive: Directive::Unknown { name: unknown, .. },
            ..
        } = node
        {
            name.get_or_insert_with(|| unknown.clone());
        }
    });
    name
}

/// Checks that the cases of `file` differ that `different` lists, and no other.
fn assert_same_nodes_but(file: &str, different: &[(&str, &str)]) {
    assert_same_nodes_with(ParserConfig::empty_ref(), file, different);
}

/// [`assert_same_nodes_but`] with `config`.
fn assert_same_nodes_with(config: &ParserConfig, file: &str, different: &[(&str, &str)]) {
    let mut unexpected = String::new();
    let mut seen = Vec::new();
    for (title, text, tree) in cases(file) {
        seen.push(title);
        // MyST-Parser does not test these.
        if title.starts_with("SKIP") || unknown_directive(text).is_some() {
            continue;
        }
        let (expected, mut made) = (docutils_outline(tree), outline(text, config));
        if !tree.contains("<target") {
            // The id of an attribute, which docutils has on the node below.
            made.retain(|line| line != "<target>");
        }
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
fn test_the_nodes_of_the_extensions_are_those_of_myst_parser() {
    // Given / When / Then
    assert_same_nodes_with(&EXTENDED, include_str!("myst/amsmath.md"), &[]);
    assert_same_nodes_with(&EXTENDED, include_str!("myst/containers.md"), &[]);
    assert_same_nodes_with(&EXTENDED, include_str!("myst/attributes.md"), &[]);
    assert_same_nodes_with(&EXTENDED, include_str!("myst/definition_lists.md"), &[]);
    assert_same_nodes_with(&EXTENDED, include_str!("myst/dollarmath.md"), &[]);
    assert_same_nodes_with(
        &EXTENDED,
        include_str!("myst/syntax_extensions.md"),
        DIFFERENT_EXTENSIONS,
    );
}

/// The dictionary `written`, in quotation marks, as TOML has it.
fn inline_table(written: &str) -> String {
    let table = written.trim_matches('"');
    table.replace("':", "' =").replace("null", "{}")
}

/// The configuration that the title of a case in `settings.md` asks for, as
/// the options of MyST-Parser's own command have it.
fn configuration_of(title: &str) -> ParserConfig {
    let options = title.split(" --myst-").skip(1);
    let settings = options.map(|option| {
        let (name, value) = option.split_once('=').expect("a value");
        let name = name.replace('-', "_");
        let names = value.split(',').collect::<Vec<_>>();
        match name.as_str() {
            "enable_extensions" | "fence_as_directive" => format!(
                "{name} = {names:?}
"
            ),
            "url_schemes" if value.contains('{') => format!("{name} = {}\n", inline_table(value)),
            "url_schemes" => format!("{name} = {names:?}\n"),
            _ => format!(
                "{name} = {}
",
                value.trim_matches('"')
            ),
        }
    });
    let text = format!(
        "[myst]
{}",
        settings.collect::<String>()
    );
    load_parser_config(&text).expect("a valid configuration")
}

#[test]
fn test_the_nodes_with_a_setting_are_those_of_myst_parser() {
    // Given
    let file = include_str!("myst/settings.md");

    for (title, text, tree) in cases(file) {
        let case = format!(
            "{title}
.
{text}
.
{tree}
.
"
        );
        let different: Vec<_> = DIFFERENT_SETTINGS
            .iter()
            .copied()
            .filter(|(listed, _)| *listed == title)
            .collect();

        // When / Then
        assert_same_nodes_with(&configuration_of(title), &case, &different);
    }
}

#[test]
fn test_the_nodes_of_tables_are_those_of_myst_parser() {
    // Given / When / Then
    assert_same_nodes_but(include_str!("myst/tables.md"), &[]);
}

#[test]
fn test_the_nodes_of_directives_are_those_of_myst_parser() {
    // Given / When / Then
    assert_same_nodes_but(
        include_str!("myst/docutil_directives.md"),
        DIFFERENT_DOCUTILS_DIRECTIVES,
    );
    assert_same_nodes_but(
        include_str!("myst/sphinx_directives.md"),
        DIFFERENT_SPHINX_DIRECTIVES,
    );
    assert_same_nodes_but(include_str!("myst/eval_rst.md"), &[]);
}

#[test]
fn test_the_unknown_directives_are_those_rinx_does_not_have() {
    // Given
    let files = [
        include_str!("myst/docutil_directives.md"),
        include_str!("myst/sphinx_directives.md"),
    ];

    // When
    let unknown: BTreeSet<String> = files
        .iter()
        .flat_map(|file| cases(file))
        .filter(|(title, ..)| !title.starts_with("SKIP"))
        .filter_map(|(_, text, _)| unknown_directive(text))
        .collect();

    // Then
    assert!(unknown.iter().eq(UNKNOWN), "{unknown:?}");
}

#[test]
fn test_docutils_fields_are_sorted_and_have_their_text() {
    // Given
    let tree = "<document>\n    <field_list>\n        <field>\n            <field_name>\n                b\n            <field_body>\n                <paragraph>\n                    c\n                    <literal>\n                        d\n        <field>\n            <field_name>\n                a\n            <field_body>\n    <paragraph>\n        e\n";

    // When / Then
    assert_eq!(
        docutils_outline(tree),
        ["field a: ", "field b: c d", "<paragraph>", "e"]
    );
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
