//! Resolving `|name|` substitution references against `.. |name| directive::`
//! definitions — the one whole-document pass `parse` runs after
//! [`super::index_ids::assign_index_ids`], for the same reason that one does:
//! a `.. index::` id and a substitution's content both depend on having seen
//! the *whole* document first, not just what came before the point they're
//! used at. A `|name|` may be written before its definition in source order,
//! which is exactly what `CPython`'s own docs do (`|release|` is defined once,
//! near the bottom of a shared prelude, and used throughout).
//!
//! Three passes: [`collect_definitions`] (read-only, so it reuses
//! [`rinx_ast::walk_nodes`] — this is exactly the "collect matching
//! nodes anywhere in the tree" case that walker exists for) builds the name
//! table first. [`resolve_button_labels`] then resolves the labels of buttons,
//! which may hold no link; it is a pass of its own because the last one is not
//! told whose text it is given. Last, [`resolve_substitutions`] walks the tree
//! mutably, splicing every other reference's resolved content into place. It
//! cannot reuse `walk_nodes`: it needs to reach every
//! `Vec<InlineNode>` in the tree, which `walk_nodes` deliberately never
//! descends into (see its own module doc comment), and it mutates rather
//! than merely visiting.

#[cfg(test)]
mod limit_tests;
#[cfg(test)]
mod resolution_tests;
#[cfg(test)]
mod test_support;

use std::collections::{HashMap, HashSet};
use std::io;
use std::rc::Rc;

use rinx_ast::{
    ChildMut, Diagnostic, DiagnosticCode, Directive, InlineNode, Node, Span, SubstitutionKind,
    TrimSides, for_each_child_mut, inline_nodes, limit_inline_nesting, walk_nodes,
};

use crate::diagnostics::Diagnostics;
use crate::directives::{nested_reference_diagnostic, normalized_substitution_name};
use crate::expansion_budget::ExpansionBudget;
use crate::inline::has_substitution;
use crate::nesting::{MAX_NESTING, report_inline_too_deep};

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

/// What a definition contributes at each of its references: its content with
/// every reference inside it already replaced.
struct Expansion {
    nodes: Vec<InlineNode>,
    /// What one use counts for, see [`serialized_size`].
    size: usize,
    /// Whether markup was taken away for nesting too deeply, in this
    /// definition or in one it uses.
    cut: bool,
}

impl Expansion {
    fn new(nodes: Vec<InlineNode>, cut: bool) -> Self {
        let size = serialized_size(&nodes);
        Self { nodes, size, cut }
    }
}

/// How many bytes `nodes` take in the `.ast` file. Counting text alone would
/// let empty nodes, or an image's options, repeat without limit.
fn serialized_size(nodes: &[InlineNode]) -> usize {
    struct ByteCounter(usize);

    impl io::Write for ByteCounter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut counter = ByteCounter(0);
    match serde_json::to_writer(&mut counter, nodes) {
        Ok(()) => counter.0,
        // Content that cannot be stored fits no budget.
        Err(_) => usize::MAX,
    }
}

/// How far resolving a document's references has come.
#[derive(Default)]
struct Progress {
    /// The definitions resolved so far, by how many containers their
    /// references stand in: the deeper, the less markup of their own they keep.
    expansions: HashMap<usize, HashMap<String, Rc<Expansion>>>,
    /// Every definition currently being resolved somewhere up the call stack;
    /// a name already in it means a definition was reached while resolving
    /// itself — directly or through a chain of other `replace` substitutions,
    /// the only kind whose content can itself hold a reference.
    visiting: HashSet<String>,
    /// What the uses replaced so far have added, those inside definitions
    /// included: their results are kept too.
    budget: ExpansionBudget,
    /// Whether markup was taken away from the definition being resolved. It
    /// is reported at the reference in the document's own text that led there,
    /// once however many definitions of a chain lose some.
    cut: bool,
    /// Whether the text being resolved is the label of a button, which is
    /// a link and should hold none.
    in_button_label: bool,
}

/// A reference that is not replaced, as it was written.
fn reference_as_text(name: &str) -> InlineNode {
    InlineNode::Text(format!("|{name}|"))
}

