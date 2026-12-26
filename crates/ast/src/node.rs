use serde::{Deserialize, Serialize};

use crate::block_id::BlockId;
use crate::code_language::CodeLanguage;
use crate::definition_list_item::DefinitionListItem;
use crate::directive::Directive;
use crate::enumerator::Enumerator;
use crate::hashed_content::HashedContent;
use crate::heading_slug::HeadingSlug;
use crate::inline_node::InlineNode;
use crate::line_block::LineBlockItem;
use crate::link_destination::LinkDestination;
use crate::list_item::ListItem;
use crate::named::Named;
use crate::option_list_item::OptionListItem;
use crate::table::TableRow;
use crate::target_name::TargetName;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Node {
    Heading {
        level: u8,
        /// What the title is called, where [`Self::Heading::text`] does not
        /// say: see [`written_name`](crate::written_name).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        text: Vec<InlineNode>,
        /// The classes of its element, which only Markdown writes.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        classes: Vec<String>,
        /// What a link names a Markdown heading by, where the library gives
        /// headings of its level a slug.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slug: Option<HeadingSlug>,
        /// The title's line, where an editor's outline and a definition
        /// lead, as the parse's source map records it
        /// (`docs/decisions/045-definition-spans.md`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<BlockId>,
    },
    /// Where a text the document embeds ends: an included file with a parser of
    /// its own, or an `{eval-rst}`. It is a document in the section around it,
    /// so what follows belongs to that section and not to the last one of the
    /// text. Written only where a section of the text is still open; draws
    /// nothing.
    SectionEnd {
        /// The level of the section around, 0 for none: every deeper one ends.
        level: u8,
        /// The last line of the text, as the parse's source map records it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<BlockId>,
    },
    Paragraph {
        content: Vec<InlineNode>,
        /// The classes of its element, which only Markdown writes.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        classes: Vec<String>,
        /// The lines the block was written over, as the parse's source map
        /// records them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<BlockId>,
    },
    Directive {
        directive: Directive,
        /// The marker's lines, where an editor's outline and a definition
        /// lead, as the parse's source map records them
        /// (`docs/decisions/045-definition-spans.md`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<BlockId>,
    },
    /// `.. _name:` — an internal target, labelling what follows — or
    /// `.. _name: destination`, which is a URI or another target's name.
    Target {
        /// The label, with the span of its characters.
        name: Named<TargetName>,
        destination: Option<LinkDestination>,
        /// Where the target was written, which the label's definition is, as
        /// the parse's source map records it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<BlockId>,
    },
    /// `.. __: destination`, or `__ destination` for short, consumed in order
    /// by anonymous references. Without a destination it is an internal
    /// target, leading to what follows as `.. _name:` does.
    AnonymousTarget {
        destination: Option<LinkDestination>,
        /// Where the target was written, as the parse's source map records
        /// it: an alias (`.. __: name_`) uses the label it names there.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<BlockId>,
    },
    BulletList {
        bullet: char,
        items: Vec<ListItem>,
        /// The classes of its element, which only Markdown writes.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        classes: Vec<String>,
    },
    /// An enumerated (ordered) list.
    ///
    /// `start` is the *list's* enumerator, not the first item's content: it
    /// carries the enumeration sequence, the punctuation format, and the
    /// ordinal the list begins at — docutils' `enumtype`/`prefix`/`suffix`/
    /// `start` attributes bundled into one validated value. Item *n* is
    /// implicitly `start` advanced *n-1* times, because the parser only keeps
    /// consecutive enumerators in one list: any break in the sequence, format
    /// or ordering starts a new list instead of being recorded here.
    EnumeratedList {
        start: Enumerator,
        items: Vec<ListItem>,
        /// The classes of its element, which only Markdown writes.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        classes: Vec<String>,
    },
    DefinitionList {
        items: Vec<DefinitionListItem>,
        /// The classes of its element, which only Markdown writes.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        classes: Vec<String>,
    },
    /// An option list (`-h, --help  Show this help.`), documenting a
    /// program's command-line options. See [`OptionListItem`] for the
    /// option-marker grammar.
    OptionList { items: Vec<OptionListItem> },
    /// A table without options: a grid table (`+---+---+` / `|` / `=`
    /// ASCII-art syntax), a simple one or one in Markdown. `header_rows`
    /// is empty when the table has no `=`-separated header.
    Table {
        header_rows: Vec<TableRow>,
        body_rows: Vec<TableRow>,
        /// The classes of its element, which only Markdown writes.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        classes: Vec<String>,
        /// The lines the block was written over, as the parse's source map
        /// records them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<BlockId>,
    },
    /// A literal block introduced by a `::` paragraph ending or a standalone
    /// `::`. The option-bearing directive forms live in
    /// [`Directive::CodeBlock`](crate::Directive::CodeBlock) instead.
    LiteralBlock {
        /// Always [`CodeLanguage::Inherit`] as parsed — a `::` block has no
        /// syntax for naming a language. It is still highlighted, taking its
        /// language from the enclosing `.. highlight::` exactly as Sphinx
        /// does, which is why this is a language and not a `bool`.
        language: CodeLanguage,
        /// Verbatim content with common leading indentation stripped.
        content: String,
        /// The lines from the `::` to the block's last, as the parse's
        /// source map records them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<BlockId>,
    },
    /// A docutils *doctest block*: a text block beginning with `>>> ` and
    /// ending at a blank line, with no directive introducing it.
    ///
    /// Deliberately its own variant rather than a flag on [`Self::LiteralBlock`].
    /// The distinction is not cosmetic: a `::`-introduced literal block is
    /// *never* executed, while a doctest block *is* — Sphinx tests these by
    /// default and places them in the `default` group, sharing one Python
    /// namespace with any `.. doctest::` directives in the same document.
    /// Expressing that as a boolean on one variant would make the two
    /// confusable; separate variants make a mix-up a type error.
    DoctestBlock {
        content: HashedContent,
        /// The lines the block was written over, as the parse's source map
        /// records them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<BlockId>,
    },
    /// Lines of raw HTML, which go to the page as written. Only Markdown
    /// writes them; they are trusted as those of [`InlineNode::RawHtml`] are.
    /// An element may start in one of these and end in another, with blocks
    /// between them.
    RawHtml {
        /// The lines, without the last one's ending.
        html: String,
        /// The lines the block was written over, as the parse's source map
        /// records them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<BlockId>,
    },
    /// A comment: `.. text` or `..` followed by an indented body, or `% text`
    /// and `+++` in Markdown.
    /// Comments produce no output and are discarded during rendering.
    Comment,
    /// A transition (horizontal rule): 4+ repeated punctuation characters on their own
    /// line, blank-line-delimited. Renders as `<hr />`.
    Transition {
        /// The lines the block was written over, as the parse's source map
        /// records them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<BlockId>,
    },
    /// A block quote: a text block indented relative to its surrounding
    /// context with no preceding directive/list marker — indentation is the
    /// sole markup indicator. May end with an attribution (`-- Author`),
    /// parsed as inline markup rather than plain text so it can itself carry
    /// emphasis or a cross-reference.
    BlockQuote {
        content: Vec<Node>,
        attribution: Option<Vec<InlineNode>>,
        /// The classes of its element, which only Markdown writes.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        classes: Vec<String>,
        /// The lines the block was written over, as the parse's source map
        /// records them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<BlockId>,
    },
    /// A line block (`| text`): a sequence of lines rendered without
    /// paragraph reflow, for poetry and addresses. Nesting is expressed
    /// purely through the indentation of the text after each `|` — an item
    /// indented further than its siblings becomes a [`LineBlockItem::Nested`]
    /// run rather than a sibling [`LineBlockItem::Line`], grouped once here
    /// at parse time (docutils' `nest_line_block_segment`) rather than on
    /// every render.
    LineBlock {
        items: Vec<LineBlockItem>,
        /// The lines the block was written over, as the parse's source map
        /// records them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        block: Option<BlockId>,
    },
}

