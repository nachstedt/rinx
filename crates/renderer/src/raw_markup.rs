//! What an author's raw HTML would say to the full-text search, and how the file
//! the search reads keeps it from doing so (`docs/decisions/053-search.md` §5).
//!
//! One `data-pagefind-body` leaves every page without one out of the index of
//! the whole site, and other attributes of Pagefind rename a page or hide it.
//! A stray tag of the page's `<html>`, `<head>` or `<body>` ends what Pagefind
//! reads, while a browser ignores it. The rest of raw HTML needs nothing:
//! Pagefind passes over scripts, styles and comments, and what an unclosed one
//! swallows is missing on the page as well.
//!
//! Where a tag, a comment or a quoted value ends is not asked here, since it can
//! begin in one piece of raw HTML and end in another, or in the text between.
//! Every place that could be a tag or an attribute is changed instead, in a way
//! that shows nowhere else: a browser never shows a tag or a comment, and reads
//! `&#45;` as the `-` it stands for, but not in the name of an attribute.

use std::borrow::Cow;

use crate::RenderCtx;

/// Stands before and after a piece of raw HTML that [`quieted`] changes, while
/// the page is rendered. No Markdown document has the character.
const MARK: char = '\0';

/// What every attribute Pagefind reads starts with.
const ATTRIBUTE: &str = "data-pagefind-";

/// The elements a page has once, which are written around its body.
const PAGE_ELEMENTS: [&str; 3] = ["html", "head", "body"];

/// Writes `raw`, a block of raw HTML or a tag in a text, unchanged. In a page
/// that is searched, it is marked if the search must not read it like this.
pub(crate) fn write_raw_html(html: &mut String, raw: &str, ctx: &mut RenderCtx<'_>) {
    let marked = ctx.index.search && matches!(quieted(raw), Cow::Owned(_));
    if marked {
        ctx.marked_pieces += 1;
        html.push(MARK);
    }
    ctx.links.write_raw_html(html, raw);
    if marked {
        html.push(MARK);
    }
}

/// `html` as it was written, without the marks.
pub(crate) fn unmarked(html: &str) -> String {
    html.replace(MARK, "")
}

/// `html`, with what stands between two marks as the search may read it.
pub(crate) fn with_marked_quieted(html: &str) -> String {
    let pieces = html.split(MARK).enumerate();
    pieces
        .map(|(index, piece)| match index % 2 {
            0 => Cow::Borrowed(piece),
            _ => quieted(piece),
        })
        .collect()
}

/// `raw` without attributes for Pagefind and tags of the page's own elements.
fn quieted(raw: &str) -> Cow<'_, str> {
    // The same length, so a place found in one is one of the other.
    let lowercase = raw.to_ascii_lowercase();
    let attributes = lowercase
        .match_indices(ATTRIBUTE)
        .map(|(at, _)| (at + ATTRIBUTE.len() - 1, 1, "&#45;"));
    let tags = lowercase
        .match_indices('<')
        .filter_map(|(at, _)| page_tag_name(&lowercase, at))
        .map(|name| (name, 0, "x-"));
    let mut changes: Vec<_> = attributes.chain(tags).collect();
    if changes.is_empty() {
        return Cow::Borrowed(raw);
    }
    changes.sort_unstable();
    let mut quiet = String::with_capacity(raw.len() + changes.len() * 5);
    let mut from = 0;
    for (at, replaced, by) in changes {
        quiet.push_str(&raw[from..at]);
        quiet.push_str(by);
        from = at + replaced;
    }
    quiet.push_str(&raw[from..]);
    Cow::Owned(quiet)
}

