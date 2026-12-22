//! The preview: one document's finished page, as the build would write it,
//! rendered against the project's current index (roadmap #22).
//!
//! The editor asks with a `rinx/preview` request rather than starting a
//! process per edit, so the page reads every document's latest parse: a
//! title changed in another file shows in the sidebar at once, without a
//! build. The page is assembled by `rinx_renderer::render_document_page`,
//! the build's own render action's call, so the two cannot differ but in the
//! stylesheet's address.
//!
//! A `rinx_site` names its template, stylesheet and entity templates
//! ([`Presentation`](crate::project::Presentation)); every other project has the build's defaults, embedded
//! here. Each file is read when the page is rendered, so an edit to one shows
//! on the next preview.
//!
//! A webview loads neither a `file:` address nor one relative to a page that
//! was never written, so the files a page shows are linked under the
//! `resourceRoot` the client serves the file system under ([`ResourceRoot`]):
//! the stylesheet, and each image where it lies on the disk rather than in the
//! `_images/` the build would copy it into (roadmap #23) — an authored one in
//! the source tree, a generated one under Bazel's execution root. Each linked
//! address names when its file was modified, so an edited file is loaded anew
//! rather than shown as the client cached it. A file the
//! client serves no folder of is out of its reach, so it is embedded as a
//! `data:` address instead; only an image the server cannot read links into
//! `_images/`, drawn missing. Without a `resourceRoot` the page is the
//! build's own: an image links into `_images/`, and a `:loading: embed` one is
//! embedded from its bytes, as the build's embed action does (ADR-007).
//!
//! `page` renders the page; `resources` says where it finds each file.

mod page;
mod resources;

pub use page::{
    PREVIEW_METHOD, PreviewParams, PreviewRefusal, PreviewResult, PreviewSettings, render_preview,
    render_preview_alone,
};
pub use resources::ResourceRoot;
