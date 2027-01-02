//! Tests for what is reported and what a library has to declare.

use super::*;
use rinx_ast::{
    AdmonitionKind, EntityFlow, EntityFlowSource, EntityId, EntitySequence, EntitySequenceSource,
    NonEmptyVector, Uml, UmlSource,
};
use test_support::{Bundled, codes, document, download, image, lines, nothing_bundled, span_on};

#[test]
fn test_undeclared_assets_accepts_what_the_site_bundles() {
    // Given
    let doc = document(
        "index.rst",
        vec![
            Node::directive(Directive::Image(Box::new(image("logo.png", 1)))),
            Node::paragraph(vec![download("a.csv", 2)]),
        ],
    );
    let bundled = Bundled {
        images: vec!["logo.png"],
        downloads: vec!["a.csv"],
    };

    // When / Then
    assert!(undeclared_assets(&doc, &bundled).is_empty());
}

#[test]
fn test_undeclared_assets_reports_each_at_its_construct() {
    // Given
    let doc = document(
        "guide/intro.rst",
        vec![
            Node::directive(Directive::Image(Box::new(image("logo.png", 1)))),
            Node::paragraph(vec![download("a.csv", 3)]),
        ],
    );

    // When
    let found = undeclared_assets(&doc, &nothing_bundled());

    // Then
    assert_eq!(
        codes(&found),
        [
            DiagnosticCode::ImageUndeclared,
            DiagnosticCode::DownloadUndeclared
        ]
    );
    assert_eq!(lines(&found), [1, 3]);
    assert!(found[0].message.contains("guide/logo.png"), "{found:?}");
    assert!(found[0].message.contains("images attribute"), "{found:?}");
    assert!(found[1].message.contains("guide/a.csv"), "{found:?}");
    assert!(
        found[1].message.contains("downloads attribute"),
        "{found:?}"
    );
}

#[test]
fn test_undeclared_assets_does_not_take_an_image_for_a_download() {
    // Given — the same file, bundled only as a picture
    let doc = document(
        "index.rst",
        vec![Node::paragraph(vec![download("a.png", 1)])],
    );
    let bundled = Bundled {
        images: vec!["a.png"],
        downloads: Vec::new(),
    };

    // When
    let found = undeclared_assets(&doc, &bundled);

    // Then
    assert_eq!(codes(&found), [DiagnosticCode::DownloadUndeclared]);
}

#[test]
fn test_refused_assets_reports_each_at_its_construct_and_nothing_else_does() {
    // Given — a picture and a download above, whose namesakes the site bundles
    let doc = document(
        "guide/intro.rst",
        vec![
            Node::directive(Directive::Image(Box::new(image("../../logo.png", 1)))),
            Node::directive(Directive::Image(Box::new(image("../logo.png", 2)))),
            Node::paragraph(vec![download("/../a.csv", 3), download("/a.csv", 4)]),
        ],
    );
    let bundled = Bundled {
        images: vec!["logo.png"],
        downloads: vec!["a.csv"],
    };

    // When
    let found = refused_assets(&doc, &|_| false);

    // Then
    assert_eq!(
        codes(&found),
        [
            DiagnosticCode::ImageAboveSourceRoot,
            DiagnosticCode::DownloadAboveSourceRoot
        ]
    );
    assert_eq!(lines(&found), [1, 3]);
    assert!(
        found[0].message.starts_with("image '../../logo.png': "),
        "{found:?}"
    );
    assert!(undeclared_assets(&doc, &bundled).is_empty());
}

#[test]
fn test_refused_assets_leaves_out_what_the_build_reaches() {
    // Given — pages one folder below the root of their build
    let doc = document(
        "index.rst",
        vec![Node::paragraph(vec![
            download("../a.csv", 1),
            download("../../a.csv", 2),
        ])],
    );

    // When
    let found = refused_assets(&doc, &|above| above.path() == Path::new("../a.csv"));

    // Then
    assert_eq!(lines(&found), [2]);
}

#[test]
fn test_undeclared_assets_call_a_file_of_a_module_as_it_is_written() {
    // Given
    let doc = document(
        "index.rst",
        vec![
            Node::directive(Directive::Image(Box::new(image("extdocs:/a.png", 1)))),
            Node::directive(Directive::Image(Box::new(image("extdocs:/b.png", 2)))),
            Node::paragraph(vec![download("typo:/a.csv", 3)]),
        ],
    );
    let bundled = Bundled {
        images: vec!["_external/extdocs/a.png"],
        downloads: Vec::new(),
    };

    // When
    let found = undeclared_assets(&doc, &bundled);

    // Then
    assert_eq!(lines(&found), [2, 3]);
    assert!(found[0].message.starts_with("image extdocs:/b.png was not"));
    assert!(found[0].message.ends_with("images attribute"));
    assert!(found[0].files.is_empty());
    assert!(found[1].message.contains("no downloads of a module 'typo'"));
}

