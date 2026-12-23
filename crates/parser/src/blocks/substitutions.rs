//! Resolving `|name|` substitution references against `.. |name| directive::`
//! definitions — the one whole-document pass `parse` runs after
//! [`super::index_ids::assign_index_ids`], for the same reason that one does:
//! a `.. index::` id and a substitution's content both depend on having seen
//! the *whole* document first, not just what came before the point they're
//! used at. A `|name|` may be written before its definition in source order,
//! which is exactly what `CPython`'s own docs do (`|release|` is defined once,
//! near the bottom of a shared prelude, and used throughout).
//!
//! Two passes: [`collect_definitions`] (read-only, so it reuses
//! [`rinx_ast::walk_nodes`] — this is exactly the "collect matching
//! nodes anywhere in the tree" case that walker exists for) builds the name
//! table first, then [`resolve_substitutions`] walks the tree a second time,
//! mutably, splicing every reference's resolved content into place. The
//! second pass cannot reuse `walk_nodes`: it needs to reach every
//! `Vec<InlineNode>` in the tree, which `walk_nodes` deliberately never
//! descends into (see its own module doc comment), and it mutates rather
//! than merely visiting.

use std::collections::{HashMap, HashSet};

use rinx_ast::{
    Diagnostic, DiagnosticCode, Directive, InlineNode, Node, Span, SubstitutionKind, TrimSides,
    walk_nodes,
};

use crate::diagnostics::Diagnostics;
use crate::directives::normalized_substitution_name;
use crate::nesting::MAX_NESTING;

use rinx_ast::for_each_inline_list_mut;

/// Every substitution definition found in a document, keyed by exact name,
/// plus a case-insensitive index used only as a fallback when an exact match
/// fails — matching references are "case-sensitive but forgiving", per
/// docutils.
struct Definitions {
    exact: HashMap<String, SubstitutionKind>,
    by_lowercase: HashMap<String, Vec<String>>,
}

impl Definitions {
    /// The exact definition name `written` resolves to, if any: itself when
    /// it matches a definition exactly, or the sole case-insensitive match
    /// when exactly one exists. Two definitions differing only in case are
    /// deliberately left unresolvable rather than guessing between them.
    fn resolve_name(&self, written: &str) -> Option<&str> {
        let written = normalized_substitution_name(written);
        if let Some((exact, _)) = self.exact.get_key_value(&written) {
            return Some(exact.as_str());
        }
        match self.by_lowercase.get(&written.to_lowercase()) {
            Some(candidates) if candidates.len() == 1 => Some(candidates[0].as_str()),
            _ => None,
        }
    }
}

/// Walks `nodes` once, collecting every `.. |name| directive::` definition
/// anywhere in the tree into a lookup table, reporting (and dropping) a
/// second definition of a name already seen.
fn collect_definitions(nodes: &[Node], diagnostics: &mut Diagnostics) -> Definitions {
    let mut exact: HashMap<String, SubstitutionKind> = HashMap::new();
    let mut spans: HashMap<String, Option<Span>> = HashMap::new();
    walk_nodes(nodes, &mut |node| {
        let Node::Directive {
            directive: Directive::SubstitutionDefinition(definition),
            ..
        } = node
        else {
            return;
        };
        if exact.contains_key(&definition.name) {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::SubstitutionDuplicateDefinition,
                format!(
                    "substitution '{}' is defined more than once; the first definition is used",
                    definition.name
                ),
                definition.span,
            ));
            return;
        }
        exact.insert(definition.name.clone(), definition.kind.clone());
        spans.insert(definition.name.clone(), definition.span);
    });

    let mut by_lowercase: HashMap<String, Vec<String>> = HashMap::new();
    for name in exact.keys() {
        by_lowercase
            .entry(name.to_lowercase())
            .or_default()
            .push(name.clone());
    }

    Definitions {
        exact,
        by_lowercase,
    }
}

/// The `unicode` trim sides a resolved definition asks for, or no trimming at
/// all for every other kind — `:ltrim:`/`:rtrim:`/`:trim:` are options
/// `unicode` alone has.
fn trim_sides_of(defs: &Definitions, exact_name: &str) -> TrimSides {
    match defs.exact.get(exact_name) {
        Some(SubstitutionKind::Unicode { trim, .. }) => *trim,
        _ => TrimSides::default(),
    }
}

