//! Turning a document path into the href a page links it by.
//!
//! Every internal cross-reference needs this and they must all agree, since a
//! page's links are resolved against its own location — so `:ref:`, `:eq:`, an
//! image's `:target:` and a diagram's generated node links share one
//! implementation rather than each computing the same `pathdiff` from their own
//! copy of it.
//!
//! In this crate rather than in the renderer, where it began, because the
//! renderer is no longer the only phase that builds a link: a templated
//! diagram's `flow()` and `ref()` emit `PlantUML` node links into text compiled
//! by a build action, and a link that disagreed with the page's own would send
//! a reader somewhere else. Both callers already depend on this crate, and
//! [`ProjectIndex`](crate::ProjectIndex) is what either one resolves against.

use rinx_ast::SourceFormat;

/// The page the document at `doc_path` is written to, from the site's root:
/// `guide/math.html` for `guide/math.rst`, and for `guide/math.md`.
#[must_use]
pub fn page_path(doc_path: &str) -> String {
    format!("{}.html", SourceFormat::docname(doc_path))
}

/// The relative href from `doc_path`'s directory to `target_doc`'s rendered
/// HTML page.
///
/// Both paths are *source* paths (`guide/math.rst`); the extension swap to
/// `.html` happens here, because the caller is always linking to a rendered
/// page rather than to the source.
///
/// Falls back to the target's own path when no relative route exists, which
/// keeps the link pointing somewhere plausible rather than dropping it.
#[must_use]
pub fn relative_doc_href(target_doc: &str, doc_path: &str) -> String {
    let current_dir = std::path::Path::new(doc_path)
        .parent()
        .unwrap_or_else(|| std::path::Path::new(""));
    let target_html_path = std::path::PathBuf::from(page_path(target_doc));
    let relative_path =
        pathdiff::diff_paths(&target_html_path, current_dir).unwrap_or(target_html_path);
    relative_path.display().to_string()
}

/// `uri`, as written in the document `written_in`, for content of it shown on
/// the page of `doc_path`: a relative one is led back to where it was
/// written, a `#fragment` to the page it is written on, and one that is not
/// relative stays as it is.
#[must_use]
pub fn relocated_uri(uri: &str, written_in: &str, doc_path: &str) -> String {
    if uri.starts_with('#') {
        return format!("{}{uri}", relative_doc_href(written_in, doc_path));
    }
    let first_segment = uri.split(['/', '?', '#']).next().unwrap_or_default();
    if uri.is_empty() || uri.starts_with('/') || first_segment.contains(':') {
        return uri.to_string();
    }
    let directory = |path: &str| {
        std::path::Path::new(path)
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default()
    };
    match pathdiff::diff_paths(directory(written_in), directory(doc_path)) {
        Some(route) if !route.as_os_str().is_empty() => format!("{}/{uri}", route.display()),
        _ => uri.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_page_path_gives_every_format_its_page() {
        // When / Then
        assert_eq!(page_path("guide/math.rst"), "guide/math.html");
        assert_eq!(page_path("guide/math.md"), "guide/math.html");
        assert_eq!(page_path("whatsnew/3.12.rst"), "whatsnew/3.12.html");
    }

    #[test]
    fn test_relocated_uri_leads_back_to_where_it_was_written() {
        for (uri, written_in, doc_path, expected) in [
            ("#sec", "specs/a.rst", "reqs.rst", "specs/a.html#sec"),
            ("#sec", "a.rst", "specs/reqs.rst", "../a.html#sec"),
            ("b.html", "specs/a.rst", "reqs.rst", "specs/b.html"),
            ("../b.html?q#f", "x/a.rst", "y/r.rst", "../x/../b.html?q#f"),
            ("b.html", "a.rst", "reqs.rst", "b.html"),
            ("/b.html", "specs/a.rst", "reqs.rst", "/b.html"),
            (
                "https://e.org/x",
                "specs/a.rst",
                "reqs.rst",
                "https://e.org/x",
            ),
            ("mailto:a@b.c", "specs/a.rst", "reqs.rst", "mailto:a@b.c"),
        ] {
            // Given / When
            let relocated = relocated_uri(uri, written_in, doc_path);

            // Then
            assert_eq!(relocated, expected, "{uri} from {written_in}");
        }
    }

    #[test]
    fn test_relative_doc_href_within_the_same_directory() {
        // Given two documents side by side
        // When
        let href = relative_doc_href("other.rst", "index.rst");

        // Then
        assert_eq!(href, "other.html");
    }

    #[test]
    fn test_relative_doc_href_from_a_subdirectory_upwards() {
        // Given a page nested one level below its target
        // When
        let href = relative_doc_href("index.rst", "team_a/index.rst");

        // Then
        assert_eq!(href, "../index.html");
    }

    #[test]
    fn test_relative_doc_href_across_sibling_directories() {
        // Given two pages in different subdirectories
        // When
        let href = relative_doc_href("team_b/index.rst", "team_a/index.rst");

        // Then
        assert_eq!(href, "../team_b/index.html");
    }

    #[test]
    fn test_relative_doc_href_downwards_into_a_subdirectory() {
        // Given a root page linking into a subdirectory
        // When
        let href = relative_doc_href("team_a/index.rst", "index.rst");

        // Then
        assert_eq!(href, "team_a/index.html");
    }
}
