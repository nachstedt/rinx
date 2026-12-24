//! The one place that writes the `<a>` of a link inline content holds.
//!
//! HTML forbids an `<a>` inside another, and a browser reading one ends the
//! outer link where the inner starts. A link's text can hold a reference in
//! Markdown, as in ``[see {ref}`setup`](https://example.org)``. The outer link
//! is the one that stays: it is what the author wrote around the rest. The
//! inner one is drawn as anywhere else, but for its `<a>`: a reference still
//! shows the title of what it refers to, and one that leads nowhere is still
//! reported.
//!
//! [`RenderCtx::links`] says whether a link is open. Whatever renders inline
//! content writes its links through [`LinkWriter::write_link`] or
//! [`render_link`], which ask it, and never an `<a>` itself; the tests at the
//! end of this module go over every kind of node, and over the sources.

use std::fmt::{self, Write as _};
use std::ops::{Deref, DerefMut};

use crate::RenderCtx;

/// Whether what is being rendered stands inside a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinkState {
    /// No link is open, so one may be written.
    Outside,
    /// A link is open, and what it holds may have none of its own.
    Inside,
}

/// The HTML being written, together with whether a link may be written to it.
///
/// What a function that writes a link takes in place of the `String`, so that
/// it cannot be called without saying where the link would stand.
pub(crate) struct LinkWriter<'a> {
    html: &'a mut String,
    state: LinkState,
}

impl<'a> LinkWriter<'a> {
    pub(crate) const fn new(html: &'a mut String, state: LinkState) -> Self {
        Self { html, state }
    }

    /// Writes `content` as a link whose `<a>` has `attributes`, both already
    /// escaped — or `content` alone inside another link.
    pub(crate) fn write_link(
        &mut self,
        attributes: fmt::Arguments<'_>,
        content: impl fmt::Display,
    ) {
        let _ = match self.state {
            LinkState::Outside => write!(self.html, "<a {attributes}>{content}</a>"),
            LinkState::Inside => write!(self.html, "{content}"),
        };
    }
}

impl Deref for LinkWriter<'_> {
    type Target = String;

    fn deref(&self) -> &String {
        self.html
    }
}

impl DerefMut for LinkWriter<'_> {
    fn deref_mut(&mut self) -> &mut String {
        self.html
    }
}

/// Writes what `content` renders as a link whose `<a>` has `attributes`,
/// already escaped — or that content alone inside another link.
pub(crate) fn render_link(
    html: &mut String,
    attributes: &str,
    ctx: &mut RenderCtx<'_>,
    content: impl FnOnce(&mut String, &mut RenderCtx<'_>),
) {
    if ctx.links == LinkState::Inside {
        content(html, ctx);
        return;
    }
    let _ = write!(html, "<a {attributes}>");
    render_inside_link(html, ctx, content);
    html.push_str("</a>");
}

/// Renders `content` as what stands in a link the caller writes the `<a>` of.
pub(crate) fn render_inside_link(
    html: &mut String,
    ctx: &mut RenderCtx<'_>,
    content: impl FnOnce(&mut String, &mut RenderCtx<'_>),
) {
    let around = std::mem::replace(&mut ctx.links, LinkState::Inside);
    content(html, ctx);
    ctx.links = around;
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::blocks::render_test_support::with_ctx;

    #[test]
    fn test_write_link_writes_the_content_alone_inside_a_link() {
        for (state, expected) in [
            (LinkState::Outside, "a <a href=\"#x\"><b>x</b></a>"),
            (LinkState::Inside, "a <b>x</b>"),
        ] {
            // Given
            let mut html = "a ".to_string();

            // When
            LinkWriter::new(&mut html, state).write_link(format_args!("href=\"#x\""), "<b>x</b>");

            // Then
            assert_eq!(html, expected);
        }
    }

    #[test]
    fn test_a_link_writer_is_written_to_like_the_string_it_holds() {
        // Given
        let mut html = String::new();
        let mut writer = LinkWriter::new(&mut html, LinkState::Inside);

        // When
        writer.push('a');
        let _ = write!(writer, "{}", 1);

        // Then
        assert_eq!(writer.as_str(), "a1");
        assert_eq!(html, "a1");
    }

    #[test]
    fn test_render_link_keeps_the_outermost_link_and_ends_with_it() {
        // Given
        let mut html = String::new();

        // When
        with_ctx(|ctx| {
            render_link(&mut html, "href=\"#a\"", ctx, |html, ctx| {
                render_link(html, "href=\"#b\"", ctx, |html, _| html.push('b'));
                assert_eq!(ctx.links, LinkState::Inside);
            });
            render_link(&mut html, "href=\"#c\"", ctx, |html, _| html.push('c'));
        });

        // Then
        assert_eq!(html, "<a href=\"#a\">b</a><a href=\"#c\">c</a>");
    }

    #[test]
    fn test_render_inside_link_restores_the_state_around_it() {
        // Given
        let mut html = String::new();

        // When / Then
        with_ctx(|ctx| {
            render_inside_link(&mut html, ctx, |_, ctx| {
                render_inside_link(&mut String::new(), ctx, |_, _| {});
                assert_eq!(ctx.links, LinkState::Inside);
            });
            assert_eq!(ctx.links, LinkState::Outside);
        });
    }

    /// Every source file below `directory`.
    fn sources(directory: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(directory).expect("a directory") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                found.extend(sources(&path));
            } else {
                found.push(path);
            }
        }
        found
    }

    #[test]
    fn test_what_renders_inline_content_writes_no_link_of_its_own() {
        // Given — a link written past this module would stand in another
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = sources(&source.join("inline"));
        assert!(files.len() > 20);
        files.push(source.join("blocks/image.rs"));

        for file in files {
            if file.to_string_lossy().ends_with("_tests.rs") {
                continue;
            }

            // When
            let text = std::fs::read_to_string(&file).expect("a source file");
            let code = text.split("#[cfg(test)]\nmod tests").next().unwrap_or("");
            let written = code
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .find(|line| line.contains("<a ") || line.contains("</a>"));

            // Then
            assert_eq!(written, None, "{}", file.display());
        }
    }
}
