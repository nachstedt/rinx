//! A list of definitions with the class `glossary`, which is a glossary.

use rinx_ast::{
    DefinitionListItem, Directive, GlossaryEntry, GlossaryTerm, Node, TermName, inline_plain_text,
};
use rinx_markdown::{Attribute, AttributeName};

/// The class that makes a list of definitions a glossary.
const CLASS: &str = "glossary";

/// The glossary that `node` becomes under `classes`: a list of definitions
/// under [`CLASS`], as in MyST-Parser. `None` for any other. The list loses its
/// items to it.
pub(super) fn glossary_of(node: &mut Node, classes: &[String]) -> Option<Node> {
    let Node::DefinitionList { items, .. } = node else {
        return None;
    };
    if !classes.iter().any(|class| class == CLASS) {
        return None;
    }
    let entries = std::mem::take(items).into_iter().map(entry_of).collect();
    Some(Node::Directive {
        directive: Directive::Glossary {
            entries,
            sorted: false,
        },
        block: None,
    })
}

/// The entry that `item` is, whose definitions become one: those of a
/// glossary's term are not told apart.
fn entry_of(item: DefinitionListItem) -> GlossaryEntry {
    let mut definition = item.definition;
    definition.extend(item.further_definitions.into_iter().flatten());
    GlossaryEntry {
        terms: vec![GlossaryTerm {
            name: TermName::new(&inline_plain_text(&item.term)),
            text: item.term,
            sorted_as_shown: false,
            index_key: None,
            block: item.block,
        }],
        definition,
    }
}

/// Whether `attribute` gives a class that is not [`CLASS`], of which a glossary
/// has none.
pub(super) fn names_other_class(attribute: &Attribute) -> bool {
    matches!(attribute.name, AttributeName::Class)
        && attribute
            .value
            .split_whitespace()
            .any(|class| class != CLASS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::InlineNode;
    use rinx_markdown::{ZeroBasedPosition, ZeroBasedSpan};

    fn paragraph(text: &str) -> Node {
        Node::Paragraph {
            content: vec![InlineNode::Text(text.to_string())],
            classes: vec![],
            block: None,
        }
    }

    fn item() -> DefinitionListItem {
        DefinitionListItem {
            term: vec![
                InlineNode::Text("a ".to_string()),
                InlineNode::Emphasis(vec![InlineNode::Text("b".to_string())]),
            ],
            definition: vec![paragraph("c")],
            further_definitions: vec![vec![paragraph("d")]],
            block: None,
        }
    }

    #[test]
    fn test_glossary_of_takes_a_list_with_the_class_alone() {
        // Given
        let list = || Node::DefinitionList {
            items: vec![item()],
            classes: vec![],
        };
        let classes = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();

        // When / Then
        assert_eq!(glossary_of(&mut list(), &classes(&["a"])), None);
        assert_eq!(glossary_of(&mut paragraph("x"), &classes(&[CLASS])), None);
        assert!(matches!(
            glossary_of(&mut list(), &classes(&["a", CLASS])),
            Some(Node::Directive {
                directive: Directive::Glossary { entries, sorted: false },
                ..
            }) if entries == [entry_of(item())]
        ));
    }

    #[test]
    fn test_entry_of_names_the_term_by_its_text_and_joins_the_definitions() {
        // When
        let entry = entry_of(item());

        // Then
        assert_eq!(entry.terms[0].name.as_str(), "a b");
        assert_eq!(entry.terms[0].text, item().term);
        assert_eq!(entry.definition, [paragraph("c"), paragraph("d")]);
    }

    #[test]
    fn test_names_other_class_looks_at_each_of_them() {
        // Given
        let start = ZeroBasedPosition { line: 0, column: 0 };
        let span = ZeroBasedSpan { start, end: start };
        let attribute = |name, value: &str| Attribute {
            name,
            value: value.to_string(),
            span,
            value_span: span,
        };

        // When / Then
        for (value, expected) in [("glossary", false), ("a", true), ("glossary a", true)] {
            let given = attribute(AttributeName::Class, value);
            assert_eq!(names_other_class(&given), expected, "{value}");
        }
        assert!(!names_other_class(&attribute(AttributeName::Id, "a")));
    }
}
