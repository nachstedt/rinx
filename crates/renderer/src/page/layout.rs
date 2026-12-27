//! Page-level rendering: CSS path computation and template rendering.

use crate::config::SiteConfig;
use crate::nav::{PageLink, ResolvedNavEntry, SidebarGroup, page_neighbors};
use anyhow::{Context, Result};
use minijinja::value::Serde;
use rinx_index::ProjectIndex;
use rinx_template::{describe_error, template_environment};

/// Computes the relative path from a document at `doc_path` to a file
/// at the site output root (e.g., `default.css`).
///
/// For a document at `team_a/index.rst`, this returns `../default.css`.
/// For a document at the root (`index.rst`), this returns `default.css`.
#[must_use]
pub fn css_relative_path(doc_path: &str, css_filename: &str) -> String {
    let depth = doc_path.matches('/').count();
    if depth == 0 {
        css_filename.to_string()
    } else {
        let prefix = "../".repeat(depth);
        format!("{prefix}{css_filename}")
    }
}

/// Per-page metadata [`render_page`] needs beyond the body/template/config
/// every page shares — bundled into one struct to keep `render_page`'s own
/// argument count down.
#[derive(Default)]
pub struct PageMeta<'a> {
    /// The relative path to the stylesheet.
    pub css_path: &'a str,
    pub page_title: &'a str,
    /// The `.rst` path of the page being rendered (used to compute relative
    /// links to other pages, e.g. via [`css_relative_path`]).
    pub doc_path: &'a str,
    /// The `.rst` path this page was parsed from, which is the key the
    /// navigation graph and the reading order are stored under.
    pub source_path: &'a str,
    /// The sidebar's navigation entries, already expanded and resolved. The
    /// template gets them as `nav_groups`, and without the captions as
    /// `nav_tree`.
    pub nav_groups: Vec<SidebarGroup>,
    /// Whether a `genindex_href` link (computed via [`css_relative_path`],
    /// since `genindex.html` always lives at the site root like
    /// `default.css`) is made available to the template — sites with no
    /// index entries get no dead link.
    pub has_genindex: bool,
    /// Whether the site writes a Python Module Index, making a
    /// `modindex_href` link (relative to this page, like `genindex_href`)
    /// available to the template. Filled in by [`Self::with_navigation`] from
    /// [`ProjectIndex::domain_indices`], the site's `domain_indices`.
    pub has_modindex: bool,
    /// Whether the site has a search, making `search` available to the
    /// template (see [`search_context`]). Filled in by
    /// [`Self::with_navigation`] from [`ProjectIndex::search`].
    pub has_search: bool,
    /// How many sets of tabs that switch together the body has. With any,
    /// `tabs` is available to the template (see [`tabs_context`]).
    pub synced_tab_sets: usize,
    /// The previous and next pages in reading order, for the template's
    /// page-relation links. Both `None` for a page no toctree reaches.
    pub previous: Option<PageLink>,
    pub next: Option<PageLink>,
}

impl PageMeta<'_> {
    /// Fills in everything that can be derived from the project index: the
    /// sidebar's entries, the page's neighbours, and whether the site writes
    /// a module index to link and has a search.
    ///
    /// The sidebar expands the *root documents'* toctrees, which is what makes
    /// it the same tree on every page while still marking the current one;
    /// `config` decides how much of it is nested (see
    /// [`SiteConfig::sidebar_tree`]).
    #[must_use]
    pub fn with_navigation(mut self, index: &ProjectIndex, config: &SiteConfig) -> Self {
        self.nav_groups =
            crate::nav::sidebar_groups(index, self.doc_path, self.source_path, config.sidebar_tree);
        let (previous, next) = page_neighbors(index, self.source_path, self.doc_path);
        self.previous = previous;
        self.next = next;
        self.has_modindex = index
            .domain_indices
            .contains(&rinx_index::DomainIndex::PyModindex);
        self.has_search = index.search;
        self
    }
}

