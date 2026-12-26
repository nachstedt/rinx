//! What attributes on a line of their own make of the block below them.

use rinx_ast::{
    Directive, Enumerator, EnumeratorFormat, EnumeratorSequence, InlineNode, Node, TargetName,
};

use super::test_support::{extended, extended_reported, text};

/// The one node of `source`, read with every extension.
fn only(source: &str) -> Node {
    let mut nodes = extended(source);
    assert_eq!(nodes.len(), 1, "{nodes:?}");
    nodes.remove(0)
}

/// The classes of the last block of `source`.
fn classes_of_last(source: &str) -> Vec<String> {
    match extended(source).pop() {
        Some(
            Node::Paragraph { classes, .. }
            | Node::Heading { classes, .. }
            | Node::BlockQuote { classes, .. }
            | Node::BulletList { classes, .. }
            | Node::EnumeratedList { classes, .. }
            | Node::DefinitionList { classes, .. }
            | Node::Table { classes, .. },
        ) => classes,
        Some(Node::Directive { directive, .. }) => match directive {
            Directive::CodeBlock(code) => code.classes,
            Directive::Container { classes, .. } | Directive::Table { classes, .. } => classes,
            directive => panic!("one with classes: {directive:?}"),
        },
        node => panic!("one with classes: {node:?}"),
    }
}

#[test]
fn test_each_kind_of_block_gets_the_classes_above_it() {
    // Given
    let blocks = [
        ("a\n", ""),
        ("# a\n", ""),
        ("a\n===\n", ""),
        ("> a\n", ""),
        ("- a\n", ""),
        ("1. a\n", ""),
        ("a\n: b\n", "simple myst "),
        ("|a|\n|-|\n", ""),
        ("```c\na\n```\n", ""),
        ("```\na\n```\n", ""),
        ("    a\n", ""),
    ];

    for (block, own) in blocks {
        // When
        let directly = classes_of_last(&format!("{{.b .c}}\n{{.d}}\n{block}"));
        let apart = classes_of_last(&format!("{{.b}}\n\n{{class=\"c d\"}}\n\n{block}"));

        // Then
        assert_eq!(directly.join(" "), format!("{own}b c d"), "{block}");
        assert_eq!(apart, directly, "{block}");
    }
}

#[test]
fn test_the_name_of_a_container_comes_behind_the_classes_above_it() {
    // Given / When / Then
    assert_eq!(classes_of_last("{.b}\n:::a\nc\n:::\n"), ["b", "a"]);
}

#[test]
fn test_an_id_is_a_target_above_the_block() {
    // When / Then
    for block in ["c\n", "# c\n", "> c\n", "|c|\n|-|\n", "- c\n"] {
        let nodes = extended(&format!("{{#x}}\n{{id=\"A b\"}}\n{block}"));
        let Node::Target {
            name,
            destination: None,
            ..
        } = &nodes[0]
        else {
            panic!("a target: {nodes:?}");
        };
        assert_eq!(*name.value(), TargetName::new("a b"), "{block}");
        assert_eq!(nodes[1..], extended(block), "{block}");
    }
}

#[test]
fn test_code_gets_the_lines_the_attributes_say() {
    // Given
    let code = |attributes: &str| match only(&format!("{attributes}\n```c\na\nb\nc\n```\n")) {
        Node::Directive { directive, .. } => match directive {
            Directive::CodeBlock(code) => {
                let lines: Vec<_> = code.emphasize_lines.iter().map(|line| line.get()).collect();
                (
                    code.linenos,
                    code.lineno_start.map(std::num::NonZero::get),
                    lines,
                )
            }
            directive => panic!("code: {directive:?}"),
        },
        node => panic!("code: {node:?}"),
    };

    // When / Then
    assert_eq!(
        code("{lineno-start=5 emphasize-lines=\"1,3-\"}"),
        (true, Some(5), vec![1, 3])
    );
    assert_eq!(code("{lineno-start=0}"), (false, None, vec![]));
    assert_eq!(code("{emphasize-lines=\"2,9\"}"), (false, None, vec![2]));
}

#[test]
fn test_a_numbered_list_counts_as_the_attributes_say() {
    // Given
    let start = |source: &str| match only(source) {
        Node::EnumeratedList { start, .. } => start,
        node => panic!("a numbered list: {node:?}"),
    };
    let format = EnumeratorFormat::RightParen;
    let expected = |sequence, ordinal| {
        Enumerator::new(sequence, format, ordinal).expect("the sequence has the number")
    };

    for (attributes, enumerator) in [
        (
            "{style=lower-roman}",
            expected(EnumeratorSequence::LowerRoman, 2),
        ),
        (
            "{start=4 style=upper-alpha}",
            expected(EnumeratorSequence::UpperAlpha, 4),
        ),
        ("{start=9}", expected(EnumeratorSequence::Arabic, 9)),
        ("{style=disc}", expected(EnumeratorSequence::Arabic, 2)),
        (
            "{start=27 style=lower-alpha}",
            expected(EnumeratorSequence::Arabic, 27),
        ),
    ] {
        // When / Then
        assert_eq!(
            start(&format!("{attributes}\n2) a\n")),
            enumerator,
            "{attributes}"
        );
    }
}

