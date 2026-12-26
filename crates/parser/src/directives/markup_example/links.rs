//! The links of a result as a reader has them: an address and what is shown.
//!
//! reStructuredText has more ways to say where a link leads than Markdown, and
//! keeps them apart in its nodes, because a named link can be used again.
//! None of them shows on the page, so two results are compared without them.
//!
//! Where a link leads is found as for a page, but from the result alone. These
//! stay as they are written, and so differ from a link with an address:
//!
//! - a name or a `__` whose target is a place in the document,
//! - a name that is defined outside the example, or by a title,
//! - a name with two different addresses, which is ambiguous, and one without
//!   any,
//! - the `:target: name_` of an image.

use rinx_ast::{
    AnchorIdAllocator, AnonymousLinks, ChainedTargets, Child, HyperlinkTarget, InlineNode,
    LinkAddress, LinkDestination, Node, WrittenDestinations, explicit_targets, for_each_child,
    for_each_inline_list_mut, for_each_inline_node_mut,
};

use super::shown_nodes::retain_nodes;

/// Gives each link in `nodes` whose address they say the form of
/// `[text](address)`. The targets that only name an address are taken out:
/// nothing of them shows.
pub(super) fn unify_links(nodes: &mut Vec<Node>) {
    let named = WrittenDestinations::of(&explicit_targets(nodes));
    let anonymous = AnonymousLinks::of(nodes, &mut AnchorIdAllocator::new());
    let mut lead_away = targets_leading_away(nodes, &named).into_iter();
    for_each_inline_list_mut(nodes, &mut |list| {
        for_each_inline_node_mut(list, &mut |node| unify_link(node, &named, &anonymous));
    });
    retain_nodes(nodes, &mut |node| {
        !is_target(node) || !lead_away.next().unwrap_or_default()
    });
}

/// Whether `node` is a `.. _name:` or a `.. __:`, with or without a
/// destination.
const fn is_target(node: &Node) -> bool {
    matches!(node, Node::Target { .. } | Node::AnonymousTarget { .. })
}

/// For each target in `nodes`, in the order of [`retain_nodes`], whether it
/// leads to an address.
fn targets_leading_away(nodes: &[Node], named: &WrittenDestinations) -> Vec<bool> {
    fn collect(nodes: &[Node], visit: &mut impl FnMut(&Node)) {
        nodes.iter().for_each(&mut *visit);
        for node in nodes {
            for_each_child(node, &mut |child| {
                if let Child::Nodes(nodes) = child {
                    collect(nodes, visit);
                }
            });
        }
    }
    let chained = ChainedTargets::of(nodes);
    let mut found = Vec::new();
    collect(nodes, &mut |node| {
        if let Node::Target { destination, .. } | Node::AnonymousTarget { destination, .. } = node {
            let destination = destination
                .as_ref()
                .or_else(|| chained.destination_of(node));
            found.push(destination.is_some_and(|it| address_of(it, named).is_some()));
        }
    });
    found
}

/// The address that `destination` is or names.
fn address_of<'a>(
    destination: &'a LinkDestination,
    named: &'a WrittenDestinations,
) -> Option<&'a str> {
    match destination {
        LinkDestination::Uri(uri) => Some(uri),
        LinkDestination::Name(name) => named.uri(name),
    }
}

/// Makes the target of `<address>` that of `[address](address)`. They differ in
/// what smart typography may do to the text, which it has done by now.
fn unify_autolink(target: &mut HyperlinkTarget) {
    if let HyperlinkTarget::Autolink {
        uri,
        title,
        attributes,
    } = target
    {
        *target = HyperlinkTarget::Uri {
            uri: uri.clone(),
            title: title.take(),
            attributes: attributes.take(),
        };
    }
}

