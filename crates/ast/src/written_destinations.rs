//! Where the names a document gives a destination in its own text lead —
//! read by the renderer, which links a `name_`, and by the analyzer, which
//! records what a `:ref:` to an alias reaches.

use std::collections::{BTreeMap, BTreeSet};

use crate::explicit_target::{ExplicitTarget, duplicate_explicit_targets};
use crate::link_destination::LinkDestination;
use crate::non_empty_vector::NonEmptyVector;
use crate::target_name::TargetName;

/// The names of a document's explicit targets that lead somewhere else, each
/// with its destination, and the names it defines twice, which lead nowhere.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WrittenDestinations {
    destinations: BTreeMap<TargetName, LinkDestination>,
    duplicated: BTreeSet<TargetName>,
}

impl WrittenDestinations {
    /// The destinations `targets`, all of a document's, write.
    #[must_use]
    pub fn of(targets: &[ExplicitTarget<'_>]) -> Self {
        let duplicated: BTreeSet<TargetName> = duplicate_explicit_targets(targets)
            .into_keys()
            .cloned()
            .collect();
        let destinations = targets
            .iter()
            .filter(|target| !duplicated.contains(&target.name))
            .filter_map(|target| Some((target.name.clone(), target.destination()?.clone())))
            .collect();
        Self {
            destinations,
            duplicated,
        }
    }

    /// Every name with a destination, in name order.
    pub fn iter(&self) -> impl Iterator<Item = (&TargetName, &LinkDestination)> {
        self.destinations.iter()
    }

    /// The names the document defines more than once.
    #[must_use]
    pub fn duplicated(&self) -> &BTreeSet<TargetName> {
        &self.duplicated
    }

    /// The URI that `name` leads to, through any aliases. `None` where it leads
    /// to a place of the document, to a name defined twice or not at all, or
    /// round a cycle.
    #[must_use]
    pub fn uri(&self, name: &TargetName) -> Option<&str> {
        let mut current = name;
        // More steps than there are names go round a cycle.
        for _ in 0..self.destinations.len() {
            match self.destinations.get(current)? {
                LinkDestination::Uri(uri) => return Some(uri),
                LinkDestination::Name(next) => current = next,
            }
        }
        None
    }

    /// The names a reference to `name` passes through: `name`, then each
    /// alias it leads on to, ending at the first name without a destination
    /// — which only an internal target or a section can then stand for.
    /// `None` where it leads to a URI, to a name defined twice, or round a
    /// cycle.
    #[must_use]
    pub fn alias_chain(&self, name: &TargetName) -> Option<NonEmptyVector<TargetName>> {
        let mut chain = vec![name.clone()];
        loop {
            let current = chain.last()?;
            if self.duplicated.contains(current) {
                return None;
            }
            match self.destinations.get(current) {
                None => return NonEmptyVector::try_from(chain).ok(),
                Some(LinkDestination::Uri(_)) => return None,
                Some(LinkDestination::Name(next)) if chain.contains(next) => return None,
                Some(LinkDestination::Name(next)) => chain.push(next.clone()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explicit_target::explicit_targets;
    use crate::inline_node::InlineNode;
    use crate::link_destination::HyperlinkTarget;
    use crate::node::Node;

    fn target(name: &str, destination: Option<LinkDestination>) -> Node {
        Node::Target {
            name: TargetName::new(name).into(),
            destination,
            block: None,
        }
    }

    fn external(name: &str, uri: &str) -> Node {
        target(name, Some(LinkDestination::Uri(uri.to_string())))
    }

    fn alias(name: &str, of: &str) -> Node {
        target(name, Some(LinkDestination::Name(TargetName::new(of))))
    }

    fn written(nodes: &[Node]) -> WrittenDestinations {
        WrittenDestinations::of(&explicit_targets(nodes))
    }

    /// The chain from `name` through `nodes`' own destinations, as strings.
    fn chain_of(nodes: &[Node], name: &str) -> Option<Vec<String>> {
        let chain = written(nodes).alias_chain(&TargetName::new(name))?;
        Some(
            chain
                .as_slice()
                .iter()
                .map(|n| n.as_str().to_string())
                .collect(),
        )
    }

    #[test]
    fn test_of_reads_targets_chained_ones_and_embedded_references() {
        // Given
        let nodes = [
            target("chained", None),
            external("python", "https://python.org"),
            alias("docs", "install"),
            Node::paragraph(vec![InlineNode::Hyperlink {
                text: vec![InlineNode::Text("Guide".to_string())],
                target: HyperlinkTarget::embedded(LinkDestination::Name(TargetName::new(
                    "install",
                ))),
                span: None,
            }]),
            target("install", None),
        ];

        // When
        let written = written(&nodes);

        // Then
        let names: Vec<&str> = written.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["chained", "docs", "guide", "python"]);
        assert!(written.duplicated().is_empty());
    }

    #[test]
    fn test_of_gives_a_name_defined_twice_no_destination() {
        // When
        let written = written(&[alias("docs", "a"), alias("docs", "b")]);

        // Then
        assert_eq!(written.iter().count(), 0);
        assert!(written.duplicated().contains(&TargetName::new("docs")));
    }

    #[test]
    fn test_uri_follows_aliases_to_the_one_address() {
        // Given
        let nodes = [
            alias("docs", "guide"),
            alias("guide", "python"),
            external("python", "https://python.org"),
            alias("loop", "back"),
            alias("back", "loop"),
            alias("here", "place"),
            target("place", None),
            Node::Comment,
            external("twice", "https://a"),
            external("twice", "https://b"),
        ];
        let written = written(&nodes);

        // When / Then
        for name in ["docs", "python"] {
            let uri = written.uri(&TargetName::new(name));
            assert_eq!(uri, Some("https://python.org"), "{name}");
        }
        for name in ["loop", "here", "place", "twice", "unknown"] {
            assert_eq!(written.uri(&TargetName::new(name)), None, "{name}");
        }
    }

    #[test]
    fn test_alias_chain_ends_at_the_first_name_the_text_gives_no_destination() {
        // Given
        let nodes = [alias("docs", "guide"), alias("guide", "install")];

        // When / Then
        assert_eq!(chain_of(&[], "install").unwrap(), ["install"]);
        assert_eq!(
            chain_of(&nodes, "docs").unwrap(),
            ["docs", "guide", "install"]
        );
    }

    #[test]
    fn test_alias_chain_is_none_for_a_uri_a_duplicate_or_a_cycle() {
        // When / Then
        assert_eq!(
            chain_of(&[external("python", "https://python.org")], "python"),
            None
        );
        assert_eq!(
            chain_of(&[alias("docs", "a"), alias("docs", "b")], "docs"),
            None
        );
        assert_eq!(
            chain_of(
                &[
                    alias("docs", "a"),
                    target("a", None),
                    Node::Comment,
                    target("a", None)
                ],
                "docs"
            ),
            None
        );
        assert_eq!(
            chain_of(&[alias("loop", "back"), alias("back", "loop")], "loop"),
            None
        );
    }
}