impl Node {
    /// A paragraph of `content`, recorded at no lines yet — the parser's
    /// block loop records them once the paragraph's extent is known.
    #[must_use]
    pub fn paragraph(content: Vec<InlineNode>) -> Self {
        Self::Paragraph {
            content,
            block: None,
            classes: Vec::new(),
        }
    }

    /// A node of `directive`, recorded at no lines yet — the directive
    /// parser records its marker's once the directive is read.
    #[must_use]
    pub fn directive(directive: Directive) -> Self {
        Self::Directive {
            directive,
            block: None,
        }
    }

    /// Whether this is an internal target — `.. _name:` or the anonymous
    /// `.. __:` — which stands for the element after it. A run of them
    /// all stand for the same element, as docutils' `PropagateTargets` hands
    /// each on to the next.
    #[must_use]
    pub fn is_internal_target(&self) -> bool {
        matches!(
            self,
            Self::Target {
                destination: None,
                ..
            } | Self::AnonymousTarget {
                destination: None,
                ..
            }
        )
    }

    /// Whether a target above this node stands for what follows it instead:
    /// for another internal target, and for a directive that leaves no element
    /// of its own on the page. Sphinx's `.. program::`,
    /// `.. py:currentmodule::` and `.. c:namespace::` return no node, and it
    /// moves an `.. index::` ahead of the targets above it
    /// (`ReorderConsecutiveTargetAndIndexNodes`). A comment, a
    /// `.. highlight::` and a substitution definition do leave a node, which
    /// docutils moves no target past. The end of an embedded text is no node of
    /// docutils', which goes on with what follows the section.
    #[must_use]
    pub fn hands_targets_on(&self) -> bool {
        self.is_internal_target()
            || matches!(
                self,
                Self::SectionEnd { .. }
                    | Self::Directive {
                        directive: Directive::Index { .. }
                            | Directive::PyCurrentModule { .. }
                            | Directive::CNamespace { .. }
                            | Directive::CNamespacePush { .. }
                            | Directive::CNamespacePop
                            | Directive::StdProgram { .. },
                        ..
                    }
            )
    }

