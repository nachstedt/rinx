//! Tests for the ids of sections and rubrics, and for slugs.

use super::test_support::{heading, label, paragraph, section_ids};
use super::*;

#[test]
fn test_allocate_section_ids_keys_by_node_index() {
    // Given — a paragraph between the headings, so the indices are not
    // simply 0 and 1.
    let nodes = vec![heading("Guide"), paragraph(), heading("Getting Started")];

    // When
    let ids = allocate_section_ids(&nodes);

    // Then
    assert_eq!(ids.len(), 2);
    assert_eq!(ids[&0].as_str(), "guide");
    assert_eq!(ids[&2].as_str(), "getting-started");
}

#[test]
fn test_allocate_section_ids_disambiguates_repeated_titles() {
    // Given — the case where a title-keyed map would silently collide.
    let nodes = vec![heading("Overview"), heading("Overview")];

    // When / Then
    assert_eq!(section_ids(&nodes), ["overview", "overview-1"]);
}

#[test]
fn test_a_section_is_identified_by_its_written_name() {
    // Given
    let nodes = vec![Node::Heading {
        slug: None,
        level: 2,
        name: Some("What's new".to_string()),
        text: vec![InlineNode::Text("What\u{2019}s new".to_string())],
        block: None,
        classes: Vec::new(),
    }];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    assert_eq!(anchors.sections()[&0].as_str(), "what-s-new");
    assert!(
        anchors
            .sections_by_title(&nodes)
            .contains_key(&TargetName::new("what's new"))
    );
}

#[test]
fn test_sections_by_title_lists_every_section_of_a_title() {
    // Given
    let nodes = vec![
        heading("Usage"),
        heading("Getting Started"),
        heading("Usage"),
    ];

    // When
    let by_title = DocumentAnchors::of(&nodes).sections_by_title(&nodes);

    // Then
    let ids = |title: &str| -> Vec<&str> {
        by_title[&TargetName::new(title)]
            .iter()
            .map(SectionId::as_str)
            .collect()
    };
    assert_eq!(ids("usage"), ["usage", "usage-1"]);
    assert_eq!(ids("getting started"), ["getting-started"]);
}

/// A rubric called `title`, as a heading of Markdown in a quote is one.
fn quoted_rubric(title: &str, is_heading: bool) -> Node {
    Node::BlockQuote {
        content: vec![Node::directive(Directive::Rubric(Box::new(Rubric {
            title: vec![InlineNode::Text(title.to_string())],
            heading_level: None,
            classes: Vec::new(),
            name: None,
            implicit_name: is_heading.then(|| title.to_string()),
            slug: None,
            span: None,
        })))],
        attribution: None,
        block: None,
        classes: Vec::new(),
    }
}

/// The id of the rubric in `quote`, one of the nodes of `anchors`.
fn rubric_id<'a>(anchors: &'a DocumentAnchors, quote: &Node) -> Option<&'a str> {
    let Node::BlockQuote { content, .. } = quote else {
        panic!("a quote: {quote:?}");
    };
    let Node::Directive {
        directive: Directive::Rubric(rubric),
        ..
    } = &content[0]
    else {
        panic!("a rubric: {content:?}");
    };
    anchors.rubric(rubric).map(SectionId::as_str)
}

#[test]
fn test_a_rubric_made_of_a_heading_takes_its_id_in_document_order() {
    // Given
    let nodes = vec![
        quoted_rubric("Usage", true),
        heading("Usage"),
        quoted_rubric("Usage", true),
        quoted_rubric("Usage", false),
    ];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    assert_eq!(rubric_id(&anchors, &nodes[0]), Some("usage"));
    assert_eq!(anchors.sections()[&1].as_str(), "usage-1");
    assert_eq!(rubric_id(&anchors, &nodes[2]), Some("usage-2"));
    assert_eq!(rubric_id(&anchors, &nodes[3]), None);
    assert_eq!(rubric_id(&anchors, &nodes[2].clone()), None, "a copy");
}

#[test]
fn test_a_slug_is_an_anchor_unless_something_has_its_id() {
    // Given
    let heading = |title: &str, slug: &str, in_page: bool| Node::Heading {
        level: 1,
        name: None,
        text: vec![InlineNode::Text(title.to_string())],
        slug: HeadingSlug::new(slug, in_page),
        block: None,
        classes: Vec::new(),
    };
    let nested = Node::BlockQuote {
        content: vec![heading("In", "in", false)],
        attribution: None,
        block: None,
        classes: Vec::new(),
    };
    let nodes = vec![
        heading("One", "one", true),
        heading("Two", "2", true),
        heading("Three", "four", true),
        heading("Four", "3", false),
        nested,
    ];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    let needs = |slug: &str| {
        let slug = HeadingSlug::new(slug, true).expect("a slug");
        anchors.slug_needs_anchor(&slug)
    };
    assert_eq!(
        ["one", "2", "four", "3", "in"].map(needs),
        [false, true, false, false, false]
    );
    assert_eq!(anchors.allocator().allocate("2"), "2-1");
}

/// A module whose content is `body`.
fn module(body: Vec<Node>) -> Node {
    Node::directive(Directive::DomainObject {
        object: crate::DomainObjectBody::PyModule {
            name: "pkg".to_string(),
            options: crate::ModuleOptions::default(),
            body,
        },
    })
}

#[test]
fn test_a_heading_in_a_domain_object_takes_its_id_in_document_order() {
    // Given — one in a module, one deeper, and one after both of the same title
    let nodes = vec![
        heading("Guide"),
        module(vec![
            label("usage"),
            heading("Usage"),
            module(vec![heading("Usage")]),
        ]),
        heading("Usage"),
    ];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    let ids: Vec<&str> = anchors
        .section_headings(&nodes)
        .iter()
        .map(|(_, id)| id.as_str())
        .collect();
    assert_eq!(ids, ["guide", "usage", "usage-1", "usage-2"]);
    assert!(!anchors.needs_anchor(&TargetName::new("usage")));
    assert_eq!(anchors.sections().len(), 2, "only those at the top level");
    assert_eq!(anchors.section(&nodes[2]), anchors.sections().get(&2));
    assert_eq!(
        anchors.sections_by_title(&nodes)[&TargetName::new("usage")].len(),
        3
    );
}

#[test]
fn test_a_heading_where_none_may_stand_has_no_id() {
    // Given
    let quote = Node::BlockQuote {
        content: vec![heading("Lost"), module(vec![heading("Lost too")])],
        attribution: None,
        block: None,
        classes: Vec::new(),
    };
    let nodes = vec![quote, heading("Lost")];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    let headings = anchors.section_headings(&nodes);
    assert_eq!(headings.len(), 1);
    assert_eq!(headings[0].1.as_str(), "lost");
}
