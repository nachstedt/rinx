//! The two sources of a `.. markup-example::`, as they are read.
//!
//! Its content is parsed like any other, so that comments and mistakes in it are
//! treated as everywhere. A `.. rst-example::` or `.. myst-example::` standing
//! there gives no node but adds itself here, for the directive around it to
//! compare and join.
//!
//! The page holds the result of the reStructuredText only. The Markdown is
//! therefore read apart: with what the document had defined above the pair, and
//! leaving nothing behind.

use std::cell::RefCell;

use rinx_ast::RstExample;

use crate::context::ParseCtx;
use crate::document_roles::DocumentRoles;
use crate::myst::MarkdownState;
use crate::section_levels::SectionLevels;

/// The sources of one `.. markup-example::`, and how they are to be read.
#[derive(Debug)]
pub(crate) struct ExamplePair {
    /// Whether the sources are rendered: not with `:no-result:`.
    has_result: bool,
    sources: RefCell<Vec<RstExample>>,
    above: DefinedAbove,
}

/// What the document had defined above a pair.
#[derive(Debug)]
struct DefinedAbove {
    roles: Option<DocumentRoles>,
    highlighted: Option<String>,
    section_levels: SectionLevels,
}

impl ExamplePair {
    /// A pair without sources yet, standing where `ctx` is.
    pub(crate) fn new(
        has_result: bool,
        section_levels: &SectionLevels,
        ctx: &ParseCtx<'_>,
    ) -> Self {
        Self {
            has_result,
            sources: RefCell::default(),
            above: DefinedAbove {
                roles: ctx.document_roles().cloned(),
                highlighted: ctx.markdown_state().and_then(MarkdownState::last_highlight),
                section_levels: section_levels.clone(),
            },
        }
    }

    /// Whether the sources are rendered.
    pub(crate) const fn has_result(&self) -> bool {
        self.has_result
    }

    /// Adds a source, behind those written before it.
    pub(crate) fn add(&self, source: RstExample) {
        self.sources.borrow_mut().push(source);
    }

    /// The sources, in the order written.
    pub(crate) fn into_sources(self) -> Vec<RstExample> {
        self.sources.into_inner()
    }

    /// Has `read` read a text under `ctx` as if it stood right below what is
    /// above the pair, forgetting all it defines.
    pub(crate) fn read_apart<T>(
        &self,
        ctx: &ParseCtx<'_>,
        read: impl FnOnce(&mut SectionLevels) -> T,
    ) -> T {
        let mut section_levels = self.above.section_levels.clone();
        let read = || read(&mut section_levels);
        let read = || match ctx.markdown_state() {
            Some(state) => state.apart(self.above.highlighted.clone(), read),
            None => read(),
        };
        match (ctx.document_roles(), &self.above.roles) {
            (Some(roles), Some(above)) => roles.with_roles_of(above, read),
            _ => read(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::default_role::DefaultRole;

    #[test]
    fn test_read_apart_knows_what_was_above_and_leaves_nothing_behind() {
        // Given
        let roles = DocumentRoles::default();
        let state = MarkdownState::default();
        state.highlight("c");
        let base = ParseCtx::default();
        let with_roles = base.with_document_roles(&roles);
        let ctx = with_roles.with_markdown_state(&state);
        let mut levels = SectionLevels::default();
        levels.of_markdown(1);
        let pair = ExamplePair::new(true, &levels, &ctx);
        state.highlight("python");
        roles.set_default(DefaultRole::default());

        // When
        let (language, default_role, level) = pair.read_apart(&ctx, |levels| {
            let language = state.last_highlight();
            state.highlight("rust");
            (language, roles.default_role(), levels.of_markdown(2).level)
        });

        // Then
        assert_eq!(
            (language.as_deref(), default_role, level),
            (Some("c"), None, 2)
        );
        assert_eq!(state.last_highlight().as_deref(), Some("python"));
        assert_eq!(roles.default_role(), Some(DefaultRole::default()));
    }

    #[test]
    fn test_read_apart_needs_no_state_of_a_document() {
        // Given
        let ctx = ParseCtx::default();
        let pair = ExamplePair::new(false, &SectionLevels::default(), &ctx);

        // When / Then
        assert_eq!(pair.read_apart(&ctx, |_| 1), 1);
        assert!(!pair.has_result());
        assert!(pair.into_sources().is_empty());
    }
}
