//! Bullet, enumerated and definition lists.

use std::fmt::Write as _;

use rinx_ast::{Checkbox, DefinitionListItem, Enumerator, ListItem, Node};

use super::dispatch::render_inlines;
use super::dispatch::render_nodes_with_lead;
use super::option_list::render_option_list;
use super::render_nodes;
use super::source_line::{LineExtent, mark_source_lines};
use crate::RenderCtx;
use crate::class_attribute::class_attribute;

/// Renders the list that `node` is, of whatever kind.
pub(super) fn render_list(html: &mut String, node: &Node, ctx: &mut RenderCtx) {
    match node {
        Node::BulletList { items, classes, .. } => render_bullet_list(html, items, classes, ctx),
        Node::EnumeratedList {
            start,
            items,
            classes,
        } => render_enumerated_list(html, *start, items, classes, ctx),
        Node::OptionList { items } => render_option_list(html, items, ctx),
        Node::DefinitionList { items, classes } => {
            render_definition_list(html, items, classes, ctx);
        }
        _ => unreachable!("render_nodes routes every other variant to its own arm"),
    }
}

/// Renders a bullet list.
fn render_bullet_list(
    html: &mut String,
    items: &[ListItem],
    classes: &[String],
    ctx: &mut RenderCtx,
) {
    let classes = task_class(items)
        .into_iter()
        .chain(classes.iter().map(String::as_str));
    let _ = writeln!(html, "<ul{}>", class_attribute(classes));
    render_list_items(html, items, ctx);
    let _ = writeln!(html, "</ul>");
}

/// Renders an enumerated list that begins with `start`.
fn render_enumerated_list(
    html: &mut String,
    start: Enumerator,
    items: &[ListItem],
    classes: &[String],
    ctx: &mut RenderCtx,
) {
    let classes = task_class(items)
        .into_iter()
        .chain(classes.iter().map(String::as_str));
    let _ = writeln!(html, "{}", open_enumerated_list_tag(start, classes));
    render_list_items(html, items, ctx);
    let _ = writeln!(html, "</ol>");
}

/// The class of a list of `items`, one of which can be checked off.
fn task_class(items: &[ListItem]) -> Option<&'static str> {
    let holds_tasks = items.iter().any(|item| item.checkbox.is_some());
    holds_tasks.then_some("contains-task-list")
}

/// Renders the `<li>` elements shared by both list kinds.
///
/// The two kinds differ only in their wrapper element — docutils models both
/// with one `list_item` node, and so does [`rinx_ast::ListItem`].
fn render_list_items(html: &mut String, items: &[ListItem], ctx: &mut RenderCtx) {
    for item in items {
        let from = html.len();
        html.push_str(match item.checkbox {
            None => "<li>",
            Some(Checkbox {
                is_enabled: false, ..
            }) => "<li class=\"task-list-item\">",
            Some(_) => "<li class=\"task-list-item enabled\">",
        });
        match item.checkbox {
            None => render_nodes(html, &item.nodes, ctx),
            Some(checkbox) => render_task(html, checkbox, &item.nodes, ctx),
        }
        let _ = writeln!(html, "</li>");
        mark_source_lines(html, from, item.block, LineExtent::Start, ctx.source_lines);
    }
}

/// Renders the `nodes` of a task, with its box at the start of the paragraph
/// that the text of any task starts with.
///
/// That text names the box for a screen reader. MyST-Parser leaves the box
/// without a name, so do not "fix" the difference. The name points at the text
/// instead of repeating it, so it is in the page's language and adds no words.
/// Only the first paragraph is the name, not what an item holds below it.
fn render_task(html: &mut String, checkbox: Checkbox, nodes: &[Node], ctx: &mut RenderCtx) {
    match nodes.first() {
        Some(Node::Paragraph { content, .. }) if !content.is_empty() => {
            let id = ctx.id_allocator.allocate_numbered("task-label");
            let lead = format!("{}<span id=\"{id}\">", checkbox_tag(checkbox, Some(&id)));
            render_nodes_with_lead(html, nodes, &lead, "</span>", ctx);
        }
        _ => {
            let from = html.len();
            render_nodes(html, nodes, ctx);
            let start_tag = html[from..].find('>');
            let at = start_tag.map_or(from, |end| from + end + 1);
            html.insert_str(at, &checkbox_tag(checkbox, None));
        }
    }
}

