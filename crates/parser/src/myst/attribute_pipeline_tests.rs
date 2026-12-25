//! What attributes in braces make of the markup they are written behind.

use rinx_ast::{
    AdvisoryTitle, HyperlinkTarget, ImageAlign, ImageOptions, InlineNode, LinkAttributes, Named,
    ResolvedLanguage, TargetName,
};

use super::test_support::{extended_inlines, extended_reported, parse_with, places, text};

/// The one node of `source`, a paragraph read with every extension.
fn only(source: &str) -> InlineNode {
    let mut nodes = extended_inlines(source);
    assert_eq!(nodes.len(), 1, "{nodes:?}");
    nodes.remove(0)
}

/// The image `source` is.
fn image(source: &str) -> ImageOptions {
    match only(source) {
        InlineNode::InlineImage(options) => *options,
        node => panic!("an image: {node:?}"),
    }
}

fn classes(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

fn target(name: &str) -> InlineNode {
    InlineNode::InternalTarget {
        text: String::new(),
        name: Named::unplaced(TargetName::new(name)),
    }
}

#[test]
fn test_a_span_is_its_content_with_the_classes() {
    // Given / When / Then
    assert_eq!(
        only("[a *b*]{.c .d class=\"e c\"}"),
        InlineNode::Span {
            content: vec![text("a "), InlineNode::Emphasis(vec![text("b")])],
            classes: classes(&["c", "d", "e"]),
        }
    );
    assert_eq!(extended_inlines("a [b]{}"), [text("a b")]);
}

#[test]
fn test_an_id_is_a_target_in_front_of_what_has_it() {
    // Given
    let code = InlineNode::Literal("a".to_string());
    let bold = InlineNode::Strong(vec![target("a b"), text("c")]);

    // When / Then
    assert_eq!(extended_inlines("`a`{#A}"), [target("a"), code]);
    assert_eq!(extended_inlines("[c]{#a}"), [target("a"), text("c")]);
    assert_eq!(extended_inlines("**[c]{id=\"A b\"}**"), [bold]);
    assert_eq!(extended_inlines("[c]{id=\" \"}"), [text("c")]);
}

#[test]
fn test_code_gets_classes_and_a_language() {
    // Given
    let code = |language: &str, names: &[&str]| InlineNode::Code {
        text: "a".to_string(),
        language: ResolvedLanguage::parse(language).expect("a language"),
        classes: classes(names),
        span: None,
    };

    // When / Then
    assert_eq!(only("`a`{.b}"), {
        let InlineNode::Code { text, classes, .. } = code("python", &["b"]) else {
            unreachable!()
        };
        InlineNode::Code {
            text,
            language: ResolvedLanguage::None,
            classes,
            span: None,
        }
    });
    for name in ["l", "lexer", "language"] {
        assert_eq!(only(&format!("`a`{{{name}=c}}")), code("c", &[]), "{name}");
    }
    assert_eq!(only("`a`{}"), InlineNode::Literal("a".to_string()));
}

#[test]
fn test_a_link_to_an_address_gets_all_of_its_attributes() {
    // Given
    let own = LinkAttributes {
        classes: classes(&["b"]),
        target: Some("_blank".to_string()),
        rel: Some("noopener nofollow".to_string()),
    };
    let attributes = "{.b target=_blank rel=\"noopener nofollow\" title=T}";

    // When
    let link = only(&format!("[a](https://a.org \"U\"){attributes}"));
    let autolink = only(&format!("<https://a.org>{attributes}"));

    // Then
    for node in [&link, &autolink] {
        let InlineNode::Hyperlink {
            target:
                HyperlinkTarget::Uri {
                    title, attributes, ..
                }
                | HyperlinkTarget::Autolink {
                    title, attributes, ..
                },
            ..
        } = node
        else {
            panic!("a link: {node:?}");
        };
        assert_eq!(*title, AdvisoryTitle::new("T"));
        assert_eq!(attributes.as_deref(), Some(&own));
    }
}

#[test]
fn test_a_link_into_the_project_gets_classes_and_a_title() {
    // Given / When
    for source in ["[a](b.md){.c title=T}", "<project:b.md>{.c title=T}"] {
        let node = only(source);

        // Then
        let InlineNode::MarkdownLink(link) = node else {
            panic!("a link: {node:?}");
        };
        assert_eq!(link.title, AdvisoryTitle::new("T"));
        assert_eq!(link.classes, ["c"]);
    }
}

#[test]
fn test_a_link_of_the_class_external_leads_to_its_address_as_written() {
    // Given / When
    let node = only("[a](b.md){.external}");

    // Then
    let InlineNode::Hyperlink {
        target: HyperlinkTarget::Uri { uri, .. },
        ..
    } = &node
    else {
        panic!("a link to an address: {node:?}");
    };
    assert_eq!(uri.as_str(), "b.md");
}

#[test]
fn test_an_image_gets_its_size_and_side() {
    // Given
    let shown = |options: &ImageOptions| {
        let width = options.width.as_ref().map(ToString::to_string);
        let height = options.height.as_ref().map(ToString::to_string);
        (width, height, options.align)
    };
    let some = |text: &str| Some(text.to_string());

    // When / Then
    assert_eq!(
        shown(&image("![a](b.png){w=10 h=2em a=center}")),
        (some("10"), some("2em"), Some(ImageAlign::Center))
    );
    assert_eq!(
        shown(&image("![a](b.png){width=\"50%\" height=3 align=left}")),
        (some("50%"), some("3"), Some(ImageAlign::Left))
    );
    let titled = image("![a](b.png \"U\"){.c title=T}");
    assert_eq!(titled.classes, ["c"]);
    assert_eq!(titled.title, AdvisoryTitle::new("T"));
}

#[test]
fn test_what_changes_nothing_is_reported_where_it_stands() {
    // Given
    let unused = |column| ("attribute.unused", 1, column);
    let invalid = |column| ("attribute.invalid-value", 1, column);

    // When / Then
    for (source, expected) in [
        ("[a]{b=c .d e=f}", vec![unused(5), unused(12)]),
        ("[a](b.md){target=x rel=y href=z}", {
            vec![unused(11), unused(20), unused(26)]
        }),
        (
            "[a](https://b.org){onclick=c style=d}",
            vec![unused(20), unused(30)],
        ),
        (
            "![a](b.png){src=c w=x h=\"5%\" a=top}",
            vec![invalid(19), invalid(23), invalid(30), unused(13)],
        ),
        ("`a`{l=\"\" width=1}", vec![invalid(5), unused(10)]),
        ("[a]{#b #c}", vec![unused(5)]),
        ("![a](b.png){w=1 width=2 w=3}", vec![unused(13), unused(17)]),
    ] {
        assert_eq!(extended_reported(source), expected, "{source}");
    }
}

#[test]
fn test_a_second_element_with_an_id_is_reported_at_it() {
    // Given / When / Then
    assert_eq!(
        extended_reported("(a)=\n[b]{#a}\n"),
        [("target.duplicate-name", 2, 6)]
    );
}

#[test]
fn test_attributes_are_read_in_what_an_interpreter_and_a_substitution_hold() {
    // Given
    let note = "```{note}\n[a]{b=c}\n```\n";
    let settings = "enable_extensions = [\"attrs_inline\", \"substitution\"]\n\
                    substitutions.a = \"[a]{.b}\"\n";

    // When
    let substituted = parse_with(settings, "x {{ a }}\n").document;

    // Then
    assert_eq!(extended_reported(note), [("attribute.unused", 2, 5)]);
    assert_eq!(places(&substituted.diagnostics), []);
    assert!(
        format!("{:?}", substituted.nodes).contains("Span"),
        "{substituted:?}"
    );
}

#[test]
fn test_attrs_image_reads_only_those_of_images() {
    // Given
    let settings = "enable_extensions = [\"attrs_image\"]\n";

    // When
    let read = parse_with(settings, "![a](b.png){.c} `d`{.e} [f]{.g}\n").document;

    // Then
    let shown = format!("{:?}", read.nodes);
    assert!(shown.contains("classes: [\"c\"]"), "{shown}");
    assert!(shown.contains("{.e} [f]{.g}"), "{shown}");
}
