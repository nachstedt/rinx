//! Admonition-family directive rendering: `note`/`warning`/etc.,
//! `versionadded`/`versionchanged`/`deprecated`, and `seealso`.

use rinx_ast::{Directive, InlineNode, Named, Node, TargetName};
use std::fmt::Write as _;

use crate::RenderCtx;
use crate::class_attribute::class_attribute;
use crate::inline::render_inlines;

/// Renders `directive`, one of the admonition family.
pub(super) fn render_callout(html: &mut String, directive: &Directive, ctx: &mut RenderCtx<'_>) {
    match directive {
        Directive::Admonition {
            kind,
            title,
            collapsible,
            classes,
            name,
            body,
        } => {
            let name = name.as_ref().map(Named::value);
            let callout = Callout { classes, name };
            render_admonition(
                html,
                *kind,
                title.as_deref(),
                *collapsible,
                &callout,
                body,
                ctx,
            );
        }
        Directive::VersionChange {
            kind,
            version,
            body,
        } => render_version_change(html, *kind, version, body, ctx),
        Directive::SeeAlso {
            classes,
            name,
            body,
        } => {
            let name = name.as_ref().map(Named::value);
            render_seealso(html, &Callout { classes, name }, body, ctx);
        }
        _ => unreachable!("render_directive routes every other variant to its own arm"),
    }
}

/// What stands on the box of an admonition beside the class of its kind.
struct Callout<'a> {
    /// The classes of its own.
    classes: &'a [String],
    /// The name it can be referenced by.
    name: Option<&'a TargetName>,
}

impl Callout<'_> {
    /// The attributes of the box of an admonition of `kind`.
    fn attributes(&self, kind: &str, ctx: &mut RenderCtx<'_>) -> String {
        let own = self.classes.iter().map(String::as_str);
        let mut attributes = class_attribute(["admonition", kind].into_iter().chain(own));
        if let Some(id) = ctx.claim_target_id(self.name) {
            let id = html_escape::encode_double_quoted_attribute(id);
            let _ = write!(attributes, " id=\"{id}\"");
        }
        attributes
    }
}