/// Strips trailing whitespace off the last node of `out`, if it is plain
/// text — a `unicode` substitution's `:ltrim:`.
fn ltrim_end_of(out: &mut [InlineNode]) {
    if let Some(InlineNode::Text(text)) = out.last_mut() {
        let trimmed = text.trim_end();
        if trimmed.len() != text.len() {
            text.truncate(trimmed.len());
        }
    }
}

/// Strips leading whitespace off `node`, if it is plain text — a `unicode`
/// substitution's `:rtrim:`.
fn rtrim_start_of(node: &mut InlineNode) {
    if let InlineNode::Text(text) = node {
        *text = text.trim_start().to_string();
    }
}

/// The content a resolved substitution definition contributes at its point
/// of reference, memoized and cycle-checked so a `replace` chain referencing
/// itself degrades instead of recursing forever, and one longer than
/// [`MAX_NESTING`] instead of overflowing the stack.
///
/// `visiting` names every definition currently being resolved somewhere up
/// the call stack; a name already in it means this call was reached while
/// resolving itself — directly or through a chain of other `replace`
/// substitutions, the only kind whose content can itself hold a reference.
fn resolve_definition(
    exact_name: &str,
    defs: &Definitions,
    cache: &mut HashMap<String, Vec<InlineNode>>,
    visiting: &mut HashSet<String>,
    diagnostics: &mut Diagnostics,
    ref_span: Option<Span>,
) -> Vec<InlineNode> {
    if let Some(cached) = cache.get(exact_name) {
        return cached.clone();
    }
    if !visiting.insert(exact_name.to_string()) {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::SubstitutionCircularReference,
            format!("substitution '{exact_name}' directly or indirectly refers to itself"),
            ref_span,
        ));
        return vec![InlineNode::Text(format!("|{exact_name}|"))];
    }

    if visiting.len() > MAX_NESTING {
        visiting.remove(exact_name);
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::SubstitutionDepthExceeded,
            format!(
                "substitutions refer to each other more than {MAX_NESTING} deep; \
                 '{exact_name}' was not replaced"
            ),
            ref_span,
        ));
        return vec![InlineNode::Text(format!("|{exact_name}|"))];
    }

    let result = match defs
        .exact
        .get(exact_name)
        .expect("resolve_definition is only ever called with a name just looked up")
    {
        SubstitutionKind::Replace(nodes) => {
            resolve_inline_nodes(nodes, defs, cache, visiting, diagnostics)
        }
        SubstitutionKind::Unicode { text, .. } => vec![InlineNode::Text(text.clone())],
        SubstitutionKind::Image(options) => vec![InlineNode::InlineImage(options.clone())],
    };

    visiting.remove(exact_name);
    cache.insert(exact_name.to_string(), result.clone());
    result
}

/// Resolves every [`InlineNode::SubstitutionReference`] in `nodes`, splicing
/// each one's resolved content in place and applying a `unicode`
/// substitution's `:ltrim:`/`:rtrim:` against its immediate neighbors in this
/// same list.
///
/// Shared by every `Vec<InlineNode>` in the document tree *and* by
/// [`resolve_definition`] for a `replace` substitution's own content, so a
/// `unicode` reference written inside a `replace` definition is trimmed
/// against that definition's own surrounding text, exactly as if it had been
/// written directly in a document.
fn resolve_inline_nodes(
    nodes: &[InlineNode],
    defs: &Definitions,
    cache: &mut HashMap<String, Vec<InlineNode>>,
    visiting: &mut HashSet<String>,
    diagnostics: &mut Diagnostics,
) -> Vec<InlineNode> {
    let mut out: Vec<InlineNode> = Vec::with_capacity(nodes.len());
    let mut pending_rtrim = false;

    for node in nodes {
        let ltrim_next = pending_rtrim;
        pending_rtrim = false;

        let InlineNode::SubstitutionReference { name, span } = node else {
            let mut node = node.clone();
            if ltrim_next {
                rtrim_start_of(&mut node);
            }
            out.push(node);
            continue;
        };

        let Some(exact_name) = defs.resolve_name(name) else {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::SubstitutionUndefined,
                format!("no substitution definition found for '|{name}|'"),
                *span,
            ));
            out.push(InlineNode::Text(format!("|{name}|")));
            continue;
        };
        let exact_name = exact_name.to_string();

        if trim_sides_of(defs, &exact_name).ltrim {
            ltrim_end_of(&mut out);
        }
        let resolved = resolve_definition(&exact_name, defs, cache, visiting, diagnostics, *span);
        out.extend(resolved);
        pending_rtrim = trim_sides_of(defs, &exact_name).rtrim;
    }

    out
}