    /// The level down to which the sections open before this node stay open,
    /// every deeper one ending here; `None` for a node that ends none. What
    /// [`OpenSections::close_deeper_than`](crate::OpenSections::close_deeper_than)
    /// is told at each top-level node.
    #[must_use]
    pub const fn sections_kept_open(&self) -> Option<u8> {
        match self {
            Self::Heading { level, .. } => Some(level.saturating_sub(1)),
            Self::SectionEnd { level, .. } => Some(*level),
            _ => None,
        }
    }

    /// The lines this node was written over, when the parse recorded them:
    /// its handle into the [`SourceMap`](crate::SourceMap).
    #[must_use]
    pub fn block(&self) -> Option<BlockId> {
        match self {
            Self::Heading { block, .. }
            | Self::SectionEnd { block, .. }
            | Self::Paragraph { block, .. }
            | Self::Directive { block, .. }
            | Self::Target { block, .. }
            | Self::AnonymousTarget { block, .. }
            | Self::Table { block, .. }
            | Self::LiteralBlock { block, .. }
            | Self::DoctestBlock { block, .. }
            | Self::RawHtml { block, .. }
            | Self::Transition { block }
            | Self::BlockQuote { block, .. }
            | Self::LineBlock { block, .. } => *block,
            Self::BulletList { .. }
            | Self::EnumeratedList { .. }
            | Self::DefinitionList { .. }
            | Self::OptionList { .. }
            | Self::Comment => None,
        }
    }