/// The element of `checkbox`, as MyST-Parser writes it, but named by the
/// element with the `id` `named_by`.
fn checkbox_tag(checkbox: Checkbox, named_by: Option<&str>) -> String {
    let name = named_by.map_or_else(String::new, |id| format!("aria-labelledby=\"{id}\" "));
    let checked = if checkbox.is_checked {
        "checked=\"checked\" "
    } else {
        ""
    };
    let disabled = if checkbox.is_enabled {
        ""
    } else {
        "disabled=\"disabled\" "
    };
    format!("<input class=\"task-list-item-checkbox\" {name}{checked}{disabled}type=\"checkbox\">")
}

/// Renders a definition list with `classes`, each item's `<dt>` naming its
/// lines.
fn render_definition_list(
    html: &mut String,
    items: &[DefinitionListItem],
    classes: &[String],
    ctx: &mut RenderCtx,
) {
    let classes = class_attribute(classes.iter().map(String::as_str));
    let _ = writeln!(html, "<dl{classes}>");
    for item in items {
        let from = html.len();
        let _ = write!(html, "<dt>");
        mark_source_lines(html, from, item.block, LineExtent::Start, ctx.source_lines);
        render_inlines(html, &item.term, ctx);
        let _ = writeln!(html, "</dt>");
        for definition in std::iter::once(&item.definition).chain(&item.further_definitions) {
            let _ = write!(html, "<dd>");
            render_nodes(html, definition, ctx);
            let _ = writeln!(html, "</dd>");
        }
    }
    let _ = writeln!(html, "</dl>");
}

/// Builds the opening `<ol>` tag for an enumerated list.
///
/// Sphinx emits only the sequence class here — its HTML writers carry a
/// literal `@@@ To do: prefix, suffix.` and drop the punctuation, so `(a)`,
/// `a)` and `a.` all render identically. rinx keeps the distinction:
/// the format class lets the stylesheet reproduce the parentheses the author
/// actually wrote. Do not "simplify" this back to Sphinx's output.
///
/// `start` is emitted only when the list does not begin at 1, matching
/// docutils. For the parenthesised formats the browser's own marker is
/// suppressed in CSS, so the starting point is additionally handed to the
/// counter as an inline `counter-reset`; the `start` attribute is still
/// present so the list numbers correctly without the stylesheet.
fn open_enumerated_list_tag<'c>(
    start: Enumerator,
    classes: impl IntoIterator<Item = &'c str>,
) -> String {
    let own = [start.sequence().css_class(), start.format().css_class()];
    let mut tag = format!("<ol{}", class_attribute(own.into_iter().chain(classes)));
    if start.ordinal() != 1 {
        let _ = write!(tag, " start=\"{}\"", start.ordinal());
    }
    if !start.format().is_native_marker() {
        let _ = write!(
            tag,
            " style=\"counter-reset: rsl {}\"",
            i64::from(start.ordinal()) - 1
        );
    }
    tag.push('>');
    tag
}

#[cfg(test)]
mod tests {
    use rinx_ast::{
        Document, EnumeratorFormat, EnumeratorSequence, InlineNode, Node, TargetSearchOrder,
    };
    use rinx_index::ProjectIndex;

    use super::*;
    use crate::render;

