//! Fixtures the inline pipeline test modules share: a document's paragraphs
//! as inline nodes, and the plain nodes most expectations are written in.

use super::dispatch::handle_role;
use super::escapes::EscapedText;
use super::role_invocation::{RoleInvocation, is_fixed_role_in};
use crate::{ParseCtx, parse_document};
use rinx_ast::{Domain, InlineNode, Node};

/// The node of `source`, one ``:name:`text` `` as written in a document whose
/// default domain is `default_domain`, before its escape markers are removed.
pub(super) fn role_node(source: &str, default_domain: Domain) -> InlineNode {
    let escaped = EscapedText::new(source);
    let role = RoleInvocation {
        name: role_name(source),
        text: escaped
            .slice(role_name(source).len() + ":".len() + ":`".len()..source.len() - "`".len()),
        source: escaped.slice(0..source.len()),
    };
    let ctx = ParseCtx::with_domain(default_domain);
    handle_role(&role, default_domain, &ctx)
}

/// [`role_node`], or `None` when its name is no role of the role table there.
pub(super) fn domain_role_node(source: &str, default_domain: Domain) -> Option<InlineNode> {
    let ctx = ParseCtx::with_domain(default_domain);
    is_fixed_role_in(role_name(source), &ctx).then(|| role_node(source, default_domain))
}

/// The name of the role `source`, a whole ``:name:`text` ``, is written with.
fn role_name(source: &str) -> &str {
    let (opening, _) = source.split_once(":`").expect("a role before its text");
    opening.strip_prefix(':').expect("a role before its text")
}

pub(super) fn text(text: &str) -> InlineNode {
    InlineNode::Text(text.to_string())
}

pub(super) fn title(text: &str) -> InlineNode {
    InlineNode::TitleReference(text.to_string())
}

/// The inline content of every paragraph in the document, in order.
pub(super) fn paragraphs(input: &str) -> Vec<Vec<InlineNode>> {
    parse_document("test.rst", input)
        .nodes
        .into_iter()
        .filter_map(|node| match node {
            Node::Paragraph {
                content: inlines, ..
            } => Some(inlines),
            _ => None,
        })
        .collect()
}

/// The inline content of the document's only paragraph.
pub(super) fn paragraph(input: &str) -> Vec<InlineNode> {
    let paragraphs = paragraphs(input);
    assert_eq!(paragraphs.len(), 1, "{paragraphs:?}");
    paragraphs.into_iter().next().unwrap()
}