/// Renders a page body into a full HTML document using a `MiniJinja` template.
///
/// The `template_str` is Jinja2-compatible markup loaded from an `.html` file.
/// The `body` is the inner HTML produced by [`crate::render()`]. The `config`
/// provides project metadata; `meta` provides everything specific to this
/// one page (see [`PageMeta`]).
///
/// # Errors
///
/// Returns an error if the template cannot be parsed or rendered.
pub fn render_page(
    body: &str,
    template_str: &str,
    config: &SiteConfig,
    meta: &PageMeta<'_>,
) -> Result<String> {
    let genindex_href = meta.has_genindex.then(|| {
        minijinja::Value::from_safe_string(css_relative_path(meta.doc_path, "genindex.html"))
    });

    let modindex_href = meta.has_modindex.then(|| {
        minijinja::Value::from_safe_string(css_relative_path(
            meta.doc_path,
            super::modindex::MODINDEX_PATH,
        ))
    });

    // Undefined rather than none, which `is defined` could not tell from it.
    let search = if meta.has_search {
        search_context(meta.doc_path)
    } else {
        minijinja::Value::UNDEFINED
    };
    let tabs = if meta.synced_tab_sets > 0 {
        tabs_context(meta.doc_path)
    } else {
        minijinja::Value::UNDEFINED
    };
    let version_switcher = version_switcher_context(config, meta.doc_path);
    let nav_tree: Vec<&ResolvedNavEntry> = meta
        .nav_groups
        .iter()
        .flat_map(|group| &group.entries)
        .collect();

    let mut env = template_environment();
    env.add_template("page.html", template_str)
        .context("Failed to parse template")?;
    let tmpl = env
        .get_template("page.html")
        .context("Template not found")?;
    let ctx = minijinja::context! {
        body => minijinja::Value::from_safe_string(body.to_string()),
        project => &config.project,
        version => &config.version,
        language => config.language.as_str(),
        css_path => minijinja::Value::from_safe_string(meta.css_path.to_string()),
        page_title => meta.page_title,
        nav_groups => Serde(&meta.nav_groups),
        nav_tree => Serde(&nav_tree),
        genindex_href => genindex_href,
        modindex_href => modindex_href,
        prev => Serde(&meta.previous),
        next => Serde(&meta.next),
        version_switcher => version_switcher,
        search => search,
        tabs => tabs,
    };
    tmpl.render(ctx)
        .map_err(|error| anyhow::Error::msg(describe_error(&error)))
        .context("Failed to render template")
}

/// The name `rinx_site` copies the search script under, at the site root.
pub(super) const SEARCH_SCRIPT: &str = "search.js";

/// What the template needs to offer the site's search on the page at
/// `doc_path`: where the script and the search page are, and `root`, the way
/// to the site root, which the script puts in front of every page it links
/// (`docs/decisions/053-search.md` §3).
fn search_context(doc_path: &str) -> minijinja::Value {
    let path = |file| minijinja::Value::from_safe_string(css_relative_path(doc_path, file));
    minijinja::context! {
        script => path(SEARCH_SCRIPT),
        root => minijinja::Value::from_safe_string(site_root(doc_path)),
        page_href => path(rinx_index::SEARCH_PAGE.path),
    }
}

/// The relative path from the page at `doc_path` to the site root, always
/// ending in `/`: `./` at the root itself, since an empty reference means the
/// page it is written on.
pub(super) fn site_root(doc_path: &str) -> String {
    let route = css_relative_path(doc_path, "");
    if route.is_empty() {
        "./".to_string()
    } else {
        route
    }
}

/// The name `rinx_site` copies the script for the tabs under, at the site root.
const TABS_SCRIPT: &str = "tabs.js";

/// What the template needs to switch all sets of tabs on the page at
/// `doc_path` together: where the script is.
fn tabs_context(doc_path: &str) -> minijinja::Value {
    minijinja::context! {
        script => minijinja::Value::from_safe_string(css_relative_path(doc_path, TABS_SCRIPT)),
    }
}

/// The name `rinx_site` copies the version switcher's script under, next to
/// the stylesheet at the site root.
const VERSION_SWITCHER_SCRIPT: &str = "version_switcher.js";

/// What the template needs to draw a version switcher on the page at
/// `doc_path` — where to fetch the version list and where the script is,
/// relative to this page — or nothing when the site configures none.
fn version_switcher_context(config: &SiteConfig, doc_path: &str) -> Option<minijinja::Value> {
    config.version_switcher.as_ref().map(|switcher| {
        minijinja::context! {
            // Escaped by the template like any text: a query string's `&`
            // must not be read as the start of a character reference.
            json_url => switcher.json_url.as_str(),
            script => minijinja::Value::from_safe_string(
                css_relative_path(doc_path, VERSION_SWITCHER_SCRIPT),
            ),
        }
    })
}

#[cfg(test)]
mod default_template_tests;
#[cfg(test)]
mod page_tests;
#[cfg(test)]
mod site_link_tests;
#[cfg(test)]
mod test_support;