/// Renders an admonition directive (note, warning, hint, etc.) as HTML.
fn render_admonition(
    html: &mut String,
    kind: rinx_ast::AdmonitionKind,
    title: Option<&[InlineNode]>,
    collapsible: Option<bool>,
    callout: &Callout<'_>,
    body: &[Node],
    ctx: &mut RenderCtx<'_>,
) {
    let attributes = callout.attributes(kind.as_str(), ctx);
    if let Some(open) = collapsible {
        let open_attr = if open { " open" } else { "" };
        let _ = writeln!(html, "<details{attributes}{open_attr}>");
        html.push_str("  <summary class=\"admonition-title\">");
        render_admonition_title(html, kind, title, ctx);
        let _ = writeln!(html, "</summary>");
        super::render_nodes(html, body, ctx);
        let _ = writeln!(html, "</details>");
    } else {
        let _ = writeln!(html, "<div{attributes}>");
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

/// Renders a versionadded / versionchanged / deprecated directive as HTML,
/// with the wording and markup of Sphinx.
fn render_version_change(
    html: &mut String,
    kind: rinx_ast::VersionChangeKind,
    version: &str,
    body: &[Node],
    ctx: &mut RenderCtx<'_>,
) {
    let (label, class) = match kind {
        rinx_ast::VersionChangeKind::Added => ("Added in version", "added"),
        rinx_ast::VersionChangeKind::Changed => ("Changed in version", "changed"),
        rinx_ast::VersionChangeKind::Deprecated => ("Deprecated since version", "deprecated"),
    };
    // The label leads into the text, or is a sentence where there is none.
    let end = if body.is_empty() { "." } else { ": " };
    let lead = format!(
        "<span class=\"versionmodified {class}\">{label} {}{end}</span>",
        html_escape::encode_text(version)
    );

    let _ = writeln!(html, "<div class=\"{}\">", kind.as_str());
    super::dispatch::render_nodes_with_lead(html, body, &lead, "", ctx);
    let _ = writeln!(html, "</div>");
}

/// Renders a `seealso` directive as an admonition-style HTML block.
fn render_seealso(
    html: &mut String,
    callout: &Callout<'_>,
    body: &[Node],
    ctx: &mut RenderCtx<'_>,
) {
    let _ = writeln!(html, "<div{}>", callout.attributes("seealso", ctx));
    let _ = writeln!(html, "  <p class=\"admonition-title\">See also</p>");
    super::render_nodes(html, body, ctx);
    let _ = writeln!(html, "</div>");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box with nothing of its own.
    const PLAIN: Callout<'_> = Callout {
        classes: &[],
        name: None,
    };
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
                classes: Vec::new(),
                name: None,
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
                classes: Vec::new(),
                name: None,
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
            render_admonition(
                &mut html,
                kind,
                title.as_deref(),
                collapsible,
                &PLAIN,
                &body,
                ctx,
            );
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
            render_admonition(
                &mut html,
                kind,
                title.as_deref(),
                collapsible,
                &PLAIN,
                &body,
                ctx,
            );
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
        let expected = "<div class=\"versionadded\">\n<p><span class=\"versionmodified added\">Added in version 1.0: </span>Initial release.</p>\n</div>\n";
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
        let expected = "<div class=\"deprecated\">\n<p><span class=\"versionmodified deprecated\">Deprecated since version 3.0: </span>Use new API.</p>\n</div>\n";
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
        let expected = "<div class=\"versionchanged\">\n<p><span class=\"versionmodified changed\">Changed in version 2.0.</span></p>\n</div>\n";
        assert_eq!(result, expected);
    }
    #[test]
    fn test_render_version_change_label_stands_alone_before_other_content_than_a_paragraph() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::directive(Directive::VersionChange {
                kind: rinx_ast::VersionChangeKind::Added,
                version: "1.0".to_string(),
                body: vec![
                    Node::Transition { block: None },
                    Node::paragraph(vec![InlineNode::Text("After.".to_string())]),
                ],
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then
        let label = "<p><span class=\"versionmodified added\">Added in version 1.0: </span></p>\n";
        assert!(
            result.starts_with(&format!("<div class=\"versionadded\">\n{label}")),
            "{result}"
        );
        assert!(result.ends_with("<p>After.</p>\n</div>\n"), "{result}");
    }
    #[test]
    fn test_render_version_change_label_passes_over_comments() {
        // Given — as a quick fix writes `.. noqa:` above the text.
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::directive(Directive::VersionChange {
                kind: rinx_ast::VersionChangeKind::Added,
                version: "1.0".to_string(),
                body: vec![
                    Node::Comment,
                    Node::Comment,
                    Node::paragraph(vec![InlineNode::Text("After.".to_string())]),
                ],
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then
        let expected = "<div class=\"versionadded\">\n<p><span class=\"versionmodified added\">Added in version 1.0: </span>After.</p>\n</div>\n";
        assert_eq!(result, expected);
    }
    #[test]
    fn test_render_version_change_keeps_the_classes_of_the_paragraph_it_starts() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::directive(Directive::VersionChange {
                kind: rinx_ast::VersionChangeKind::Changed,
                version: "<2>".to_string(),
                body: vec![
                    Node::Paragraph {
                        content: vec![InlineNode::Text("One.".to_string())],
                        classes: vec!["wide".to_string()],
                        block: None,
                    },
                    Node::paragraph(vec![InlineNode::Text("Two.".to_string())]),
                ],
            })],
        );

        // When
        let result = render_doc(&doc);

        // Then
        let expected = "<div class=\"versionchanged\">\n<p class=\"wide\"><span class=\"versionmodified changed\">Changed in version &lt;2&gt;: </span>One.</p>\n<p>Two.</p>\n</div>\n";
        assert_eq!(result, expected);
    }
    #[test]
    fn test_render_version_change_marks_the_source_line_of_the_paragraph_it_starts() {
        // Given
        let mut map = rinx_ast::SourceMap::default();
        let at = rinx_ast::Position::new(3, 4);
        let block = map.record_block_lines(rinx_ast::Span::new(at, at));
        // Outlives the context, whose lifetime the helper chooses.
        let map = Box::leak(Box::new(map));
        let body = vec![Node::Paragraph {
            content: vec![InlineNode::Text("One.".to_string())],
            classes: Vec::new(),
            block: Some(block),
        }];
        let kind = rinx_ast::VersionChangeKind::Added;
        let mut html = String::new();

        // When
        with_ctx(|ctx| {
            ctx.source_lines = Some(map);
            render_version_change(&mut html, kind, "1.0", &body, ctx);
        });

        // Then
        assert!(html.contains("<p data-source-line=\"2\"><span"), "{html}");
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
                classes: Vec::new(),
                name: None,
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
                                link: true,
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
                classes: Vec::new(),
                name: None,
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
        with_ctx(|ctx| render_seealso(&mut html, &PLAIN, &body, ctx));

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

    #[test]
    fn test_a_box_has_its_classes_and_its_id_behind_the_class_of_its_kind() {
        // Given
        let classes = || vec!["tip".to_string(), "a\"".to_string()];
        let name = |name: &str| Some(Named::unplaced(TargetName::new(name)));
        let admonition = |collapsible, id: &str| Directive::Admonition {
            kind: rinx_ast::AdmonitionKind::Admonition,
            title: Some(vec![InlineNode::Text("T".to_string())]),
            collapsible,
            classes: classes(),
            name: name(id),
            body: Vec::new(),
        };
        let document = rinx_ast::Document::new(
            "a.rst".to_string(),
            vec![
                Node::directive(admonition(None, "One")),
                Node::directive(admonition(Some(true), "Two")),
                Node::directive(Directive::SeeAlso {
                    classes: classes(),
                    name: name("Three"),
                    body: Vec::new(),
                }),
            ],
        );

        // When
        let html = crate::render(&document, &ProjectIndex::default(), "a.rst").html;

        // Then
        for tag in [
            "<div class=\"admonition admonition tip a&quot;\" id=\"one\">",
            "<details class=\"admonition admonition tip a&quot;\" id=\"two\" open>",
            "<div class=\"admonition seealso tip a&quot;\" id=\"three\">",
        ] {
            assert!(html.contains(tag), "{tag}: {html}");
        }
    }
}