#[test]
fn test_refused_assets_tell_how_to_name_a_file_of_a_module() {
    // Given
    let doc = document(
        "index.md",
        vec![
            Node::directive(Directive::Image(Box::new(image(
                "/_external/extdocs/a.png",
                1,
            )))),
            Node::paragraph(vec![download("external/extdocs+/a.csv", 2)]),
        ],
    );

    // When — whatever else the project reaches
    let found = refused_assets(&doc, &|_| true);

    // Then
    assert_eq!(
        codes(&found),
        [
            DiagnosticCode::ImageUndeclared,
            DiagnosticCode::DownloadUndeclared
        ]
    );
    assert!(found[0].message.ends_with("write 'extdocs:/a.png'"));
    assert!(found[1].message.ends_with("write 'extdocs:/a.csv'"));
}

#[test]
fn test_disabled_diagrams_reports_each_diagram_at_its_own_line() {
    // Given — one at top level and one nested in an admonition
    let uml = |source, line| {
        let mut uml = Uml::new(source, "A -> B".to_string());
        uml.span = Some(span_on(line));
        Node::directive(Directive::Uml(Box::new(uml)))
    };
    let doc = document(
        "index.rst",
        vec![
            uml(UmlSource::PlantUml, 1),
            Node::directive(Directive::Admonition {
                kind: AdmonitionKind::Note,
                title: None,
                collapsible: None,
                body: vec![uml(UmlSource::Uml, 7)],
                classes: Vec::new(),
                name: None,
            }),
        ],
    );

    // When
    let found = disabled_diagrams(&doc);

    // Then
    assert_eq!(lines(&found), [1, 7]);
    assert_eq!(
        codes(&found),
        [
            DiagnosticCode::UmlDiagramsDisabled,
            DiagnosticCode::UmlDiagramsDisabled
        ]
    );
    assert!(found[0].message.contains("diagrams = True"), "{found:?}");
}

#[test]
fn test_disabled_diagrams_reports_generated_pictures_under_their_own_codes() {
    // Given — a flowchart and a sequence diagram are compiled by the same
    // action a written diagram is
    let sequence = EntitySequence::new(
        EntitySequenceSource::NeedSequence,
        NonEmptyVector::single(EntityId::new("COMP_UI").unwrap()),
        NonEmptyVector::single("sends".to_string()),
    );
    let doc = document(
        "index.rst",
        vec![
            Node::directive(Directive::EntityFlow(Box::new(EntityFlow::new(
                EntityFlowSource::EntityFlow,
            )))),
            Node::directive(Directive::EntitySequence(Box::new(sequence))),
        ],
    );

    // When
    let found = disabled_diagrams(&doc);

    // Then
    assert_eq!(
        codes(&found),
        [
            DiagnosticCode::EntityFlowDiagramsDisabled,
            DiagnosticCode::EntitySequenceDiagramsDisabled
        ]
    );
    assert!(found[1].message.starts_with("needsequence:"), "{found:?}");
}

#[test]
fn test_disabled_diagrams_finds_nothing_in_a_document_without_one() {
    // Given
    let doc = document("index.rst", vec![Node::paragraph(Vec::new())]);

    // When / Then
    assert!(disabled_diagrams(&doc).is_empty());
}

#[test]
fn test_required_declarations_lists_what_the_checks_would_ask_for() {
    // Given — an image, a download and a diagram nested in an admonition
    let doc = document(
        "guide/index.rst",
        vec![
            Node::directive(Directive::Image(Box::new(image("logo.png", 1)))),
            Node::paragraph(vec![download("https://example.org/a.csv", 2)]),
            Node::paragraph(vec![download("a.csv", 3)]),
            Node::directive(Directive::Admonition {
                kind: AdmonitionKind::Note,
                title: None,
                collapsible: None,
                body: vec![Node::directive(Directive::Uml(Box::new(Uml::new(
                    UmlSource::PlantUml,
                    "A -> B".to_string(),
                ))))],
                classes: Vec::new(),
                name: None,
            }),
        ],
    );

    // When
    let required = required_declarations(&doc);

    // Then
    assert_eq!(
        required.images,
        BTreeSet::from([PathBuf::from("guide/logo.png")])
    );
    assert_eq!(
        required.downloads,
        BTreeSet::from([PathBuf::from("guide/a.csv")])
    );
    assert!(required.diagrams);
}

#[test]
fn test_required_declarations_of_a_plain_document_is_empty() {
    // Given
    let doc = document("index.rst", vec![Node::paragraph(Vec::new())]);

    // When / Then
    assert_eq!(required_declarations(&doc), RequiredDeclarations::default());
}
