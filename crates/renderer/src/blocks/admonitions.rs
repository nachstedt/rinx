//! Admonition-family directive rendering: `note`/`warning`/etc.,
//! `versionadded`/`versionchanged`/`deprecated`, and `seealso`.

use rinx_ast::{InlineNode, Node};
use std::fmt::Write as _;

use crate::RenderCtx;
use crate::inline::render_inlines;

/// Renders an admonition directive (note, warning, hint, etc.) as HTML.
pub(super) fn render_admonition(
    html: &mut String,
    kind: rinx_ast::AdmonitionKind,
    title: Option<&[InlineNode]>,
    collapsible: Option<bool>,
    body: &[Node],
    ctx: &mut RenderCtx<'_>,
) {
    let kind_str = kind.as_str();

    let kind_escaped = html_escape::encode_text(kind_str);

    if let Some(open) = collapsible {
        let open_attr = if open { " open" } else { "" };
        let _ = writeln!(
            html,
            "<details class=\"admonition {kind_escaped}\"{open_attr}>"
        );
        html.push_str("  <summary class=\"admonition-title\">");
        render_admonition_title(html, kind, title, ctx);
        let _ = writeln!(html, "</summary>");
        super::render_nodes(html, body, ctx);
        let _ = writeln!(html, "</details>");
    } else {
        let _ = writeln!(html, "<div class=\"admonition {kind_escaped}\">");
        html.push_str("  <p class=\"admonition-title\">");
        render_admonition_title(html, kind, title, ctx);
        let _ = writeln!(html, "</p>");
        super::render_nodes(html, body, ctx);
        let _ = writeln!(html, "</div>");
    }
}

/// Writes an admonition's title: its own, or its kind's name.
fn render_admonition_title(
    html: &mut String,
    kind: rinx_ast::AdmonitionKind,
    title: Option<&[InlineNode]>,
    ctx: &mut RenderCtx<'_>,
) {
    if let Some(title) = title {
        render_inlines(html, title, ctx);
        return;
    }
    let mut chars = kind.as_str().chars();
    if let Some(first) = chars.next() {
        let name = first.to_uppercase().collect::<String>() + chars.as_str();
        html.push_str(&html_escape::encode_text(&name));
    }
}

/// Renders a versionadded / versionchanged / deprecated directive as HTML.
pub(super) fn render_version_change(
    html: &mut String,
    kind: rinx_ast::VersionChangeKind,
    version: &str,
    body: &[Node],
    ctx: &mut RenderCtx<'_>,
) {
    let kind_str = kind.as_str();
    let version_escaped = html_escape::encode_text(version);

    let label = match kind {
        rinx_ast::VersionChangeKind::Added => format!("New in version {version_escaped}:"),
        rinx_ast::VersionChangeKind::Changed => {
            format!("Changed in version {version_escaped}:")
        }
        rinx_ast::VersionChangeKind::Deprecated => {
            format!("Deprecated since version {version_escaped}:")
        }
    };

    let inner_class = match kind {
        rinx_ast::VersionChangeKind::Added => "added",
        rinx_ast::VersionChangeKind::Changed => "changed",
        rinx_ast::VersionChangeKind::Deprecated => "deprecated",
    };

    let _ = writeln!(html, "<div class=\"{kind_str}\">");
    let _ = write!(html, "  <p class=\"versionmodified {inner_class}\">");
    let _ = write!(html, "<span class=\"versionmodified-label\">{label}</span>");

    if body.is_empty() {
        let _ = writeln!(html, "</p>");
        let _ = writeln!(html, "</div>");
        return;
    }

    let _ = writeln!(html, "</p>");
    super::render_nodes(html, body, ctx);
    let _ = writeln!(html, "</div>");
}

