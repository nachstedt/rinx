//! Tests for the images a document shows.

use super::*;
use rinx_ast::{AdmonitionKind, AssetUri, Figure, SubstitutionDefinition};
use test_support::{document, image, span_on};

#[test]
fn test_image_paths_resolve_against_the_document() {
    // Given
    let doc = document(
        "guide/intro.rst",
        vec![Node::directive(Directive::Image(Box::new(image(
            "images/logo.png",
            2,
        ))))],
    );

    // When
    let paths = image_paths(&doc, resolve_from_document);

    // Then
    assert_eq!(
        paths,
        [(PathBuf::from("guide/images/logo.png"), Some(span_on(2)))]
    );
}

#[test]
fn test_image_paths_skip_an_external_url() {
    // Given — nothing bundles it, so its absence is not a build failure
    let doc = document(
        "index.rst",
        vec![Node::directive(Directive::Image(Box::new(image(
            "https://example.com/logo.png",
            1,
        ))))],
    );

    // When / Then
    assert!(image_paths(&doc, resolve_from_document).is_empty());
}

#[test]
fn test_image_paths_find_a_figure_and_a_substitution_image() {
    // Given — a `.. |name| image::` names a real image too, used or not
    let doc = document(
        "index.rst",
        vec![
            Node::directive(Directive::Figure(Box::new(Figure::new(image(
                "logo.png", 1,
            ))))),
            Node::directive(Directive::SubstitutionDefinition(SubstitutionDefinition {
                name: "biohazard".to_string(),
                kind: SubstitutionKind::Image(Box::new(ImageOptions::new(AssetUri::new(
                    "biohazard.png",
                )))),
                span: Some(span_on(5)),
            })),
        ],
    );

    // When
    let paths = image_paths(&doc, resolve_from_document);

    // Then — the definition's own line stands in for the image's
    assert_eq!(
        paths,
        [
            (PathBuf::from("logo.png"), Some(span_on(1))),
            (PathBuf::from("biohazard.png"), Some(span_on(5))),
        ]
    );
}

/// An image of `uri` asking to be embedded.
fn embedding(uri: &str) -> ImageOptions {
    ImageOptions {
        loading: ImageLoading::Embed,
        ..ImageOptions::new(AssetUri::new(uri))
    }
}

#[test]
fn test_image_paths_find_an_image_in_a_text_at_any_depth() {
    // Given
    let inline = |uri, line| InlineNode::InlineImage(Box::new(image(uri, line)));
    let doc = document(
        "guide/intro.md",
        vec![
            Node::paragraph(vec![InlineNode::Strong(vec![inline("a.png", 1)])]),
            Node::Heading {
                slug: None,
                level: 1,
                name: None,
                text: vec![inline("a.png", 3), inline("https://e.example/b.png", 3)],
                block: None,
                classes: Vec::new(),
            },
        ],
    );

    // When
    let paths = image_paths(&doc, resolve_from_document);

    // Then
    let a = PathBuf::from("guide/a.png");
    assert_eq!(
        paths,
        [(a.clone(), Some(span_on(1))), (a, Some(span_on(3)))]
    );
}

#[test]
fn test_image_paths_find_a_substituted_image_once_where_it_is_defined() {
    // Given
    let source = "A |logo| and *text*.\n\n.. |logo| image:: logo.png\n\nMore |logo|\n";
    let ctx = rinx_parser::ParseCtx::default();
    let doc = rinx_parser::parse("page.rst", source, &ctx).document;

    // When
    let paths = image_paths(&doc, resolve_from_document);

    // Then
    let [(path, Some(span))] = paths.as_slice() else {
        panic!("one image at its place: {paths:?}");
    };
    assert_eq!(
        (path.as_path(), span.start.line),
        (Path::new("logo.png"), 3)
    );
}

#[test]
fn test_embedded_image_paths_find_an_image_in_a_text() {
    // Given
    let options = ImageOptions {
        loading: ImageLoading::Embed,
        ..image("logo.png", 1)
    };
    let text = vec![InlineNode::InlineImage(Box::new(options))];
    let doc = document("index.md", vec![Node::paragraph(text)]);

    // When / Then
    assert_eq!(embedded_image_paths(&doc), [PathBuf::from("logo.png")]);
}

#[test]
fn test_embedded_image_paths_resolve_against_the_document() {
    // Given
    let doc = document(
        "guide/intro.rst",
        vec![Node::directive(Directive::Image(Box::new(embedding(
            "logo.svg",
        ))))],
    );

    // When
    let paths = embedded_image_paths(&doc);

    // Then
    assert_eq!(paths, [PathBuf::from("guide/logo.svg")]);
}

#[test]
fn test_embedded_image_paths_skip_a_linked_image_and_an_external_url() {
    // Given — fetching a URL would make the build depend on the network
    let doc = document(
        "index.rst",
        vec![
            Node::directive(Directive::Image(Box::new(image("logo.svg", 1)))),
            Node::directive(Directive::Image(Box::new(embedding(
                "https://example.com/logo.png",
            )))),
        ],
    );

    // When / Then
    assert!(embedded_image_paths(&doc).is_empty());
}

#[test]
fn test_embedded_image_paths_find_a_figure_a_substitution_and_a_nested_image() {
    // Given — a `.. |name| image::` definition is a real image too, and
    // an admonition's body is reached only by a full walk
    let doc = document(
        "index.rst",
        vec![
            Node::directive(Directive::Figure(Box::new(Figure::new(embedding(
                "figure.svg",
            ))))),
            Node::directive(Directive::SubstitutionDefinition(SubstitutionDefinition {
                name: "logo".to_string(),
                kind: SubstitutionKind::Image(Box::new(embedding("logo.svg"))),
                span: None,
            })),
            Node::directive(Directive::Admonition {
                kind: AdmonitionKind::Note,
                title: None,
                collapsible: None,
                body: vec![Node::directive(Directive::Image(Box::new(embedding(
                    "nested.svg",
                ))))],
                classes: Vec::new(),
                name: None,
            }),
        ],
    );

    // When
    let paths = embedded_image_paths(&doc);

    // Then
    assert_eq!(
        paths,
        [
            PathBuf::from("figure.svg"),
            PathBuf::from("logo.svg"),
            PathBuf::from("nested.svg"),
        ]
    );
}

#[test]
fn test_embedded_image_paths_list_one_image_once() {
    // Given — the same picture embedded twice, spelled two ways
    let doc = document(
        "index.rst",
        vec![
            Node::directive(Directive::Image(Box::new(embedding("logo.svg")))),
            Node::directive(Directive::Image(Box::new(embedding("./logo.svg")))),
        ],
    );

    // When / Then — both resolve to the same project path
    assert_eq!(embedded_image_paths(&doc), [PathBuf::from("logo.svg")]);
}
