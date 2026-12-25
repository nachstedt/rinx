//! The roles of `MyST-Parser`'s own tests, compared with docutils' nodes there:
//! what each leads to and shows. `tests/myst/README.md` says where they are
//! from.

use rinx_ast::{Domain, InlineNode, Node, ObjectType, inline_plain_text};
use rinx_parser::{ParseCtx, parse};

const DOCUTILS: &str = include_str!("myst/docutil_roles.md");
const SPHINX: &str = include_str!("myst/sphinx_roles.md");

/// The roles of these files rinx does not have in either format, besides those
/// of the domains `cpp`, `js` and `rst`.
const UNKNOWN: &[&str] = &[
    "abbreviation",
    "acronym",
    "emphasis",
    "literal",
    "strong",
    "math:numref",
    "py:obj",
    "envvar",
    "guilabel",
    "menuselection",
    "file",
    "samp",
    "token",
    "keyword",
];

/// The title, text and nodes of each case in `file` that MyST-Parser tests.
fn cases(file: &str) -> Vec<(&str, &str, &str)> {
    let parts: Vec<_> = file.trim_end().split("\n.\n").collect();
    let parts: Vec<_> = parts
        .iter()
        .map(|part| part.trim_end_matches("\n."))
        .collect();
    let (cases, _) = parts.as_chunks::<3>();
    cases
        .iter()
        .map(|[title, text, tree]| (title.trim(), *text, *tree))
        .filter(|(title, ..)| !title.starts_with("SKIP"))
        .collect()
}

/// The value of the attribute `key` in the tag `tag`.
fn attribute<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let (_, value) = tag.split_once(&format!(" {key}=\""))?;
    value.split('"').next()
}

/// The type of object that the role `name` of the domain called `domain` is for.
fn object_kind(domain: &str, name: &str) -> String {
    let known = [Domain::Py, Domain::C]
        .into_iter()
        .find(|known| known.as_str() == domain);
    let object_type = known.and_then(|domain| ObjectType::from_role_name(domain, name));
    let kind = object_type.map_or(name, |object_type| object_type.as_str());
    format!("{domain}:{kind}")
}

/// What the role in docutils' `tree` is, leads to and shows.
fn expected(tree: &str) -> [String; 3] {
    let lines: Vec<&str> = tree.lines().map(str::trim).collect();
    let shown = lines.last().copied().unwrap_or_default().to_string();
    let xref = lines.iter().find_map(|line| {
        let target = attribute(line, "reftarget")?;
        let kind = match attribute(line, "refdomain").filter(|domain| !domain.is_empty()) {
            Some("std" | "math") | None => attribute(line, "reftype")?.to_string(),
            Some(domain) => object_kind(domain, attribute(line, "reftype")?),
        };
        Some([kind, target.to_string(), shown.clone()])
    });
    xref.unwrap_or_else(|| {
        // The one around a text, or a link.
        let is_kind = |line: &&&str| {
            ["reference", "index"]
                .iter()
                .any(|kind| line.starts_with(&format!("<{kind} ")))
        };
        let tag = lines
            .iter()
            .rev()
            .find(is_kind)
            .or_else(|| lines.iter().rev().find(|line| line.starts_with('<')));
        let tag = tag.map_or("", |tag| tag.trim_matches(['<', '>']));
        let name = tag.split(' ').next().unwrap_or_default();
        [name.to_string(), String::new(), shown]
    })
}

/// What `node` is, leads to and shows, in the words of [`expected`], or the
/// role as written when rinx does not have it.
fn described(node: &InlineNode) -> [String; 3] {
    let shown = |display: &Option<String>, target: &str| {
        display.clone().unwrap_or_else(|| target.to_string())
    };
    let (kind, target, shown) = match node {
        InlineNode::Text(text) => ("text".to_string(), "", text.clone()),
        InlineNode::Reference {
            display, target, ..
        } => ("ref".to_string(), target.as_str(), shown(display, target)),
        InlineNode::AnyReference {
            display, target, ..
        } => ("any".to_string(), target.as_str(), shown(display, target)),
        InlineNode::DocReference {
            display, target, ..
        } => ("doc".to_string(), target.as_str(), shown(display, target)),
        InlineNode::DownloadReference { target, .. } => {
            let target = target.as_written();
            ("download".to_string(), target, target.to_string())
        }
        InlineNode::NumberReference { target, .. } => {
            ("numref".to_string(), target.as_str(), target.clone())
        }
        InlineNode::EquationReference { label, .. } => {
            ("eq".to_string(), label.as_str(), label.clone())
        }
        InlineNode::TermReference { display, term, .. } => {
            ("term".to_string(), term.as_str(), display.clone())
        }
        InlineNode::OptionReference {
            display, target, ..
        } => ("option".to_string(), target.as_str(), display.clone()),
        InlineNode::DomainObjectReference {
            object_type,
            name,
            display,
            ..
        } => {
            let kind = format!("{}:{}", object_type.domain().as_str(), object_type.as_str());
            (kind, name.as_str(), display.clone())
        }
        InlineNode::Program(text) => ("literal_strong".to_string(), "", text.clone()),
        InlineNode::Script { text, position, .. } => {
            (format!("{position:?}").to_lowercase(), "", text.clone())
        }
        InlineNode::TitleReference(text) => ("title_reference".to_string(), "", text.clone()),
        InlineNode::Code { text, .. } => ("literal".to_string(), "", text.clone()),
        InlineNode::Math { latex, .. } => ("math".to_string(), "", latex.clone()),
        InlineNode::IndexReference { title, .. } => ("index".to_string(), "", title.clone()),
        node => {
            let shown = inline_plain_text(std::slice::from_ref(node));
            ("reference".to_string(), "", shown)
        }
    };
    [kind, target.to_string(), shown]
}

/// The node of the only role in `text`.
fn node_of(text: &str) -> InlineNode {
    let ctx = ParseCtx::with_domain(Domain::Py);
    let mut nodes = parse("index.md", text, &ctx).document.nodes;
    let Some(Node::Paragraph { content, .. }) = nodes.first_mut() else {
        panic!("a paragraph: {nodes:?}");
    };
    assert_eq!(content.len(), 1, "{content:?}");
    content.remove(0)
}

#[test]
fn test_roles_are_those_of_myst_parser() {
    let mut unknown = Vec::new();
    for (title, text, tree) in [DOCUTILS, SPHINX].into_iter().flat_map(cases) {
        // Given
        let name = text[1..].split('}').next().unwrap_or_default();

        // When
        let found = described(&node_of(text));

        // Then
        if found[0] == "text" {
            assert_eq!(found[2], text, "shown as written");
            if !["cpp:", "js:", "rst:"]
                .iter()
                .any(|domain| name.starts_with(domain))
            {
                unknown.push(name);
            }
        } else {
            assert_eq!(found, expected(tree), "{title}");
        }
    }
    assert_eq!(unknown, UNKNOWN);
}