    /// Builds a two-item enumerated list starting at `ordinal`.
    fn enumerated_list(
        sequence: EnumeratorSequence,
        format: EnumeratorFormat,
        ordinal: u32,
    ) -> Node {
        Node::EnumeratedList {
            start: Enumerator::new(sequence, format, ordinal).expect("valid ordinal"),
            items: vec![
                ListItem {
                    checkbox: None,
                    nodes: vec![Node::paragraph(vec![InlineNode::Text("One".to_string())])],
                    block: None,
                },
                ListItem {
                    checkbox: None,
                    nodes: vec![Node::paragraph(vec![InlineNode::Text("Two".to_string())])],
                    block: None,
                },
            ],
            classes: Vec::new(),
        }
    }

    #[test]
    fn test_render_bullet_list() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::BulletList {
                bullet: '*',
                items: vec![
                    rinx_ast::ListItem {
                        checkbox: None,
                        nodes: vec![Node::paragraph(vec![InlineNode::Text(
                            "Item 1".to_string(),
                        )])],
                        block: None,
                    },
                    rinx_ast::ListItem {
                        checkbox: None,
                        nodes: vec![Node::paragraph(vec![InlineNode::Text(
                            "Item 2".to_string(),
                        )])],
                        block: None,
                    },
                ],
                classes: Vec::new(),
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(
            result,
            "<ul>\n<li><p>Item 1</p>\n</li>\n<li><p>Item 2</p>\n</li>\n</ul>\n"
        );
    }
    #[test]
    fn test_render_bullet_list_nested() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::BulletList {
                bullet: '*',
                items: vec![rinx_ast::ListItem {
                    checkbox: None,
                    nodes: vec![
                        Node::paragraph(vec![InlineNode::Text("Parent".to_string())]),
                        Node::BulletList {
                            bullet: '-',
                            items: vec![rinx_ast::ListItem {
                                checkbox: None,
                                nodes: vec![Node::paragraph(vec![InlineNode::Text(
                                    "Child".to_string(),
                                )])],
                                block: None,
                            }],
                            classes: Vec::new(),
                        },
                    ],
                    block: None,
                }],
                classes: Vec::new(),
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert!(result.contains(
            "<ul>\n<li><p>Parent</p>\n<ul>\n<li><p>Child</p>\n</li>\n</ul>\n</li>\n</ul>"
        ));
    }
    #[test]
    fn test_render_bullet_list_multi_paragraph() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::BulletList {
                bullet: '*',
                items: vec![rinx_ast::ListItem {
                    checkbox: None,
                    nodes: vec![
                        Node::paragraph(vec![InlineNode::Text("Para 1".to_string())]),
                        Node::paragraph(vec![InlineNode::Text("Para 2".to_string())]),
                    ],
                    block: None,
                }],
                classes: Vec::new(),
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert!(result.contains("<li><p>Para 1</p>\n<p>Para 2</p>\n</li>"));
    }
    #[test]
    fn test_render_enumerated_list() {
        // Given a plain arabic list starting at one
        let doc = Document::new(
            "test.rst".to_string(),
            vec![enumerated_list(
                EnumeratorSequence::Arabic,
                EnumeratorFormat::Period,
                1,
            )],
        );
        let index = ProjectIndex::default();

        // When rendering it
        let result = render(&doc, &index, &doc.path).html;

        // Then it becomes an `<ol>` carrying its sequence and format classes,
        // with no `start` attribute and no counter styling
        assert_eq!(
            result,
            "<ol class=\"arabic period\">\n<li><p>One</p>\n</li>\n<li><p>Two</p>\n</li>\n</ol>\n"
        );
    }
    #[test]
    fn test_render_enumerated_list_carries_each_sequence_class() {
        // Given each enumeration sequence
        let expected = [
            (EnumeratorSequence::Arabic, "arabic"),
            (EnumeratorSequence::LowerAlpha, "loweralpha"),
            (EnumeratorSequence::UpperAlpha, "upperalpha"),
            (EnumeratorSequence::LowerRoman, "lowerroman"),
            (EnumeratorSequence::UpperRoman, "upperroman"),
        ];
        let index = ProjectIndex::default();

        for (sequence, class) in expected {
            let doc = Document::new(
                "test.rst".to_string(),
                vec![enumerated_list(sequence, EnumeratorFormat::Period, 1)],
            );

            // When rendering it
            let result = render(&doc, &index, &doc.path).html;

            // Then the class names the sequence, matching Sphinx's vocabulary
            assert!(
                result.starts_with(&format!("<ol class=\"{class} period\">")),
                "{sequence:?}: {result}"
            );
        }
    }
    #[test]
    fn test_render_enumerated_list_distinguishes_the_punctuation_formats() {
        // Given the same list in each format
        let expected = [
            (EnumeratorFormat::Period, "period"),
            (EnumeratorFormat::RightParen, "rparen"),
            (EnumeratorFormat::Parens, "parens"),
        ];
        let index = ProjectIndex::default();

        for (format, class) in expected {
            let doc = Document::new(
                "test.rst".to_string(),
                vec![enumerated_list(EnumeratorSequence::Arabic, format, 1)],
            );

            // When rendering it
            let result = render(&doc, &index, &doc.path).html;

            // Then the format reaches the HTML. Sphinx drops it, so `(1)` and
            // `1.` are indistinguishable in its output; keeping the class is
            // what lets the stylesheet reproduce the author's punctuation.
            assert!(
                result.contains(&format!("class=\"arabic {class}\"")),
                "{format:?}: {result}"
            );
        }
    }
    #[test]
    fn test_render_enumerated_list_emits_a_start_attribute_only_when_it_is_not_one() {
        // Given lists starting at one and at five
        let index = ProjectIndex::default();
        let from_one = Document::new(
            "test.rst".to_string(),
            vec![enumerated_list(
                EnumeratorSequence::Arabic,
                EnumeratorFormat::Period,
                1,
            )],
        );
        let from_five = Document::new(
            "test.rst".to_string(),
            vec![enumerated_list(
                EnumeratorSequence::Arabic,
                EnumeratorFormat::Period,
                5,
            )],
        );

        // When rendering both
        let default_start = render(&from_one, &index, &from_one.path).html;
        let shifted_start = render(&from_five, &index, &from_five.path).html;

        // Then only the shifted list carries the attribute
        assert!(!default_start.contains("start="), "{default_start}");
        assert!(shifted_start.contains("start=\"5\""), "{shifted_start}");
    }
    #[test]
    fn test_render_enumerated_list_seeds_the_counter_for_parenthesised_formats() {
        // Given a parenthesised list starting at five
        let doc = Document::new(
            "test.rst".to_string(),
            vec![enumerated_list(
                EnumeratorSequence::LowerAlpha,
                EnumeratorFormat::Parens,
                5,
            )],
        );
        let index = ProjectIndex::default();

        // When rendering it
        let result = render(&doc, &index, &doc.path).html;

        // Then the CSS counter is seeded one below the start, since the
        // stylesheet suppresses the browser's own marker for this format
        assert!(
            result.contains("style=\"counter-reset: rsl 4\""),
            "{result}"
        );
    }
    #[test]
    fn test_render_enumerated_list_does_not_seed_a_counter_for_the_period_format() {
        // Given a period-format list starting at five
        let doc = Document::new(
            "test.rst".to_string(),
            vec![enumerated_list(
                EnumeratorSequence::Arabic,
                EnumeratorFormat::Period,
                5,
            )],
        );
        let index = ProjectIndex::default();

        // When rendering it
        let result = render(&doc, &index, &doc.path).html;

        // Then no counter styling is emitted — the browser's own marker already
        // renders this format, and `start` alone positions it
        assert!(!result.contains("counter-reset"), "{result}");
    }
    #[test]
    fn test_render_enumerated_list_seeds_a_negative_counter_for_a_zero_start() {
        // Given a list starting at zero, which docutils accepts from `0.`
        let doc = Document::new(
            "test.rst".to_string(),
            vec![enumerated_list(
                EnumeratorSequence::Arabic,
                EnumeratorFormat::RightParen,
                0,
            )],
        );
        let index = ProjectIndex::default();

        // When rendering it
        let result = render(&doc, &index, &doc.path).html;

        // Then the counter is seeded below zero rather than clamped, so the
        // first item still shows `0)`
        assert!(
            result.contains("style=\"counter-reset: rsl -1\""),
            "{result}"
        );
    }
    #[test]
    fn test_render_enumerated_list_nested() {
        // Given an enumerated list whose first item contains another
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::EnumeratedList {
                start: Enumerator::new(EnumeratorSequence::Arabic, EnumeratorFormat::Period, 1)
                    .unwrap(),
                items: vec![ListItem {
                    checkbox: None,
                    nodes: vec![
                        Node::paragraph(vec![InlineNode::Text("Parent".to_string())]),
                        enumerated_list(
                            EnumeratorSequence::LowerAlpha,
                            EnumeratorFormat::Parens,
                            1,
                        ),
                    ],
                    block: None,
                }],
                classes: Vec::new(),
            }],
        );
        let index = ProjectIndex::default();

        // When rendering it
        let result = render(&doc, &index, &doc.path).html;

        // Then the inner list nests inside the outer item
        assert!(
            result.contains("<li><p>Parent</p>\n<ol class=\"loweralpha parens\""),
            "{result}"
        );
        assert!(result.contains("</ol>\n</li>\n</ol>\n"), "{result}");
    }
    #[test]
    fn test_render_definition_list() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::DefinitionList {
                classes: Vec::new(),
                items: vec![
                    rinx_ast::DefinitionListItem {
                        further_definitions: Vec::new(),
                        term: vec![InlineNode::Text("Term 1".to_string())],
                        definition: vec![Node::paragraph(vec![InlineNode::Text(
                            "Def 1".to_string(),
                        )])],
                        block: None,
                    },
                    rinx_ast::DefinitionListItem {
                        further_definitions: Vec::new(),
                        term: vec![InlineNode::Text("Term 2".to_string())],
                        definition: vec![Node::paragraph(vec![InlineNode::Text(
                            "Def 2".to_string(),
                        )])],
                        block: None,
                    },
                ],
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(
            result,
            "<dl>\n<dt>Term 1</dt>\n<dd><p>Def 1</p>\n</dd>\n<dt>Term 2</dt>\n<dd><p>Def 2</p>\n</dd>\n</dl>\n"
        );
    }
    #[test]
    fn test_render_definition_list_escapes_and_renders_inline_markup_in_term() {
        // Given a term containing a domain-object reference, mirroring the
        // CPython benchmark's `seealso` definition-list content
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::DefinitionList {
                classes: Vec::new(),
                items: vec![rinx_ast::DefinitionListItem {
                    further_definitions: Vec::new(),
                    term: vec![
                        InlineNode::Text("Module ".to_string()),
                        InlineNode::DomainObjectReference {
                            object_type: rinx_ast::ObjectType::Py(rinx_ast::PyObjectType::Module),
                            name: "curses.ascii".to_string(),
                            display: "curses.ascii".to_string(),
                            link: true,
                            search_order: TargetSearchOrder::LeastQualifiedFirst,
                            span: None,
                            inventory: rinx_ast::InventorySelector::Any,
                        },
                    ],
                    definition: vec![Node::paragraph(vec![InlineNode::Text(
                        "Utilities for ASCII characters.".to_string(),
                    )])],
                    block: None,
                }],
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then the <dt> contains the rendered inline markup, not raw text
        assert!(result.starts_with("<dl>\n<dt>Module "));
        assert!(result.contains("curses.ascii"));
        assert!(result.contains("<dd><p>Utilities for ASCII characters.</p>\n</dd>"));
    }

    #[test]
    fn test_a_checkbox_stands_in_the_paragraph_its_item_starts_with() {
        // Given
        let paragraph = || Node::paragraph(vec![InlineNode::Text("a".to_string())]);
        let item = |checkbox, nodes| ListItem {
            checkbox,
            nodes,
            block: None,
        };
        let checkbox = |is_checked, is_enabled| {
            Some(Checkbox {
                is_checked,
                is_enabled,
            })
        };
        let list = Node::BulletList {
            bullet: '-',
            items: vec![
                item(checkbox(false, false), vec![paragraph()]),
                item(checkbox(true, true), vec![paragraph()]),
                item(None, vec![paragraph()]),
                item(checkbox(true, false), vec![]),
            ],
            classes: Vec::new(),
        };

        // When
        let doc = Document::new("test.md".to_string(), vec![list]);
        let html = render(&doc, &ProjectIndex::default(), "test.md").html;

        // Then
        let input = "<input class=\"task-list-item-checkbox\"";
        let expected = format!(
            "<ul class=\"contains-task-list\">\n\
             <li class=\"task-list-item\">\
             <p>{input} aria-labelledby=\"task-label-1\" disabled=\"disabled\" type=\"checkbox\">\
             <span id=\"task-label-1\">a</span></p>\n</li>\n\
             <li class=\"task-list-item enabled\">\
             <p>{input} aria-labelledby=\"task-label-2\" checked=\"checked\" type=\"checkbox\">\
             <span id=\"task-label-2\">a</span></p>\n</li>\n\
             <li><p>a</p>\n</li>\n\
             <li class=\"task-list-item\">\
             {input} checked=\"checked\" disabled=\"disabled\" type=\"checkbox\"></li>\n\
             </ul>\n"
        );
        assert_eq!(html, expected);
    }

    #[test]
    fn test_only_the_first_paragraph_names_the_box_of_a_task() {
        // Given
        let paragraph = |text: &str| Node::paragraph(vec![InlineNode::Text(text.to_string())]);
        let checkbox = Some(Checkbox {
            is_checked: false,
            is_enabled: false,
        });
        let task = |nodes| ListItem {
            checkbox,
            nodes,
            block: None,
        };
        let list = Node::BulletList {
            bullet: '-',
            items: vec![
                task(vec![paragraph("a"), paragraph("b")]),
                task(vec![Node::paragraph(vec![])]),
            ],
            classes: Vec::new(),
        };

        // When
        let doc = Document::new("test.md".to_string(), vec![list]);
        let html = render(&doc, &ProjectIndex::default(), "test.md").html;

        // Then the second paragraph is left out, and a task with no text is unnamed
        assert!(html.contains("<span id=\"task-label-1\">a</span></p>\n<p>b</p>"));
        assert!(html.contains("disabled=\"disabled\" type=\"checkbox\"></p>"));
        assert_eq!(html.matches("aria-labelledby").count(), 1, "{html}");
    }

    #[test]
    fn test_a_definition_list_has_its_classes_and_all_definitions() {
        // Given
        let paragraph = |text: &str| Node::paragraph(vec![InlineNode::Text(text.to_string())]);
        let list = Node::DefinitionList {
            classes: vec!["simple".to_string(), "a\"b".to_string()],
            items: vec![DefinitionListItem {
                term: vec![InlineNode::Text("t".to_string())],
                definition: vec![paragraph("one")],
                further_definitions: vec![vec![paragraph("two")], vec![]],
                block: None,
            }],
        };

        // When
        let doc = Document::new("test.md".to_string(), vec![list]);
        let html = render(&doc, &ProjectIndex::default(), "test.md").html;

        // Then
        assert_eq!(
            html,
            "<dl class=\"simple a&quot;b\">\n<dt>t</dt>\n<dd><p>one</p>\n</dd>\n\
             <dd><p>two</p>\n</dd>\n<dd></dd>\n</dl>\n"
        );
    }
}