/// Where the name of a tag starts whose `<` is at `at` in `lowercase`, if it is
/// one of [`PAGE_ELEMENTS`]. A name ends as in the HTML standard, so
/// `<body-part>` is another element.
fn page_tag_name(lowercase: &str, at: usize) -> Option<usize> {
    let rest = &lowercase[at + 1..];
    let name = rest.strip_prefix('/').unwrap_or(rest);
    let ends = |after: &str| {
        after
            .chars()
            .next()
            .is_none_or(|next| next.is_ascii_whitespace() || matches!(next, '/' | '>'))
    };
    PAGE_ELEMENTS
        .iter()
        .any(|element| name.strip_prefix(element).is_some_and(ends))
        .then(|| lowercase.len() - name.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EmbeddedAssets;
    use crate::blocks::render_test_support::with_ctx_for;
    use rinx_ast::ResolvedLanguage;

    #[test]
    fn test_attributes_for_pagefind_name_nothing() {
        // Given / When / Then
        let cases = [
            (
                "<div data-pagefind-body>a</div>",
                "<div data-pagefind&#45;body>a</div>",
            ),
            (
                "<p\nclass=\"b>c\" DATA-Pagefind-Meta='title:x' data-pagefind-ignore/>é",
                "<p\nclass=\"b>c\" DATA-Pagefind&#45;Meta='title:x' data-pagefind&#45;ignore/>é",
            ),
            (
                "<p data-pagefind-title=\"a\" data-pagefind-index-attrs=\"data-pagefind-title\">",
                "<p data-pagefind&#45;title=\"a\" \
                 data-pagefind&#45;index-attrs=\"data-pagefind&#45;title\">",
            ),
        ];
        for (raw, expected) in cases {
            assert_eq!(quieted(raw), expected);
        }
    }

    #[test]
    fn test_tags_of_the_page_itself_are_renamed_wherever_they_stand() {
        // Given / When / Then
        let cases = [
            ("a</body></HTML ><head>", "a</x-body></x-HTML ><x-head>"),
            ("<html lang=\"de\"", "<x-html lang=\"de\""),
            // Behind a quote that a tokenizer would, or would not, take for open.
            (
                "<!-- <a href=\"x.html> old -->\n</body>",
                "<!-- <a href=\"x.html> old -->\n</x-body>",
            ),
            ("<div =\"></body></html>", "<div =\"></x-body></x-html>"),
            ("<div a=b=\"></body>", "<div a=b=\"></x-body>"),
        ];
        for (raw, expected) in cases {
            assert_eq!(quieted(raw), expected);
        }
    }

    #[test]
    fn test_other_html_is_borrowed() {
        // Given / When / Then
        for raw in [
            "<bodyguard><header><body-part>< body>",
            "<p data-pagefind>html</p>",
            "<",
        ] {
            assert!(matches!(quieted(raw), Cow::Borrowed(_)), "{raw}");
        }
    }

    #[test]
    fn test_page_tag_name_says_where_the_name_starts() {
        // Given / When / Then
        assert_eq!(page_tag_name("a<body>", 1), Some(2));
        assert_eq!(page_tag_name("</head", 0), Some(2));
        assert_eq!(page_tag_name("<//body>", 0), None);
        assert_eq!(page_tag_name("<heading>", 0), None);
    }

    #[test]
    fn test_only_marked_html_is_quieted() {
        // Given
        let html =
            "<code>&lt;body> data-pagefind-body</code>\0</body>\0<dt data-pagefind-title=\"a\">";

        // When / Then
        assert_eq!(
            with_marked_quieted(html),
            "<code>&lt;body> data-pagefind-body</code></x-body><dt data-pagefind-title=\"a\">"
        );
        assert_eq!(unmarked(html), html.replace('\0', ""));
    }

    #[test]
    fn test_write_raw_html_marks_nothing_in_a_site_without_search() {
        // Given
        let write = |search: bool, raw: &str| {
            let index = rinx_index::ProjectIndex {
                search,
                ..rinx_index::ProjectIndex::default()
            };
            let mut html = String::new();
            with_ctx_for(
                &index,
                "a.md",
                ResolvedLanguage::default(),
                &EmbeddedAssets::default(),
                |ctx| write_raw_html(&mut html, raw, ctx),
            );
            html
        };

        // When / Then
        assert_eq!(write(false, "</body>"), "</body>");
        assert_eq!(write(true, "</body>"), "\0</body>\0");
        assert_eq!(write(true, "<b>"), "<b>");
    }
}
