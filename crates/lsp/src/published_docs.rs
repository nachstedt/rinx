//! Where rinx's own documentation is published, for the links the server
//! hands an editor.
//!
//! One implementation for every such link: a page's address follows from where
//! its source lies in the workspace, and a test holds the two together.

/// The newest release's documentation, which redirects into its `vX.Y.Z/`
/// directory (ADR-024). Not a version of its own choosing, since the server
/// cannot know which published version it matches.
const LATEST_RELEASE: &str = "https://nachstedt.github.io/rinx/latest/";

/// A page of rinx's documentation the server links to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PublishedPage {
    /// What rinx supports of Sphinx.
    Compatibility,
    /// Every diagnostic code, generated from `DiagnosticCode::ALL` by
    /// `rinx diagnostic_codes_rst`.
    Diagnostics,
}

impl PublishedPage {
    /// The page's path without its extension: the site keeps the path its
    /// source has in the workspace, so `docs/` is part of it.
    const fn path(self) -> &'static str {
        match self {
            Self::Compatibility => "docs/compatibility",
            Self::Diagnostics => "docs/diagnostics",
        }
    }

    /// The address of the element with the id `anchor` on the page.
    pub(crate) fn section_url(self, anchor: &str) -> String {
        format!("{LATEST_RELEASE}{}.html#{anchor}", self.path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_section_url_names_the_page_and_the_section() {
        // Given / When
        let url = PublishedPage::Diagnostics.section_url("link-broken-ref");

        // Then
        assert_eq!(
            url,
            "https://nachstedt.github.io/rinx/latest/docs/diagnostics.html#link-broken-ref"
        );
    }

    #[test]
    fn test_a_pages_path_is_that_of_its_source_in_the_workspace() {
        // Given
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");

        for page in [PublishedPage::Compatibility, PublishedPage::Diagnostics] {
            // When
            let source = workspace.join(page.path()).with_extension("rst");

            // Then
            assert!(source.is_file(), "{page:?} has no source at {source:?}");
        }
    }
}