/// The content a resolved substitution definition contributes at a reference
/// standing in `around` containers, or `None` for one reported and not
/// replaced; memoized and cycle-checked so a `replace` chain referencing
/// itself degrades instead of recursing forever.
///
/// The definitions being resolved and the containers around the reference,
/// all of which are open on the stack, share one limit, [`MAX_NESTING`]. The
/// containers a definition adds are cut before they are followed, so that a
/// chain has no more of them open than one text may hold.
fn resolve_definition(
    exact_name: &str,
    defs: &Definitions,
    progress: &mut Progress,
    diagnostics: &mut Diagnostics,
    ref_span: Option<Span>,
    around: usize,
) -> Option<Rc<Expansion>> {
    if let Some(expansion) = progress
        .expansions
        .get(&around)
        .and_then(|resolved| resolved.get(exact_name))
    {
        return Some(Rc::clone(expansion));
    }
    if !progress.visiting.insert(exact_name.to_string()) {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::SubstitutionCircularReference,
            format!("substitution '{exact_name}' directly or indirectly refers to itself"),
            ref_span,
        ));
        return None;
    }

    if progress.visiting.len() + around > MAX_NESTING {
        progress.visiting.remove(exact_name);
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::SubstitutionDepthExceeded,
            format!(
                "substitutions refer to each other more than {MAX_NESTING} deep; \
                 '{exact_name}' was not replaced"
            ),
            ref_span,
        ));
        return None;
    }

    // What the definitions this one uses lose counts as its own.
    let cut_before = std::mem::take(&mut progress.cut);
    let nodes = match defs
        .exact
        .get(exact_name)
        .expect("resolve_definition is only ever called with a name just looked up")
    {
        SubstitutionKind::Replace(nodes) => {
            let mut nodes = nodes.clone();
            progress.cut = limit_inline_nesting(&mut nodes, around).is_some();
            resolve_inline_nodes(nodes, defs, progress, diagnostics, around)
        }
        SubstitutionKind::Unicode { text, .. } => vec![InlineNode::Text(text.clone())],
        SubstitutionKind::Image(options) => vec![InlineNode::InlineImage(options.clone())],
    };

    progress.visiting.remove(exact_name);
    let cut = std::mem::replace(&mut progress.cut, cut_before);
    let expansion = Rc::new(Expansion::new(nodes, cut));
    progress
        .expansions
        .entry(around)
        .or_default()
        .insert(exact_name.to_string(), Rc::clone(&expansion));
    Some(expansion)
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
/// written directly in a document. A node's own content is a list of its own
/// here, too, one container further in than the `around` the list stands in.
fn resolve_inline_nodes(
    nodes: Vec<InlineNode>,
    defs: &Definitions,
    progress: &mut Progress,
    diagnostics: &mut Diagnostics,
    around: usize,
) -> Vec<InlineNode> {
    if !has_substitution(&nodes) {
        return nodes;
    }
    let mut out: Vec<InlineNode> = Vec::with_capacity(nodes.len());
    let mut pending_rtrim = false;

    for node in nodes {
        let ltrim_next = pending_rtrim;
        pending_rtrim = false;

        let InlineNode::SubstitutionReference { name, span } = node else {
            let mut node = node;
            if ltrim_next {
                rtrim_start_of(&mut node);
            }
            if let Some(content) = node.children_mut() {
                *content = resolve_inline_nodes(
                    std::mem::take(content),
                    defs,
                    progress,
                    diagnostics,
                    around + 1,
                );
            }
            out.push(node);
            continue;
        };

        let Some(exact_name) = defs.resolve_name(&name) else {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::SubstitutionUndefined,
                format!("no substitution definition found for '|{name}|'"),
                span,
            ));
            out.push(reference_as_text(&name));
            continue;
        };

        let Some(expansion) =
            resolve_definition(exact_name, defs, progress, diagnostics, span, around)
        else {
            out.push(reference_as_text(exact_name));
            continue;
        };
        if !progress.budget.spend(expansion.size) {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::SubstitutionTotalExceeded,
                format!(
                    "substitutions add up to too much content; '{exact_name}' was not replaced"
                ),
                span,
            ));
            out.push(reference_as_text(exact_name));
            continue;
        }

        if expansion.cut {
            if progress.visiting.is_empty() {
                report_inline_too_deep(span, diagnostics);
            } else {
                progress.cut = true;
            }
        }

        if progress.in_button_label
            && progress.visiting.is_empty()
            && inline_nodes(&expansion.nodes).any(InlineNode::renders_as_link)
        {
            diagnostics.push(nested_reference_diagnostic(span));
        }

        let trim = trim_sides_of(defs, exact_name);
        if trim.ltrim {
            ltrim_end_of(&mut out);
        }
        out.extend(expansion.nodes.iter().cloned());
        pending_rtrim = trim.rtrim;
    }

    out
}

/// Resolves every substitution reference anywhere in `nodes`, mutating the
/// tree in place. Run once, at the end of [`super::parse`], after
/// the whole document is known.
pub(super) fn resolve_substitutions(nodes: &mut [Node], diagnostics: &mut Diagnostics) {
    let defs = collect_definitions(nodes, diagnostics);
    let mut progress = Progress {
        in_button_label: true,
        ..Progress::default()
    };
    // First, so that the walk below finds nothing left to resolve in them.
    resolve_button_labels(nodes, &defs, &mut progress, diagnostics);
    progress.in_button_label = false;
    for_each_inline_list_mut(nodes, &mut |list| {
        *list = resolve_inline_nodes(std::mem::take(list), &defs, &mut progress, diagnostics, 0);
    });
}

/// Resolves every substitution reference in the label of a button in `nodes`,
/// reporting one that puts a link there at the reference: the definition it
/// comes from may be right everywhere else.
fn resolve_button_labels(
    nodes: &mut [Node],
    defs: &Definitions,
    progress: &mut Progress,
    diagnostics: &mut Diagnostics,
) {
    for node in nodes {
        if let Node::Directive {
            directive: Directive::ButtonLink(button),
            ..
        } = node
        {
            let label = std::mem::take(&mut button.label);
            button.label = resolve_inline_nodes(label, defs, progress, diagnostics, 0);
        }
        for_each_child_mut(node, &mut |child| {
            if let ChildMut::Nodes(children) = child {
                resolve_button_labels(children, defs, progress, diagnostics);
            }
        });
    }
}