/// Gives `node` the form of `[text](address)` if it is a link with an address.
fn unify_link(node: &mut InlineNode, named: &WrittenDestinations, anonymous: &AnonymousLinks) {
    if let InlineNode::Hyperlink { target, .. } = node {
        unify_autolink(target);
    }
    let address = match node {
        InlineNode::AnonymousReference { .. } => anonymous
            .destination_of(node)
            .and_then(|destination| address_of(destination, named)),
        InlineNode::AnonymousHyperlink { target, .. } => address_of(target, named),
        InlineNode::Hyperlink { target, .. } => match target {
            HyperlinkTarget::Reference(name) => named.uri(name),
            HyperlinkTarget::Embedded { destination, .. } => address_of(destination, named),
            HyperlinkTarget::Uri { .. } | HyperlinkTarget::Autolink { .. } => None,
        },
        _ => None,
    };
    let Some(address) = address.and_then(LinkAddress::new) else {
        return;
    };
    let text = match node {
        InlineNode::AnonymousReference { text, .. }
        | InlineNode::AnonymousHyperlink { text, .. } => {
            vec![InlineNode::Text(std::mem::take(text))]
        }
        InlineNode::Hyperlink { text, .. } => std::mem::take(text),
        _ => return,
    };
    *node = InlineNode::Hyperlink {
        text,
        target: HyperlinkTarget::uri(address),
        span: None,
    };
}

#[cfg(test)]
mod tests {
    use rinx_ast::{SourceFormat, comparable_nodes};
    use serde_json::{Value, json};

    use super::*;

    /// The nodes of `text`, with their links unified.
    fn unified(path: &str, text: &str) -> Value {
        let format = SourceFormat::of_path(path).expect("a format");
        let mut nodes = crate::parse_document(path, text).nodes;
        unify_links(&mut nodes);
        comparable_nodes(&nodes, format)
    }

    #[test]
    fn test_every_link_with_an_address_is_one_of_markdown() {
        // Given
        let markdown = unified("a.md", "See [here](https://a).");

        // When / Then
        for rst in [
            "See `here <https://a>`_.",
            "See `here <https://a>`__.",
            "See here_.\n\n.. _here: https://a",
        ] {
            assert_eq!(unified("a.rst", rst), markdown, "{rst}");
        }
        assert_ne!(unified("a.rst", "See `here <https://b>`_."), markdown);
    }

    #[test]
    fn test_other_targets_and_links_stay() {
        // Given / When
        let nodes = unified("a.rst", ".. _here:\n\nA here_.");

        // Then
        assert!(nodes[0].get("Target").is_some(), "{nodes}");
        assert_eq!(
            nodes.pointer("/1/Paragraph/content/1/Hyperlink/target"),
            Some(&json!({"Reference": "here"}))
        );
    }

    #[test]
    fn test_a_target_leads_away_with_an_address_of_its_own_or_below_it() {
        // Given
        let text =
            "- .. _a: https://a\n\n.. _b:\n.. __: a_\n\nText\n\n.. _c:\n\nText\n\n.. _d: c_\n";
        let nodes = crate::parse_document("a.rst", text).nodes;
        let named = WrittenDestinations::of(&explicit_targets(&nodes));

        // When / Then: those of the page, then that in the list
        assert_eq!(
            targets_leading_away(&nodes, &named),
            [true, true, false, false, true]
        );
        assert!(!is_target(&Node::Comment));
    }

    #[test]
    fn test_address_of_follows_a_name() {
        // Given
        let nodes = crate::parse_document("a.rst", ".. _a: https://a").nodes;
        let named = WrittenDestinations::of(&explicit_targets(&nodes));
        let name = |name| LinkDestination::Name(rinx_ast::TargetName::new(name));

        // When / Then
        assert_eq!(address_of(&name("a"), &named), Some("https://a"));
        assert_eq!(address_of(&name("b"), &named), None);
        assert_eq!(
            address_of(&LinkDestination::Uri("/b".to_string()), &named),
            Some("/b")
        );
    }
}
