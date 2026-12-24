//! Page-level rendering: everything that turns rendered body HTML into a
//! finished file.
//!
//! [`layout`] owns the `MiniJinja` template rendering and the CSS path
//! computation, delegating the sidebar's `.rst`-to-`.html` href rewriting to
//! [`nav_hrefs`]; [`document_page`] assembles one document's page from it,
//! for the build and the editor's preview alike; [`genindex`] and
//! [`modindex`] render the standalone general index and Python Module Index
//! pages from the project index, and [`search_page`] the page the site's
//! search lists its results on. [`search_document`] is what the full-text search
//! reads of a document, beside its page. All of them read site metadata from
//! [`crate::config`].

mod document_page;
mod genindex;
mod layout;
mod modindex;
mod search_document;
mod search_page;

pub use document_page::{page_title, render_document_page};
pub use genindex::render_genindex;
pub use layout::{PageMeta, css_relative_path, render_page};
pub use modindex::{MODINDEX_PATH, MODINDEX_TITLE, render_modindex};
pub use search_document::render_search_document;
#[cfg(test)]
pub(crate) use search_document::searched_markup;
pub use search_page::render_search_page;
