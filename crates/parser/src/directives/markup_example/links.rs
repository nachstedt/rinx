//! The links of a result as a reader has them: an address and what is shown.
//!
//! reStructuredText has more ways to say where a link leads than Markdown, and
//! keeps them apart in its nodes, because a named link can be used again.
//! None of them shows on the page, so two results are compared without them.

use std::collections::BTreeMap;

use serde_json::{Value, json};

/// Gives each link in `nodes` with an address of its own, or with that of a
/// `.. _name: address` in `nodes`, the form of `[text](address)`. The targets
/// that only name an address are taken out: nothing of them shows.
pub(super) fn unify_links(nodes: &mut Value) {
    let mut addresses = BTreeMap::new();
    collect_addresses(nodes, &mut addresses);
    rewrite(nodes, &addresses);
}

/// The name and the address of `node`, if it is a `.. _name: address`.
fn named_address(node: &Value) -> Option<(&str, &str)> {
    let target = node.get("Target")?;
    let name = target.pointer("/name/value")?.as_str()?;
    let address = target.pointer("/destination/Uri")?.as_str()?;
    Some((name, address))
}

/// Enters each named address in `value` into `addresses`. The last one of a
/// name counts, as in docutils.
fn collect_addresses(value: &Value, addresses: &mut BTreeMap<String, String>) {
    if let Some((name, address)) = named_address(value) {
        addresses.insert(name.to_string(), address.to_string());
        return;
    }
    match value {
        Value::Array(items) => items
            .iter()
            .for_each(|item| collect_addresses(item, addresses)),
        Value::Object(fields) => fields
            .values()
            .for_each(|field| collect_addresses(field, addresses)),
        _ => {}
    }
}

/// Rewrites the links in `value`.
fn rewrite(value: &mut Value, addresses: &BTreeMap<String, String>) {
    match value {
        Value::Array(items) => {
            items.retain(|item| named_address(item).is_none());
            for item in items {
                rewrite(item, addresses);
            }
        }
        Value::Object(fields) => {
            if let Some(link) = fields.remove("AnonymousHyperlink") {
                fields.insert("Hyperlink".to_string(), link);
            }
            if let Some(target) = fields
                .get_mut("Hyperlink")
                .and_then(|link| link.get_mut("target"))
                && let Some(address) = address_of(target, addresses)
            {
                *target = json!({"Uri": {"uri": address}});
            }
            fields
                .values_mut()
                .for_each(|field| rewrite(field, addresses));
        }
        _ => {}
    }
}

/// The address that `target`, as reStructuredText writes one, stands for.
fn address_of(target: &Value, addresses: &BTreeMap<String, String>) -> Option<String> {
    if let Some(name) = target.get("Reference") {
        return addresses.get(name.as_str()?).cloned();
    }
    let written = target
        .pointer("/Embedded/destination")
        .unwrap_or(target)
        .get("Uri")?;
    // A link of Markdown has an object there.
    written.as_str().map(ToString::to_string)
}

#[cfg(test)]
mod tests {
    use rinx_ast::{SourceFormat, comparable_nodes};

    use super::*;

    /// The nodes of `text`, with their links unified.
    fn unified(path: &str, text: &str) -> Value {
        let format = SourceFormat::of_path(path).expect("a format");
        let nodes = crate::parse_document(path, text).nodes;
        let mut nodes = comparable_nodes(&nodes, format);
        unify_links(&mut nodes);
        nodes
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
}
