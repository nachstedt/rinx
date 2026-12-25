//! The one place that writes the `<a>` of a link inline content holds.
//!
//! HTML forbids an `<a>` inside another, and a browser reading one ends the
//! outer link where the inner starts. A link's text can hold a reference in
//! Markdown, as in ``[see {ref}`setup`](https://example.org)``. The outer link
//! is the one that stays: it is what the author wrote around the rest. The
//! inner one is drawn as anywhere else, but for its `<a>`: a reference still
//! shows the title of what it refers to, and one that leads nowhere is still
//! reported and drawn as broken.
//!
//! An `<a>` in raw HTML is the author's own and goes to the page as written,
//! like all raw HTML.
//!
//! [`RenderCtx::links`] says whether a link is open. Whatever renders inline
//! content writes its links through a [`LinkWriter`], [`render_link`] or
//! [`render_broken_link`], which ask it, and never an `<a>` itself; the tests at
//! the end of this module go over every kind of node, and over the sources.

use std::cell::Cell;
use std::fmt::{self, Write as _};
use std::ops::{Deref, DerefMut};

use rinx_ast::{AdvisoryTitle, LinkAddress, is_start_tag};

use crate::RenderCtx;

/// Whether what is being rendered stands inside a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinkState {
    /// No link is open, so one may be written.
    Outside,
    /// A link is open, and what it holds may have none of its own.
    Inside,
}

/// The links of the page being rendered: whether one is open, and whether one
/// has been written.
#[derive(Debug)]
pub(crate) struct Links {
    state: LinkState,
    /// Set by whoever writes an `<a>`; see [`draws_link`].
    drawn: Cell<bool>,
}

impl Default for Links {
    fn default() -> Self {
        Self {
            state: LinkState::Outside,
            drawn: Cell::new(false),
        }
    }
}

impl Links {
    /// A writer to `html` that knows whether a link is open, and tells when it
    /// writes one.
    pub(crate) const fn writer<'a>(&'a self, html: &'a mut String) -> LinkWriter<'a> {
        LinkWriter {
            html,
            state: self.state,
            drawn: Some(&self.drawn),
        }
    }

    /// Writes `tag`, one piece of raw HTML, unchanged, and notes the link it
    /// may open.
    pub(crate) fn write_raw_html(&self, html: &mut String, tag: &str) {
        if is_start_tag(tag, "a") {
            self.drawn.set(true);
        }
        html.push_str(tag);
    }
}

/// The HTML being written, together with whether a link may be written to it.
///
/// What a function that writes a link takes in place of the `String`, so that
/// it cannot be called without saying where the link would stand.
pub(crate) struct LinkWriter<'a> {
    html: &'a mut String,
    state: LinkState,
    /// [`Links::drawn`], for the page's own writer.
    drawn: Option<&'a Cell<bool>>,
}

#[cfg(test)]
impl<'a> LinkWriter<'a> {
    /// A writer without a page, whose links nobody asks for.
    pub(crate) const fn new(html: &'a mut String, state: LinkState) -> Self {
        Self {
            html,
            state,
            drawn: None,
        }
    }
}

