//! Tests for the ids of labels and inline targets, and for those that a section
//! shares with them.

use super::test_support::{heading, label, paragraph, section_ids, target_id};
use super::*;
use crate::admonition_kind::AdmonitionKind;

#[test]
fn test_a_label_written_before_a_section_of_its_name_keeps_the_id() {
    // Given
    let nodes = vec![label("setup"), paragraph(), heading("Setup")];

    // When / Then
    assert_eq!(target_id(&nodes, "setup"), "setup");
    assert_eq!(section_ids(&nodes), ["setup-1"]);
}

#[test]
fn test_a_section_written_before_a_label_of_its_title_keeps_the_id() {
    // Given
    let nodes = vec![heading("Setup"), label("setup"), paragraph()];

    // When / Then
    assert_eq!(section_ids(&nodes), ["setup"]);
    assert_eq!(target_id(&nodes, "setup"), "setup-1");
}

#[test]
fn test_a_label_nested_in_a_directive_takes_its_id_in_document_order() {
    // Given
    let nodes = vec![
        Node::directive(Directive::Admonition {
            kind: AdmonitionKind::Note,
            title: None,
            collapsible: None,
            body: vec![label("setup")],
            classes: Vec::new(),
            name: None,
        }),
        heading("Setup"),
    ];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    assert_eq!(anchors.target(&TargetName::new("setup")), "setup");
    assert_eq!(anchors.sections()[&1].as_str(), "setup-1");
    assert!(anchors.needs_anchor(&TargetName::new("setup")));
}

#[test]
fn test_a_label_chained_to_a_destination_takes_no_id() {
    // Given — the section below would otherwise give way to it
    let nodes = vec![
        label("setup"),
        Node::Target {
            name: TargetName::new("site").into(),
            destination: Some(crate::LinkDestination::Uri("https://a.example".to_string())),
            block: None,
        },
        heading("Setup"),
    ];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    assert_eq!(anchors.sections()[&2].as_str(), "setup");
    assert!(!anchors.needs_anchor(&TargetName::new("setup")));
}

#[test]
fn test_an_anonymous_target_between_a_label_and_its_section_keeps_them_together() {
    // Given
    let nodes = vec![
        label("sec"),
        Node::AnonymousTarget {
            destination: None,
            block: None,
        },
        heading("Sec"),
    ];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    assert_eq!(anchors.sections()[&2].as_str(), "sec");
    assert!(!anchors.needs_anchor(&TargetName::new("sec")));
}

#[test]
fn test_a_section_shares_the_id_of_a_label_directly_above_it() {
    // Given — a chain of labels, one spelling the title.
    let nodes = vec![label("sec"), label("intro"), heading("Sec")];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    assert_eq!(anchors.sections()[&2].as_str(), "sec");
    assert!(!anchors.needs_anchor(&TargetName::new("sec")));
    assert!(anchors.needs_anchor(&TargetName::new("intro")));
    assert_eq!(anchors.target(&TargetName::new("intro")), "intro");
}

#[test]
fn test_a_section_shares_the_suffixed_id_of_a_label_directly_above_it() {
    // Given — an earlier section of the same title took the plain id.
    let nodes = vec![heading("Setup"), label("setup"), heading("Setup")];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    assert_eq!(section_ids(&nodes), ["setup", "setup-1"]);
    assert_eq!(anchors.target(&TargetName::new("setup")), "setup-1");
    assert!(!anchors.needs_anchor(&TargetName::new("setup")));
}

#[test]
fn test_a_comment_ends_a_label_chain() {
    // Given
    let nodes = vec![label("sec"), Node::Comment, heading("Sec")];

    // When / Then
    assert_eq!(section_ids(&nodes), ["sec-1"]);
}

#[test]
fn test_a_label_defined_twice_keeps_the_id_of_its_first_definition() {
    // Given — the second stands above a section of its name.
    let nodes = vec![label("sec"), paragraph(), label("sec"), heading("Sec")];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    assert_eq!(anchors.target(&TargetName::new("sec")), "sec");
    assert_eq!(anchors.sections()[&3].as_str(), "sec-1");
    assert!(anchors.needs_anchor(&TargetName::new("sec")));
}

#[test]
fn test_an_external_target_takes_no_id() {
    // Given
    let nodes = vec![
        Node::Target {
            name: TargetName::new("setup").into(),
            destination: Some(crate::LinkDestination::Uri("https://a.example".into())),
            block: None,
        },
        heading("Setup"),
    ];

    // When / Then
    assert_eq!(section_ids(&nodes), ["setup"]);
}

#[test]
fn test_a_label_is_spelled_as_docutils_spells_an_id() {
    // Given — the last leaves nothing of its name
    let nodes = vec![
        label("My label"),
        paragraph(),
        label("foo_bar"),
        paragraph(),
        label("3.4-changes"),
        paragraph(),
        label("\u{6587}"),
    ];

    // When / Then
    assert_eq!(target_id(&nodes, "my label"), "my-label");
    assert_eq!(target_id(&nodes, "foo_bar"), "foo-bar");
    assert_eq!(target_id(&nodes, "3.4-changes"), "changes");
    assert_eq!(target_id(&nodes, "\u{6587}"), "target-1");
}

#[test]
fn test_labels_spelled_as_one_id_are_numbered() {
    // Given
    let nodes = vec![label("foo_bar"), label("foo-bar"), label("foo bar")];

    // When / Then
    assert_eq!(target_id(&nodes, "foo_bar"), "foo-bar");
    assert_eq!(target_id(&nodes, "foo-bar"), "foo-bar-1");
    assert_eq!(target_id(&nodes, "foo bar"), "foo-bar-2");
}

#[test]
fn test_a_section_shares_the_id_of_a_label_spelled_like_its_title() {
    // Given — two names, one id
    let nodes = vec![label("getting_started"), heading("Getting Started")];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    assert_eq!(anchors.sections()[&1].as_str(), "getting-started");
    assert!(!anchors.needs_anchor(&TargetName::new("getting_started")));
}

#[test]
fn test_a_label_and_a_section_leaving_no_id_stay_apart() {
    // Given — neither name holds a character an id may hold
    let nodes = vec![label("\u{6587}"), heading("\u{6587}")];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then
    assert_eq!(anchors.target(&TargetName::new("\u{6587}")), "target-1");
    assert_eq!(anchors.sections()[&1].as_str(), "section-1");
    assert!(anchors.needs_anchor(&TargetName::new("\u{6587}")));
}

#[test]
fn test_target_is_the_name_for_one_the_document_does_not_define() {
    // Given / When / Then
    assert_eq!(target_id(&[], "my label"), "my label");
}

#[test]
fn test_an_inline_target_takes_its_id_before_the_section_it_titles() {
    // Given
    let inline = |text: &str| InlineNode::InternalTarget {
        text: text.to_string(),
        name: TargetName::new(text).into(),
    };
    let nodes = vec![
        Node::Heading {
            slug: None,
            name: None,
            level: 2,
            text: vec![inline("The Setup")],
            block: None,
            classes: Vec::new(),
        },
        Node::paragraph(vec![inline("the setup"), inline("the  set-up!")]),
    ];

    // When
    let anchors = DocumentAnchors::of(&nodes);

    // Then — spelled as docutils spells an id; the name written again
    // keeps its first
    assert_eq!(anchors.target(&TargetName::new("the setup")), "the-setup");
    assert_eq!(
        anchors.target(&TargetName::new("the set-up!")),
        "the-set-up"
    );
    assert_eq!(anchors.sections()[&0].as_str(), "the-setup-1");
}
