//! Renders the search page (`search.html`): what `search.js` fills with
//! the results of the query in the page's address, for a reader who wants the
//! whole list rather than the dialog's first rows
//! (`docs/decisions/053-search.md`).

use anyhow::Result;
use rinx_index::{ProjectIndex, SEARCH_PAGE};

use super::layout::{SEARCH_SCRIPT, site_root};
use crate::config::SiteConfig;

/// The page's heading and title.
const TITLE: &str = "Search";

/// The page's body. It is all a search needs, so that the page also works in a
/// site whose own template ignores `search`: it loads the script itself, which
/// finds the `<div>` by its attribute and reads from it the way to the site
/// root and to this page. All three are the values the template gets, whose
/// own markup may load the script a second time.
fn body() -> String {
    let path = SEARCH_PAGE.path;
    let root = site_root(path);
    let script = crate::css_relative_path(path, SEARCH_SCRIPT);
    let page_href = crate::css_relative_path(path, path);
    format!(
        "<h1>{TITLE}</h1>\n\
         <div class=\"search-results-page\" data-search-page data-root=\"{root}\" \
         data-page=\"{page_href}\"></div>\n\
         <noscript><p>Searching this documentation needs JavaScript, which is turned off in \
         your browser.</p></noscript>\n\
         <script defer src=\"{script}\"></script>\n"
    )
}

/// Renders the full `search.html` page, wrapped in the site's page chrome via
/// [`crate::render_page`].
///
/// # Errors
///
/// Returns an error if the template cannot be parsed or rendered.
pub fn render_search_page(
    index: &ProjectIndex,
    config: &SiteConfig,
    template_str: &str,
) -> Result<String> {
    let css_path = crate::css_relative_path(SEARCH_PAGE.path, "default.css");
    crate::render_page(
        &body(),
        template_str,
        config,
        // Like the general index, not a document: no place in the reading
        // order, but the same sidebar as every other page.
        &crate::PageMeta {
            css_path: &css_path,
            page_title: TITLE,
            doc_path: SEARCH_PAGE.path,
            source_path: SEARCH_PAGE.path,
            has_genindex: index.has_genindex_entries(),
            ..crate::PageMeta::default()
        }
        .with_navigation(index, config),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index_with_search() -> ProjectIndex {
        ProjectIndex {
            search: true,
            ..ProjectIndex::default()
        }
    }

    #[test]
    fn test_render_search_page_holds_the_element_the_script_fills() {
        // Given / When
        let html =
            render_search_page(&index_with_search(), &SiteConfig::default(), "{{ body }}").unwrap();

        // Then
        assert!(html.contains("<h1>Search</h1>"), "{html}");
        let element = "<div class=\"search-results-page\" data-search-page \
                       data-root=\"./\" data-page=\"search.html\"></div>";
        assert!(html.contains(element), "{html}");
        assert!(html.contains("<noscript><p>"), "{html}");
        // The template shows the body alone, so nothing else loads it.
        assert!(
            html.contains("<script defer src=\"search.js\"></script>"),
            "{html}"
        );
    }

    #[test]
    fn test_render_search_page_is_a_page_of_the_site_root() {
        // Given
        let template = "{{ page_title }}|{{ css_path }}|{{ search.root }}|{{ search.script }}";

        // When
        let html =
            render_search_page(&index_with_search(), &SiteConfig::default(), template).unwrap();

        // Then
        assert_eq!(html, "Search|default.css|./|search.js");
    }

    #[test]
    fn test_render_search_page_reports_a_broken_template() {
        // Given / When
        let result = render_search_page(&index_with_search(), &SiteConfig::default(), "{% if %}");

        // Then
        assert!(result.is_err());
    }
}
