//! Whether a parse is still at the head of its document, where a field list is
//! the document's metadata, and the metadata it found there.
//!
//! docutils' `DocInfo` transform takes the first element of a document that is
//! not `PreBibliographic`, and Sphinx reads its metadata off what that made. A
//! comment, a target or a substitution definition may therefore stand above
//! the field list; a title may not, since Sphinx turns `doctitle_xform` off
//! and so keeps the title inside a section.
//!
//! State a parse carries, like [`crate::document_roles`], because the head
//! runs on through an `.. include::` and out of the `rst_prolog`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use rinx_ast::{Directive, DocTestBlock, DomainObjectBody, Node};

/// The head of one document: open until its metadata or any content is read.
#[derive(Debug, Default)]
pub(crate) struct DocumentHead {
    fields: RefCell<BTreeMap<String, String>>,
    ended: Cell<bool>,
    discards: bool,
}

impl DocumentHead {
    /// The head of a Markdown file another document includes, whose front
    /// matter is about the file on its own: it is read, to be left out.
    pub(crate) fn discarding() -> Self {
        Self {
            discards: true,
            ..Self::default()
        }
    }

    /// Whether the metadata read here is that of no document.
    pub(crate) const fn is_discarding(&self) -> bool {
        self.discards
    }

    /// Whether the metadata was read already.
    pub(crate) fn has_fields(&self) -> bool {
        !self.fields.borrow().is_empty()
    }

    /// Whether a field list read now is the document's metadata.
    pub(crate) fn is_open(&self) -> bool {
        !self.ended.get()
    }

    /// Ends the head at the field list holding `fields`.
    pub(crate) fn end_with_fields(&self, fields: BTreeMap<String, String>) {
        self.fields.replace(fields);
        self.ended.set(true);
    }

    /// Ends the head if any of `nodes`, just read, is content.
    pub(crate) fn pass(&self, nodes: &[Node]) {
        if !nodes.iter().all(may_precede_metadata) {
            self.ended.set(true);
        }
    }

    /// The document's metadata, once it is parsed.
    pub(crate) fn into_fields(self) -> BTreeMap<String, String> {
        self.fields.into_inner()
    }
}

/// The directives this build does not support whose nodes docutils and Sphinx
/// pass over looking for the metadata. Any other unsupported directive may
/// show content, so a field list below one stays on the page.
const PASSED_OVER_DIRECTIVES: &[&str] = &[
    "codeauthor",
    "default-domain",
    "footer",
    "header",
    "meta",
    "raw",
    "sectionauthor",
    "title",
];

/// Whether `node` is what docutils calls `PreBibliographic`, or stands for a
/// directive leaving nothing else in Sphinx's doctree.
fn may_precede_metadata(node: &Node) -> bool {
    match node {
        Node::Comment | Node::Target { .. } | Node::AnonymousTarget { .. } => true,
        Node::Directive { directive, .. } => match directive {
            Directive::SubstitutionDefinition(_)
            | Directive::Index { .. }
            | Directive::Sectnum(_)
            | Directive::PyCurrentModule { .. }
            | Directive::CNamespace { .. }
            | Directive::CNamespacePush { .. }
            | Directive::CNamespacePop
            | Directive::StdProgram { .. }
            | Directive::DocTest(DocTestBlock::Setup { .. } | DocTestBlock::Cleanup { .. }) => true,
            Directive::DomainObject {
                object: DomainObjectBody::PyModule { body, .. },
            } => body.is_empty(),
            Directive::Unknown { name, body, .. } => {
                PASSED_OVER_DIRECTIVES
                    .iter()
                    .any(|passed| name.eq_ignore_ascii_case(passed))
                    // Its body, if any, stays on the page.
                    || (name.eq_ignore_ascii_case("rst-class") && body.is_empty())
            }
            _ => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unknown(name: &str) -> Node {
        unknown_with_body(name, "")
    }

    fn unknown_with_body(name: &str, body: &str) -> Node {
        Node::directive(Directive::Unknown {
            name: name.to_string(),
            argument: String::new(),
            body: body.to_string(),
            source: String::new(),
        })
    }

    #[test]
    fn test_a_head_stays_open_past_what_may_precede_metadata() {
        // Given
        let head = DocumentHead::default();

        // When
        head.pass(&[]);
        head.pass(&[Node::Comment, unknown("raw")]);

        // Then
        assert!(head.is_open());
    }

    #[test]
    fn test_content_ends_a_head_without_fields() {
        // Given
        let head = DocumentHead::default();

        // When
        head.pass(&[Node::Comment, Node::paragraph(Vec::new())]);

        // Then
        assert!(!head.is_open());
        assert!(head.into_fields().is_empty());
    }

    #[test]
    fn test_fields_end_a_head_and_are_kept() {
        // Given
        let head = DocumentHead::default();
        let fields = BTreeMap::from([("orphan".to_string(), String::new())]);

        // When
        head.end_with_fields(fields.clone());

        // Then
        assert!(!head.is_open());
        assert_eq!(head.into_fields(), fields);
    }

    #[test]
    fn test_has_fields_once_there_are_some() {
        // Given
        let head = DocumentHead::default();
        assert!(!head.has_fields());

        // When
        head.end_with_fields(BTreeMap::from([("a".to_string(), String::new())]));

        // Then
        assert!(head.has_fields());
    }

    #[test]
    fn test_a_discarding_head_is_open_as_any_other() {
        // Given
        let head = DocumentHead::discarding();

        // When / Then
        assert!(head.is_open() && head.is_discarding());
        assert!(!DocumentHead::default().is_discarding());
    }

    #[test]
    fn test_may_precede_metadata_only_below_unsupported_directives_that_show_nothing() {
        // Given / When / Then
        assert!(may_precede_metadata(&unknown("Meta")));
        assert!(may_precede_metadata(&unknown("rst-class")));
        assert!(!may_precede_metadata(&unknown_with_body(
            "rst-class",
            "Text."
        )));
        assert!(!may_precede_metadata(&unknown("only")));
        assert!(!may_precede_metadata(&unknown("automodule")));
    }
}