#[test]
fn test_a_quote_gets_an_attribution_with_markup() {
    // Given / When
    let node = only("{attribution=\"a *b*\"}\n> c\n");

    // Then
    let Node::BlockQuote { attribution, .. } = node else {
        panic!("a quote: {node:?}");
    };
    assert_eq!(
        attribution,
        Some(vec![text("a "), InlineNode::Emphasis(vec![text("b")])])
    );
}

#[test]
fn test_what_an_attribute_does_not_change_is_reported_at_it() {
    // Given
    let unused = |line, column| ("attribute.unused", line, column);
    let invalid = |line, column| ("attribute.invalid-value", line, column);
    for (source, expected) in [
        ("{.a b=c}\nd\n", vec![unused(1, 5)]),
        ("> {onclick=c}\n> d\n", vec![unused(1, 4)]),
        ("{.a}\n\n{#b}\n", vec![unused(1, 2), unused(3, 2)]),
        ("- {.a}\n\nb\n", vec![unused(1, 4)]),
        ("{.a}\n% b\n", vec![unused(1, 2)]),
        ("{.a}\n(b)=\n# c\n", vec![unused(1, 2)]),
        ("{.a}\n$$b$$\n", vec![unused(1, 2)]),
        ("{.a}\n<div>\n", vec![unused(1, 2)]),
        ("{.a}\n```{note}\nb\n```\n", vec![unused(1, 2)]),
        ("{.a}\n> [!NOTE]\n> b\n", vec![unused(1, 2)]),
        ("{lineno-start=a}\n```c\nb\n```\n", vec![invalid(1, 2)]),
        ("{emphasize-lines=7}\n```c\nb\n```\n", vec![invalid(1, 2)]),
        (
            "{start=a style=b}\n1. c\n",
            vec![invalid(1, 2), invalid(1, 10)],
        ),
        (
            "{attribution=\"a [b](javascript:c)\"}\n> d\n",
            vec![("link.refused-destination", 1, 21)],
        ),
    ] {
        // When / Then
        assert_eq!(extended_reported(source), expected, "{source}");
    }
}

#[test]
fn test_a_label_used_twice_is_reported_at_the_attribute() {
    // Given / When / Then
    assert_eq!(
        extended_reported("(a)=\n\nb\n\n{#a}\nc\n"),
        [("target.duplicate-name", 5, 3)]
    );
}

#[test]
fn test_a_table_in_its_directive_keeps_its_attributes() {
    // Given
    let table = "|a|\n|-|\n";

    for source in [
        format!("```{{table}} t\n:class: x\n\n{{#n}}\n{{.b}}\n{table}```\n"),
        format!("```{{table}} t\n:class: x\n{{#n .b}}\n{table}```\n"),
    ] {
        // When
        let nodes = extended(&source);

        // Then
        assert!(
            matches!(&nodes[0], Node::Target { name, .. } if name.value().as_str() == "n"),
            "{nodes:?}"
        );
        assert_eq!(nodes.len(), 2);
        assert_eq!(classes_of_last(&source), ["x", "b"]);
        assert_eq!(extended_reported(&source), []);
    }
}

#[test]
fn test_the_id_above_a_caption_is_above_the_figure_and_its_class_reported() {
    // Given
    let source = "```{figure} a.png\n{#b .c}\nd\n\n{.e}\nf\n```\n";

    // When
    let nodes = extended(source);

    // Then
    let [Node::Target { .. }, Node::Directive { directive, .. }] = &nodes[..] else {
        panic!("a target and a figure: {nodes:?}");
    };
    let Directive::Figure(figure) = directive else {
        panic!("a figure: {directive:?}");
    };
    assert_eq!(figure.caption, Some(vec![text("d")]));
    assert!(matches!(&figure.legend[..], [Node::Paragraph { classes, .. }] if classes == &["e"]));
    assert_eq!(extended_reported(source), [("attribute.unused", 2, 1)]);
}

#[test]
fn test_a_list_of_definitions_with_the_class_glossary_is_a_glossary() {
    // Given
    let source = "{#x .glossary .b start=1}\na *b*\n: c\n: d\n\ne\n: f\n";

    // When
    let nodes = extended(source);
    let reported = extended_reported(source);

    // Then — its terms are those a `{term}` leads to
    let [Node::Target { .. }, Node::Directive { directive, .. }] = &nodes[..] else {
        panic!("a target and a glossary: {nodes:?}");
    };
    let Directive::Glossary { entries, sorted } = directive else {
        panic!("a glossary: {directive:?}");
    };
    let names = entries.iter().map(|entry| entry.terms[0].name.as_str());
    assert_eq!(names.collect::<Vec<_>>(), ["a b", "e"]);
    assert_eq!(entries[0].definition.len(), 2);
    assert!(!sorted);
    assert_eq!(
        reported,
        [("attribute.unused", 1, 15), ("attribute.unused", 1, 18)]
    );
}