impl LinkWriter<'_> {
    /// Notes that an `<a>` is written.
    fn note_link(&self) {
        if let Some(drawn) = self.drawn {
            drawn.set(true);
        }
    }

    /// Writes `content` as a link whose `<a>` has `attributes`, both already
    /// escaped — or `content` alone inside another link.
    pub(crate) fn write_link(
        &mut self,
        attributes: fmt::Arguments<'_>,
        content: impl fmt::Display,
    ) {
        let _ = match self.state {
            LinkState::Outside => {
                self.note_link();
                write!(self.html, "<a {attributes}>{content}</a>")
            }
            LinkState::Inside => write!(self.html, "{content}"),
        };
    }

    /// Writes `content`, already escaped, as a reference that leads nowhere: a
    /// link to `href`, escaped as well, or a `<span>` inside another link. Both
    /// have the class by which a reader sees that it is broken.
    pub(crate) fn write_broken_link(&mut self, href: &str, content: impl fmt::Display) {
        self.write_broken(format_args!("href=\"{href}\""), content);
    }

    /// [`Self::write_broken_link`], with all `attributes` of its `<a>` but the
    /// class.
    fn write_broken(&mut self, attributes: fmt::Arguments<'_>, content: impl fmt::Display) {
        let _ = match self.state {
            LinkState::Outside => {
                self.note_link();
                write!(
                    self.html,
                    "<a {attributes} class=\"broken-link\">{content}</a>"
                )
            }
            LinkState::Inside => write!(self.html, "<span class=\"broken-link\">{content}</span>"),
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
    if ctx.links.state == LinkState::Inside {
        content(html, ctx);
        return;
    }
    ctx.links.drawn.set(true);
    let _ = write!(html, "<a {attributes}>");
    render_inside_link(html, ctx, content);
    html.push_str("</a>");
}

/// Writes what `content` renders as a reference that leads nowhere, as
/// [`LinkWriter::write_broken_link`] does.
pub(crate) fn render_broken_link(
    html: &mut String,
    href: &str,
    ctx: &mut RenderCtx<'_>,
    content: impl FnOnce(&mut String, &mut RenderCtx<'_>),
) {
    let mut inner = String::new();
    render_inside_link(&mut inner, ctx, content);
    ctx.links.writer(html).write_broken_link(href, inner);
}

/// Writes what `content` renders as a link of Markdown that leads nowhere: to
/// the `address` the author wrote, with their `title`, or to none where no
/// browser can or may follow it.
///
/// The one way for a destination that Markdown could not resolve to reach a
/// page, which is why it takes no text for it.
pub(crate) fn render_broken_address(
    html: &mut String,
    address: Option<&LinkAddress>,
    title: Option<&AdvisoryTitle>,
    ctx: &mut RenderCtx<'_>,
    content: impl FnOnce(&mut String, &mut RenderCtx<'_>),
) {
    let Some(address) = address else {
        render_unlinked(html, ctx, content);
        return;
    };
    let address = ctx.page_address(address);
    let href = html_escape::encode_double_quoted_attribute(address.as_str());
    let title = title.map_or_else(String::new, |title| {
        let title = html_escape::encode_double_quoted_attribute(title.as_str());
        format!(" title=\"{title}\"")
    });
    let mut inner = String::new();
    render_inside_link(&mut inner, ctx, content);
    let mut writer = ctx.links.writer(html);
    writer.write_broken(format_args!("href=\"{href}\"{title}"), inner);
}

/// Writes what `content` renders as a reference that leads nowhere and has no
/// address either: marked as broken, but no link.
fn render_unlinked(
    html: &mut String,
    ctx: &mut RenderCtx<'_>,
    content: impl FnOnce(&mut String, &mut RenderCtx<'_>),
) {
    html.push_str("<span class=\"broken-link\">");
    content(html, ctx);
    html.push_str("</span>");
}

/// Renders `content` as what stands in a link the caller writes the `<a>` of.
pub(crate) fn render_inside_link(
    html: &mut String,
    ctx: &mut RenderCtx<'_>,
    content: impl FnOnce(&mut String, &mut RenderCtx<'_>),
) {
    let around = std::mem::replace(&mut ctx.links.state, LinkState::Inside);
    content(html, ctx);
    ctx.links.state = around;
}

/// Whether what `content` renders is drawn with a link, resolved or broken.
///
/// For a link that is not the author's own, as a heading's back to the
/// `.. contents::` listing it: it gives way to one that is. Asked of the
/// writing rather than of the nodes, since a `:numref:` may show its text
/// alone, by what the index knows of its target.
pub(crate) fn draws_link(
    ctx: &mut RenderCtx<'_>,
    content: impl FnOnce(&mut RenderCtx<'_>),
) -> bool {
    let before = ctx.links.drawn.replace(false);
    content(ctx);
    let drawn = ctx.links.drawn.get();
    ctx.links.drawn.set(before || drawn);
    drawn
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::blocks::render_test_support::with_ctx;

    #[test]
    fn test_render_broken_address_links_only_what_has_one() {
        // Given
        let address = LinkAddress::new("a b").expect("an address");
        let title = AdvisoryTitle::new("t\"");
        let drawn = |address: Option<&LinkAddress>, title: Option<&AdvisoryTitle>| {
            let mut html = String::new();
            with_ctx(|ctx| {
                render_broken_address(&mut html, address, title, ctx, |html, _| html.push('x'));
            });
            html
        };

        // When / Then
        assert_eq!(
            drawn(Some(&address), title.as_ref()),
            "<a href=\"a%20b\" title=\"t&quot;\" class=\"broken-link\">x</a>"
        );
        assert_eq!(
            drawn(Some(&address), None),
            "<a href=\"a%20b\" class=\"broken-link\">x</a>"
        );
        assert_eq!(
            drawn(None, title.as_ref()),
            "<span class=\"broken-link\">x</span>"
        );
    }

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
    fn test_write_broken_link_keeps_its_class_inside_a_link() {
        for (state, expected) in [
            (
                LinkState::Outside,
                "<a href=\"#x\" class=\"broken-link\"><b>x</b></a>",
            ),
            (
                LinkState::Inside,
                "<span class=\"broken-link\"><b>x</b></span>",
            ),
        ] {
            // Given
            let mut html = String::new();

            // When
            LinkWriter::new(&mut html, state).write_broken_link("#x", "<b>x</b>");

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
                assert_eq!(ctx.links.state, LinkState::Inside);
            });
            render_link(&mut html, "href=\"#c\"", ctx, |html, _| html.push('c'));
        });

        // Then
        assert_eq!(html, "<a href=\"#a\">b</a><a href=\"#c\">c</a>");
    }

    #[test]
    fn test_render_broken_link_holds_no_link_and_is_none_inside_one() {
        // Given
        let mut html = String::new();
        let broken = |html: &mut String, ctx: &mut RenderCtx<'_>| {
            render_broken_link(html, "#", ctx, |html, ctx| {
                render_link(html, "href=\"#b\"", ctx, |html, _| html.push('b'));
            });
        };

        // When
        with_ctx(|ctx| {
            broken(&mut html, ctx);
            render_link(&mut html, "href=\"#c\"", ctx, broken);
        });

        // Then
        assert_eq!(
            html,
            "<a href=\"#\" class=\"broken-link\">b</a>\
             <a href=\"#c\"><span class=\"broken-link\">b</span></a>"
        );
    }

    #[test]
    fn test_render_unlinked_marks_the_content_and_lets_it_hold_links() {
        // Given
        let mut html = String::new();

        // When
        with_ctx(|ctx| {
            render_unlinked(&mut html, ctx, |html, ctx| {
                render_link(html, "href=\"#b\"", ctx, |html, _| html.push('b'));
            });
        });

        // Then
        assert_eq!(
            html,
            "<span class=\"broken-link\"><a href=\"#b\">b</a></span>"
        );
    }

    #[test]
    fn test_render_inside_link_restores_the_state_around_it() {
        // Given
        let mut html = String::new();

        // When / Then
        with_ctx(|ctx| {
            render_inside_link(&mut html, ctx, |_, ctx| {
                render_inside_link(&mut String::new(), ctx, |_, _| {});
                assert_eq!(ctx.links.state, LinkState::Inside);
            });
            assert_eq!(ctx.links.state, LinkState::Outside);
        });
    }

    #[test]
    fn test_links_writer_knows_the_state_and_notes_the_links_it_writes() {
        for (state, expected) in [
            (LinkState::Outside, "<a href=\"#x\">x</a>"),
            (LinkState::Inside, "x"),
        ] {
            // Given
            let links = Links {
                state,
                ..Links::default()
            };
            let mut html = String::new();

            // When
            links
                .writer(&mut html)
                .write_link(format_args!("href=\"#x\""), "x");

            // Then
            assert_eq!(html, expected);
            assert_eq!(links.drawn.get(), state == LinkState::Outside);
        }
    }

    #[test]
    fn test_links_writer_notes_a_broken_link_too() {
        for (state, is_link) in [(LinkState::Outside, true), (LinkState::Inside, false)] {
            // Given
            let links = Links {
                state,
                ..Links::default()
            };

            // When
            links.writer(&mut String::new()).write_broken_link("#", "x");

            // Then
            assert_eq!(links.drawn.get(), is_link);
        }
    }

    #[test]
    fn test_write_raw_html_changes_nothing_and_notes_the_link_it_opens() {
        for (tag, is_link) in [("<A HREF=x>", true), ("</a>", false), ("<abbr>", false)] {
            // Given
            let links = Links::default();
            let mut html = String::new();

            // When
            links.write_raw_html(&mut html, tag);

            // Then
            assert_eq!(html, tag);
            assert_eq!(links.drawn.get(), is_link, "{tag}");
        }
    }

    #[test]
    fn test_note_link_needs_no_page() {
        // Given
        let mut html = String::new();
        let drawn = Cell::new(false);
        let mut writer = LinkWriter::new(&mut html, LinkState::Outside);

        // When / Then
        writer.note_link();
        writer.drawn = Some(&drawn);
        writer.note_link();
        assert!(drawn.get());
    }

    #[test]
    fn test_draws_link_answers_for_its_own_content_and_forgets_no_link_before() {
        // Given
        let link = |ctx: &mut RenderCtx<'_>| {
            render_link(&mut String::new(), "href=\"#a\"", ctx, |_, _| {});
        };

        with_ctx(|ctx| {
            // When / Then
            assert!(!draws_link(ctx, |_| {}));
            let around = draws_link(ctx, |ctx| {
                assert!(draws_link(ctx, link));
                assert!(!draws_link(ctx, |_| {}));
            });
            assert!(around);
            assert!(!draws_link(ctx, |ctx| {
                render_inside_link(&mut String::new(), ctx, |_, ctx| link(ctx));
            }));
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
                .find(|line| {
                    ["<a ", "</a>", "class=\\\"broken-link"]
                        .iter()
                        .any(|written| line.contains(written))
                });

            // Then
            assert_eq!(written, None, "{}", file.display());
        }
    }
}