    /// Where this node's [`Self::block`] is kept, for the parser to record
    /// it — `None` for a node that is never placed: a list, whose items are,
    /// and a comment.
    pub fn block_mut(&mut self) -> Option<&mut Option<BlockId>> {
        match self {
            Self::Heading { block, .. }
            | Self::SectionEnd { block, .. }
            | Self::Paragraph { block, .. }
            | Self::Directive { block, .. }
            | Self::Target { block, .. }
            | Self::AnonymousTarget { block, .. }
            | Self::Table { block, .. }
            | Self::LiteralBlock { block, .. }
            | Self::DoctestBlock { block, .. }
            | Self::RawHtml { block, .. }
            | Self::Transition { block }
            | Self::BlockQuote { block, .. }
            | Self::LineBlock { block, .. } => Some(block),
            Self::BulletList { .. }
            | Self::EnumeratedList { .. }
            | Self::DefinitionList { .. }
            | Self::OptionList { .. }
            | Self::Comment => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::TableCell;

    #[test]
    fn test_is_internal_target_tells_a_target_without_a_destination() {
        // Given
        let named = |destination| Node::Target {
            name: TargetName::new("a").into(),
            destination,
            block: None,
        };
        let uri = || Some(LinkDestination::Uri("https://example.org".to_string()));

        // When / Then
        assert!(named(None).is_internal_target());
        assert!(
            Node::AnonymousTarget {
                destination: None,
                block: None
            }
            .is_internal_target()
        );
        assert!(!named(uri()).is_internal_target());
        assert!(
            !Node::AnonymousTarget {
                destination: uri(),
                block: None
            }
            .is_internal_target()
        );
        assert!(!Node::Comment.is_internal_target());
    }

    #[test]
    fn test_hands_targets_on_past_directives_without_an_element() {
        // When / Then
        assert!(
            Node::AnonymousTarget {
                destination: None,
                block: None
            }
            .hands_targets_on()
        );
        assert!(Node::directive(Directive::CNamespacePop).hands_targets_on());
        assert!(Node::directive(Directive::PyCurrentModule { module: None }).hands_targets_on());
        assert!(!Node::Comment.hands_targets_on());
        assert!(
            !Node::directive(Directive::SeeAlso {
                body: Vec::new(),
                classes: Vec::new(),
                name: None,
            })
            .hands_targets_on()
        );
    }

    #[test]
    fn test_sections_kept_open_are_those_a_node_does_not_end() {
        // Given
        let heading = |level| Node::Heading {
            level,
            name: None,
            text: Vec::new(),
            slug: None,
            block: None,
            classes: Vec::new(),
        };
        let end = Node::SectionEnd {
            level: 2,
            block: None,
        };

        // When / Then
        assert_eq!(heading(1).sections_kept_open(), Some(0));
        assert_eq!(heading(3).sections_kept_open(), Some(2));
        assert_eq!(end.sections_kept_open(), Some(2));
        assert_eq!(Node::Comment.sections_kept_open(), None);
        assert!(end.hands_targets_on(), "to what follows the section");
    }

    #[test]
    fn test_section_end_serialization_roundtrip() {
        // Given
        let end = Node::SectionEnd {
            level: 0,
            block: None,
        };

        // When
        let json = serde_json::to_string(&end).expect("serializes");

        // Then
        assert_eq!(json, r#"{"SectionEnd":{"level":0}}"#);
        assert_eq!(
            serde_json::from_str::<Node>(&json).expect("reads back"),
            end
        );
    }

    #[test]
    fn test_table_node_serialization_roundtrip() {
        // Given
        let node = Node::Table {
            header_rows: vec![TableRow {
                cells: vec![TableCell {
                    colspan: 1,
                    rowspan: 1,
                    align: None,
                    content: vec![Node::paragraph(vec![InlineNode::Text(
                        "Header".to_string(),
                    )])],
                }],
            }],
            body_rows: vec![TableRow {
                cells: vec![TableCell {
                    colspan: 2,
                    rowspan: 3,
                    align: None,
                    content: vec![Node::paragraph(vec![InlineNode::Text("Body".to_string())])],
                }],
            }],
            block: None,
            classes: Vec::new(),
        };

        // When
        let json = serde_json::to_string(&node).expect("Failed to serialize");
        let deserialized: Node = serde_json::from_str(&json).expect("Failed to deserialize");

        // Then
        assert_eq!(node, deserialized);
    }

    #[test]
    fn test_block_quote_node_serialization_roundtrip() {
        // Given
        let node = Node::BlockQuote {
            content: vec![Node::paragraph(vec![InlineNode::Text(
                "Quoted.".to_string(),
            )])],
            attribution: Some(vec![InlineNode::Text("Sherlock Holmes".to_string())]),
            block: None,
            classes: Vec::new(),
        };

        // When
        let json = serde_json::to_string(&node).expect("Failed to serialize");
        let deserialized: Node = serde_json::from_str(&json).expect("Failed to deserialize");

        // Then
        assert_eq!(node, deserialized);
    }

    #[test]
    fn test_line_block_node_serialization_roundtrip() {
        // Given
        let node = Node::LineBlock {
            items: vec![
                LineBlockItem::Line(vec![InlineNode::Text("First line.".to_string())]),
                LineBlockItem::Nested(vec![LineBlockItem::Line(vec![InlineNode::Text(
                    "Nested line.".to_string(),
                )])]),
                LineBlockItem::Line(vec![]),
            ],
            block: None,
        };

        // When
        let json = serde_json::to_string(&node).expect("Failed to serialize");
        let deserialized: Node = serde_json::from_str(&json).expect("Failed to deserialize");

        // Then
        assert_eq!(node, deserialized);
    }

    #[test]
    fn test_paragraph_and_directive_build_unplaced_nodes() {
        // Given / When
        let paragraph = Node::paragraph(vec![InlineNode::Text("A.".to_string())]);
        let directive = Node::directive(Directive::CNamespace { namespace: None });

        // Then
        assert_eq!(
            paragraph,
            Node::Paragraph {
                content: vec![InlineNode::Text("A.".to_string())],
                block: None,
                classes: Vec::new(),
            }
        );
        assert_eq!(
            directive,
            Node::Directive {
                directive: Directive::CNamespace { namespace: None },
                block: None,
            }
        );
    }

    #[test]
    fn test_block_reads_back_what_block_mut_records() {
        // Given
        let mut map = crate::SourceMap::default();
        let id = map.record_block_lines(crate::Span::new(
            crate::Position::new(1, 1),
            crate::Position::new(1, 5),
        ));
        let mut node = Node::paragraph(Vec::new());

        // When
        *node.block_mut().expect("a paragraph is placed") = Some(id);

        // Then
        assert_eq!(node.block(), Some(id));
    }

    #[test]
    fn test_a_list_and_a_comment_take_no_lines() {
        // Given
        let mut list = Node::BulletList {
            bullet: '-',
            items: vec![],
            classes: Vec::new(),
        };

        // When / Then — a list's items are placed, not the list
        assert_eq!(list.block_mut(), None);
        assert_eq!(list.block(), None);
        assert_eq!(Node::Comment.block(), None);
        let mut raw = Node::RawHtml {
            html: "<hr>".to_string(),
            block: None,
        };
        assert_eq!(raw.block(), None);
        assert_eq!(raw.block_mut(), Some(&mut None));
    }

    #[test]
    fn test_an_unplaced_block_is_left_out_of_the_ast_file() {
        // Given
        let node = Node::Transition { block: None };

        // When
        let json = serde_json::to_string(&node).expect("serializes");

        // Then
        assert_eq!(json, r#"{"Transition":{}}"#);
    }
}