/// Resolves every substitution reference anywhere in `nodes`, mutating the
/// tree in place. Run once, at the end of [`super::parse`], after
/// the whole document is known.
pub(super) fn resolve_substitutions(nodes: &mut [Node], diagnostics: &mut Diagnostics) {
    let defs = collect_definitions(nodes, diagnostics);
    let mut cache: HashMap<String, Vec<InlineNode>> = HashMap::new();
    let mut visiting: HashSet<String> = HashSet::new();
    for_each_inline_list_mut(nodes, &mut |list| {
        *list = resolve_inline_nodes(list, &defs, &mut cache, &mut visiting, diagnostics);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{AssetUri, ImageOptions, SubstitutionDefinition};

    fn replace_def(name: &str, content: Vec<InlineNode>) -> Node {
        Node::directive(Directive::SubstitutionDefinition(SubstitutionDefinition {
            name: name.to_string(),
            kind: SubstitutionKind::Replace(content),
            span: None,
        }))
    }

    fn unicode_def(name: &str, text: &str, trim: TrimSides) -> Node {
        Node::directive(Directive::SubstitutionDefinition(SubstitutionDefinition {
            name: name.to_string(),
            kind: SubstitutionKind::Unicode {
                text: text.to_string(),
                trim,
            },
            span: None,
        }))
    }

    fn reference(name: &str) -> InlineNode {
        InlineNode::SubstitutionReference {
            name: name.to_string(),
            span: None,
        }
    }

    #[test]
    fn test_resolves_a_reference_written_before_its_definition() {
        // Given — the common real-world shape: the definition lives near the
        // bottom of the document, the reference is used throughout it.
        let mut nodes = vec![
            Node::paragraph(vec![reference("release")]),
            replace_def("release", vec![InlineNode::Text("3.13.0".to_string())]),
        ];
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        assert_eq!(
            nodes[0],
            Node::paragraph(vec![InlineNode::Text("3.13.0".to_string())])
        );
        assert!(diagnostics.entries().is_empty());
    }

    #[test]
    fn test_resolves_a_reference_used_more_than_once() {
        // Given
        let mut nodes = vec![
            replace_def("x", vec![InlineNode::Text("value".to_string())]),
            Node::paragraph(vec![reference("x")]),
            Node::paragraph(vec![reference("x")]),
        ];
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        assert_eq!(
            nodes[1],
            Node::paragraph(vec![InlineNode::Text("value".to_string())])
        );
        assert_eq!(
            nodes[2],
            Node::paragraph(vec![InlineNode::Text("value".to_string())])
        );
    }

    #[test]
    fn test_falls_back_case_insensitively() {
        // Given
        let mut nodes = vec![
            replace_def("ReST", vec![InlineNode::Text("reST".to_string())]),
            Node::paragraph(vec![reference("rest")]),
        ];
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        assert_eq!(
            nodes[1],
            Node::paragraph(vec![InlineNode::Text("reST".to_string())])
        );
        assert!(diagnostics.entries().is_empty());
    }

    #[test]
    fn test_ambiguous_case_insensitive_match_is_left_undefined() {
        // Given — two definitions differing only in case: neither is picked
        // over the other, so a case-insensitive reference resolves to neither
        let mut nodes = vec![
            replace_def("Foo", vec![InlineNode::Text("upper".to_string())]),
            replace_def("foo", vec![InlineNode::Text("lower".to_string())]),
            Node::paragraph(vec![reference("FOO")]),
        ];
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        assert_eq!(
            nodes[2],
            Node::paragraph(vec![InlineNode::Text("|FOO|".to_string())])
        );
        assert_eq!(
            diagnostics
                .entries()
                .iter()
                .map(|d| d.code)
                .collect::<Vec<_>>(),
            vec![DiagnosticCode::SubstitutionUndefined]
        );
    }

    #[test]
    fn test_reports_an_undefined_reference_and_keeps_the_written_text() {
        // Given
        let mut nodes = vec![Node::paragraph(vec![reference("nope")])];
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        assert_eq!(
            nodes[0],
            Node::paragraph(vec![InlineNode::Text("|nope|".to_string())])
        );
        assert_eq!(
            diagnostics
                .entries()
                .iter()
                .map(|d| d.code)
                .collect::<Vec<_>>(),
            vec![DiagnosticCode::SubstitutionUndefined]
        );
    }

    #[test]
    fn test_reports_a_duplicate_definition_and_keeps_the_first() {
        // Given
        let mut nodes = vec![
            replace_def("x", vec![InlineNode::Text("first".to_string())]),
            replace_def("x", vec![InlineNode::Text("second".to_string())]),
            Node::paragraph(vec![reference("x")]),
        ];
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        assert_eq!(
            nodes[2],
            Node::paragraph(vec![InlineNode::Text("first".to_string())])
        );
        assert_eq!(
            diagnostics
                .entries()
                .iter()
                .map(|d| d.code)
                .collect::<Vec<_>>(),
            vec![DiagnosticCode::SubstitutionDuplicateDefinition]
        );
    }

    #[test]
    fn test_reports_a_direct_circular_reference() {
        // Given — `a` refers to itself
        let mut nodes = vec![
            replace_def("a", vec![reference("a")]),
            Node::paragraph(vec![reference("a")]),
        ];
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then — degrades instead of overflowing the stack
        assert_eq!(
            diagnostics
                .entries()
                .iter()
                .map(|d| d.code)
                .collect::<Vec<_>>(),
            vec![DiagnosticCode::SubstitutionCircularReference]
        );
    }

    #[test]
    fn test_reports_an_indirect_circular_reference() {
        // Given — `a` refers to `b`, which refers back to `a`
        let mut nodes = vec![
            replace_def("a", vec![reference("b")]),
            replace_def("b", vec![reference("a")]),
            Node::paragraph(vec![reference("a")]),
        ];
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        assert_eq!(
            diagnostics
                .entries()
                .iter()
                .map(|d| d.code)
                .collect::<Vec<_>>(),
            vec![DiagnosticCode::SubstitutionCircularReference]
        );
    }

    #[test]
    fn test_resolves_a_chain_of_replace_substitutions() {
        // Given — `a` embeds `b`'s reference, `b` is plain text
        let mut nodes = vec![
            replace_def(
                "a",
                vec![InlineNode::Text("see ".to_string()), reference("b")],
            ),
            replace_def("b", vec![InlineNode::Text("here".to_string())]),
            Node::paragraph(vec![reference("a")]),
        ];
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        assert_eq!(
            nodes[2],
            Node::paragraph(vec![
                InlineNode::Text("see ".to_string()),
                InlineNode::Text("here".to_string())
            ])
        );
        assert!(diagnostics.entries().is_empty());
    }

    #[test]
    fn test_resolves_an_image_substitution_reference_to_an_inline_image() {
        // Given
        let options = ImageOptions::new(AssetUri::new("logo.png"));
        let mut nodes = vec![
            Node::directive(Directive::SubstitutionDefinition(SubstitutionDefinition {
                name: "logo".to_string(),
                kind: SubstitutionKind::Image(Box::new(options.clone())),
                span: None,
            })),
            Node::paragraph(vec![reference("logo")]),
        ];
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        assert_eq!(
            nodes[1],
            Node::paragraph(vec![InlineNode::InlineImage(Box::new(options))])
        );
    }

    #[test]
    fn test_trim_strips_whitespace_on_both_sides_of_the_reference() {
        // Given
        let mut nodes = vec![
            unicode_def(
                "nbsp",
                "\u{a0}",
                TrimSides {
                    ltrim: true,
                    rtrim: true,
                },
            ),
            Node::paragraph(vec![
                InlineNode::Text("left ".to_string()),
                reference("nbsp"),
                InlineNode::Text(" right".to_string()),
            ]),
        ];
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        assert_eq!(
            nodes[1],
            Node::paragraph(vec![
                InlineNode::Text("left".to_string()),
                InlineNode::Text("\u{a0}".to_string()),
                InlineNode::Text("right".to_string())
            ])
        );
    }

    #[test]
    fn test_ltrim_alone_leaves_the_trailing_side_untouched() {
        // Given
        let mut nodes = vec![
            unicode_def(
                "x",
                "X",
                TrimSides {
                    ltrim: true,
                    rtrim: false,
                },
            ),
            Node::paragraph(vec![
                InlineNode::Text("left ".to_string()),
                reference("x"),
                InlineNode::Text(" right".to_string()),
            ]),
        ];
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        assert_eq!(
            nodes[1],
            Node::paragraph(vec![
                InlineNode::Text("left".to_string()),
                InlineNode::Text("X".to_string()),
                InlineNode::Text(" right".to_string())
            ])
        );
    }

    #[test]
    fn test_resolves_a_definition_nested_inside_an_admonition() {
        // Given — a definition need not be top-level
        let mut nodes = vec![Node::directive(Directive::Admonition {
            kind: rinx_ast::AdmonitionKind::Note,
            title: None,
            collapsible: None,
            body: vec![
                replace_def("x", vec![InlineNode::Text("value".to_string())]),
                Node::paragraph(vec![reference("x")]),
            ],
        })];
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        let Node::Directive {
            directive: Directive::Admonition { body, .. },
            ..
        } = &nodes[0]
        else {
            panic!("expected an admonition");
        };
        assert_eq!(
            body[1],
            Node::paragraph(vec![InlineNode::Text("value".to_string())])
        );
    }

    #[test]
    fn test_resolves_a_reference_inside_a_heading() {
        // Given
        let mut nodes = vec![
            replace_def("v", vec![InlineNode::Text("2.0".to_string())]),
            Node::Heading {
                level: 1,
                text: vec![InlineNode::Text("Version ".to_string()), reference("v")],
                block: None,
            },
        ];
        let mut diagnostics = Diagnostics::default();

        // When
        resolve_substitutions(&mut nodes, &mut diagnostics);

        // Then
        let Node::Heading { text, .. } = &nodes[1] else {
            panic!("expected a heading");
        };
        assert_eq!(
            text,
            &vec![
                InlineNode::Text("Version ".to_string()),
                InlineNode::Text("2.0".to_string())
            ]
        );
    }

    /// `|a0|` in a paragraph, and `links` definitions each holding a
    /// reference to the next, the last of them text.
    fn substitution_chain(links: usize) -> Vec<Node> {
        let mut nodes = vec![Node::paragraph(vec![reference("a0")])];
        nodes.extend((1..links).map(|next| {
            replace_def(
                &format!("a{}", next - 1),
                vec![reference(&format!("a{next}"))],
            )
        }));
        nodes.push(replace_def(
            &format!("a{}", links - 1),
            vec![InlineNode::Text("end".to_string())],
        ));
        nodes
    }

    #[test]
    fn test_resolves_a_chain_as_long_as_the_limit_and_reports_a_longer_one() {
        // Given
        for (links, expected, codes) in [
            (MAX_NESTING, "end".to_string(), vec![]),
            (
                MAX_NESTING + 1,
                format!("|a{MAX_NESTING}|"),
                vec![DiagnosticCode::SubstitutionDepthExceeded],
            ),
            // Enough to overflow the stack, were it followed.
            (
                50_000,
                format!("|a{MAX_NESTING}|"),
                vec![DiagnosticCode::SubstitutionDepthExceeded],
            ),
        ] {
            let mut nodes = substitution_chain(links);
            let mut diagnostics = Diagnostics::default();

            // When
            resolve_substitutions(&mut nodes[..], &mut diagnostics);

            // Then
            assert_eq!(
                nodes[0],
                Node::paragraph(vec![InlineNode::Text(expected)]),
                "{links}"
            );
            let reported: Vec<_> = diagnostics.entries().iter().map(|d| d.code).collect();
            assert!(reported.starts_with(&codes), "{links}: {reported:?}");
            assert_eq!(reported.is_empty(), codes.is_empty(), "{links}");
        }
    }
}