/// Renders a `seealso` directive as an admonition-style HTML block.
pub(super) fn render_seealso(html: &mut String, body: &[Node], ctx: &mut RenderCtx<'_>) {
    let _ = writeln!(html, "<div class=\"admonition seealso\">");
    let _ = writeln!(html, "  <p class=\"admonition-title\">See also</p>");
    super::render_nodes(html, body, ctx);
    let _ = writeln!(html, "</div>");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::render_test_support::with_ctx;
    use rinx_ast::{Directive, Document, InlineNode, TargetSearchOrder};
    use rinx_index::ProjectIndex;

    fn render_doc(doc: &Document) -> String {
        let index = ProjectIndex::default();
        crate::render(doc, &index, &doc.path).html
    }

    #[test]
    fn test_render_formats_admonition() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::directive(Directive::Admonition {
                kind: rinx_ast::AdmonitionKind::Note,
                title: None,
                collapsible: None,
                body: vec![Node::paragraph(vec![InlineNode::Text(
                    "Note body".to_string(),
                )])],
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then
        assert!(result.contains("<div class=\"admonition note\">"));
        assert!(result.contains("<p class=\"admonition-title\">Note</p>"));
        assert!(result.contains("<p>Note body</p>"));
    }
    #[test]
    fn test_render_formats_collapsible_admonition() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::directive(Directive::Admonition {
                kind: rinx_ast::AdmonitionKind::Warning,
                title: Some(vec![rinx_ast::InlineNode::Text(
                    "Custom Warning".to_string(),
                )]),
                collapsible: Some(false),
                body: vec![Node::paragraph(vec![InlineNode::Text(
                    "Warning body".to_string(),
                )])],
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then
        assert!(result.contains("<details class=\"admonition warning\">"));
        assert!(result.contains("<summary class=\"admonition-title\">Custom Warning</summary>"));
        assert!(result.contains("<p>Warning body</p>"));
    }
    #[test]
    fn test_render_admonition_static() {
        // Given
        let mut html = String::new();
        let kind = rinx_ast::AdmonitionKind::Note;
        let title: Option<Vec<InlineNode>> = None;
        let collapsible: Option<bool> = None;
        let body = vec![Node::paragraph(vec![InlineNode::Text("Body".to_string())])];

        // When
        with_ctx(|ctx| {
            render_admonition(&mut html, kind, title.as_deref(), collapsible, &body, ctx);
        });

        // Then
        assert!(html.contains("<div class=\"admonition note\""));
        assert!(html.contains("<p class=\"admonition-title\">Note</p>"));
        assert!(html.contains("<p>Body</p>"));
    }
    #[test]
    fn test_render_admonition_collapsible_open() {
        // Given
        let mut html = String::new();
        let kind = rinx_ast::AdmonitionKind::Warning;
        let title = Some(vec![
            InlineNode::Text("Custom & ".to_string()),
            InlineNode::Strong(vec![InlineNode::Text("bold".to_string())]),
        ]);
        let collapsible = Some(true);
        let body = vec![];

        // When
        with_ctx(|ctx| {
            render_admonition(&mut html, kind, title.as_deref(), collapsible, &body, ctx);
        });

        // Then
        assert!(html.contains("<details class=\"admonition warning\" open>"));
        assert!(html.contains(
            "<summary class=\"admonition-title\">Custom &amp; <strong>bold</strong></summary>"
        ));
    }
    #[test]
    fn test_render_versionadded_produces_correct_html() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::directive(Directive::VersionChange {
                kind: rinx_ast::VersionChangeKind::Added,
                version: "1.0".to_string(),
                body: vec![Node::paragraph(vec![InlineNode::Text(
                    "Initial release.".to_string(),
                )])],
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then
        let expected = "<div class=\"versionadded\">\n  <p class=\"versionmodified added\"><span class=\"versionmodified-label\">New in version 1.0:</span></p>\n<p>Initial release.</p>\n</div>\n";
        assert_eq!(result, expected);
    }
    #[test]
    fn test_render_deprecated_produces_correct_html() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::directive(Directive::VersionChange {
                kind: rinx_ast::VersionChangeKind::Deprecated,
                version: "3.0".to_string(),
                body: vec![Node::paragraph(vec![InlineNode::Text(
                    "Use new API.".to_string(),
                )])],
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then
        let expected = "<div class=\"deprecated\">\n  <p class=\"versionmodified deprecated\"><span class=\"versionmodified-label\">Deprecated since version 3.0:</span></p>\n<p>Use new API.</p>\n</div>\n";
        assert_eq!(result, expected);
    }
    #[test]
    fn test_render_versionchanged_with_empty_body() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::directive(Directive::VersionChange {
                kind: rinx_ast::VersionChangeKind::Changed,
                version: "2.0".to_string(),
                body: vec![],
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then
        let expected = "<div class=\"versionchanged\">\n  <p class=\"versionmodified changed\"><span class=\"versionmodified-label\">Changed in version 2.0:</span></p>\n</div>\n";
        assert_eq!(result, expected);
    }
    #[test]
    fn test_render_formats_seealso_with_title_and_body() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::directive(Directive::SeeAlso {
                body: vec![Node::paragraph(vec![InlineNode::Text(
                    "The other page.".to_string(),
                )])],
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then
        assert!(result.contains("<div class=\"admonition seealso\">"));
        assert!(result.contains("<p class=\"admonition-title\">See also</p>"));
        assert!(result.contains("<p>The other page.</p>"));
        assert!(result.contains("</div>"));
    }
    #[test]
    fn test_render_formats_seealso_with_definition_list_body() {
        // Given a seealso body containing a definition list, matching the
        // CPython benchmark's `curses` seealso block
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::directive(Directive::SeeAlso {
                body: vec![Node::DefinitionList {
                    classes: Vec::new(),
                    items: vec![
                        rinx_ast::DefinitionListItem {
                            further_definitions: Vec::new(),
                            term: vec![
                                InlineNode::Text("Module ".to_string()),
                                InlineNode::DomainObjectReference {
                                    object_type: rinx_ast::ObjectType::Py(
                                        rinx_ast::PyObjectType::Module,
                                    ),
                                    name: "curses.ascii".to_string(),
                                    display: "curses.ascii".to_string(),
                                    link: true,
                                    search_order: TargetSearchOrder::LeastQualifiedFirst,
                                    span: None,
                                    inventory: rinx_ast::InventorySelector::Any,
                                },
                            ],
                            definition: vec![Node::paragraph(vec![InlineNode::Text(
                                "Utilities for working with ASCII characters.".to_string(),
                            )])],
                            block: None,
                        },
                        rinx_ast::DefinitionListItem {
                            further_definitions: Vec::new(),
                            term: vec![InlineNode::Reference {
                                display: None,
                                target: "curses-howto".to_string(),
                                span: None,
                                inventory: rinx_ast::InventorySelector::Any,
                            }],
                            definition: vec![Node::paragraph(vec![InlineNode::Text(
                                "Tutorial material.".to_string(),
                            )])],
                            block: None,
                        },
                    ],
                }],
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then the seealso admonition wraps a proper <dl>/<dt>/<dd> structure
        assert!(result.contains("<div class=\"admonition seealso\">"));
        assert!(result.contains("<dl>"));
        assert!(result.contains("<dt>Module "));
        assert!(result.contains("curses.ascii"));
        assert!(result.contains("<dd><p>Utilities for working with ASCII characters.</p>\n</dd>"));
        assert!(result.contains("</dl>"));
    }
    #[test]
    fn test_render_seealso_static() {
        // Given
        let mut html = String::new();
        let body = vec![Node::paragraph(vec![InlineNode::Text(
            "See related.".to_string(),
        )])];

        // When
        with_ctx(|ctx| render_seealso(&mut html, &body, ctx));

        // Then
        assert!(html.contains("<div class=\"admonition seealso\""));
        assert!(html.contains("<p class=\"admonition-title\">See also</p>"));
        assert!(html.contains("<p>See related.</p>"));
        assert!(html.contains("</div>"));
    }
    #[test]
    fn test_render_omits_py_module_platform_synopsis_and_deprecated_from_the_page() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::directive(Directive::DomainObject {
                object: rinx_ast::DomainObjectBody::PyModule {
                    name: "greetings".to_string(),
                    options: rinx_ast::ModuleOptions {
                        platform: Some("Unix, Windows".to_string()),
                        synopsis: Some("Greeting utilities.".to_string()),
                        flags: [rinx_ast::ModuleFlag::Deprecated].into(),
                    },
                    body: vec![],
                },
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then — Sphinx records these for the module index and the `:mod:`
        // tooltip only, and never prints them on the module's own page.
        assert!(result.contains("id=\"py:module:greetings\""));
        assert!(!result.contains("Unix, Windows"));
        assert!(!result.contains("Greeting utilities."));
        assert!(!result.contains("Deprecated"));
    }
}
