//! What the full-text search reads of a document
//! (`docs/decisions/053-search.md` §5).
//!
//! This is the cache firewall in front of Pagefind, which reads every document
//! of the site in one action. Whatever is in this file and is no text of the
//! document runs it again for nothing, so it holds neither the template nor
//! what the navigation decides: the list of a `.. toctree::` and the numbers
//! `:numbered:` gives to headings.
//!
//! Pagefind joins the text of neighbouring inline elements, so what only the
//! stylesheet sets apart is set apart here by a space.

use std::cmp::Reverse;

use rinx_ast::Document;

use super::page_title;
use crate::RenderOutput;
use crate::config::SiteLanguage;
use crate::raw_markup::with_marked_quieted;

/// The body `output` of `document` as a page for Pagefind, without what a
/// search is not to find. Pagefind skips a file with no outer `<html>`.
///
/// The title is given apart from the body, or a heading's equation or role
/// would be read as part of it. A document with none gets none, and the
/// script shows its path. The `language` is the one every page is in, by which
/// Pagefind chooses how to reduce words to their stems.
///
/// A document that opens with `:no-search:` has an empty page: Pagefind finds
/// nothing in it, and the build still gets the file it declared.
#[must_use]
pub fn render_search_document(
    output: &RenderOutput,
    document: &Document,
    language: &SiteLanguage,
) -> String {
    if document.is_left_out_of_search() {
        return search_page("", "", language);
    }
    let title = page_title(document);
    let head = if title.is_empty() {
        String::new()
    } else {
        format!(
            "<head><title data-pagefind-meta=\"title\">{}</title></head>",
            html_escape::encode_text(&title)
        )
    };
    search_page(&head, &searched_html(output), language)
}

/// `head`, a `<head>` element or nothing, and `body` as an HTML page.
fn search_page(head: &str, body: &str, language: &SiteLanguage) -> String {
    let language = language.as_str();
    format!("<!DOCTYPE html>\n<html lang=\"{language}\">{head}<body>\n{body}</body></html>\n")
}

/// The body of `output` without the parts left unsearched, and without what an
/// author's raw HTML would say to the search.
fn searched_html(output: &RenderOutput) -> String {
    let mut parts: Vec<&str> = output.unsearched.iter().map(String::as_str).collect();
    // A list of links holds numbers that are parts themselves.
    parts.sort_by_key(|part| Reverse(part.len()));
    let without_parts = |html: &str| {
        parts
            .iter()
            .fold(html.to_string(), |html, part| html.replace(part, ""))
    };
    let html = match &output.marked_html {
        // The parts have their marks as well.
        Some(marked) => with_marked_quieted(&without_parts(marked)),
        None => without_parts(&output.html),
    };
    searched_markup(html)
}

/// `html` without what only its look or a copy of the page needs.
pub(crate) fn searched_markup(html: String) -> String {
    REWRITTEN.iter().fold(html, |html, markup| {
        rewrite_markup(&html, markup.start, markup.end, markup.by)
    })
}

/// Markup the renderer writes the same way wherever it occurs, and what the
/// search reads in its place.
struct RewrittenMarkup {
    start: &'static str,
    /// Where it ends: the first of these after `start`, or `start` itself if
    /// empty.
    end: &'static str,
    by: &'static str,
}

/// All of it starts with a tag, which text cannot be mistaken for: its `<` is
/// escaped.
const REWRITTEN: [RewrittenMarkup; 5] = [
    // The number of a line of code, which is no word of that line but would be
    // read as the start of its first.
    RewrittenMarkup {
        start: "<span class=\"linenos\">",
        end: "</span>",
        by: "",
    },
    // The source of an equation, which repeats it.
    RewrittenMarkup {
        start: "<annotation encoding=\"application/x-tex\">",
        end: "</annotation>",
        by: "",
    },
    // An embedded image: megabytes of no text, changing with every pixel.
    RewrittenMarkup {
        start: "<img src=\"data:",
        end: "\"",
        by: "<img",
    },
    // The parts of an entity's header, set apart by the stylesheet alone.
    RewrittenMarkup {
        start: "</span><span class=\"entity-title\">",
        end: "",
        by: "</span> <span class=\"entity-title\">",
    },
    RewrittenMarkup {
        start: "</span><span class=\"entity-id\">",
        end: "",
        by: "</span> <span class=\"entity-id\">",
    },
];

/// `html` with `by` for everything from a `start` to the next `end`. A `start`
/// with no `end` after it stays.
fn rewrite_markup(html: &str, start: &str, end: &str, by: &str) -> String {
    let mut rewritten = String::with_capacity(html.len());
    let mut rest = html;
    while let Some((before, after)) = rest.split_once(start) {
        let Some((_, following)) = after.split_once(end) else {
            break;
        };
        rewritten.push_str(before);
        rewritten.push_str(by);
        rest = following;
    }
    rewritten.push_str(rest);
    rewritten
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_index::ProjectIndex;

    fn searched_index() -> ProjectIndex {
        ProjectIndex {
            search: true,
            ..ProjectIndex::default()
        }
    }

    fn document(json: &str) -> Document {
        serde_json::from_str(json).expect("a document")
    }

    fn search_document(json: &str, index: &ProjectIndex) -> String {
        let document = document(json);
        let output = crate::render(&document, index, &document.path);
        render_search_document(&output, &document, &SiteLanguage::default())
    }

    const GUIDE: &str = r#"{"path":"guide.rst","nodes":[
        {"Heading":{"level":1,"text":[{"Text":"A < B"}]}},
        {"Heading":{"level":2,"text":[{"Text":"Install"}]}},
        {"Paragraph":{"content":[{"Text":"Run it."}]}}]}"#;

    #[test]
    fn test_a_search_document_is_a_page_of_its_title_and_body() {
        // Given / When
        let html = search_document(GUIDE, &searched_index());

        // Then
        assert_eq!(
            html,
            "<!DOCTYPE html>\n<html lang=\"en\"><head><title data-pagefind-meta=\"title\">\
             A &lt; B</title></head><body>\n\
             <h1 id=\"a-b\">A &lt; B</h1>\n<h2 id=\"install\">Install</h2>\n<p>Run it.</p>\n\
             </body></html>\n"
        );
    }

    #[test]
    fn test_a_document_without_text_still_has_an_html_element() {
        // Given / When
        let html = search_document(r#"{"path":"a.rst","nodes":[]}"#, &searched_index());

        // Then
        assert_eq!(
            html,
            "<!DOCTYPE html>\n<html lang=\"en\"><body>\n</body></html>\n"
        );
    }

    #[test]
    fn test_raw_html_does_not_speak_to_the_search() {
        // Given
        let json = r#"{"path":"a.md","nodes":[
            {"RawHtml":{"html":"<div data-pagefind-body></body>"}},
            {"Paragraph":{"content":[{"RawHtml":"</html>"},
                {"Literal":"</body> data-pagefind-body"}]}}]}"#;

        // When
        let html = search_document(json, &searched_index());

        // Then
        let body = "<div data-pagefind&#45;body></x-body>\n\
                    <p></x-html><code>&lt;/body&gt; data-pagefind-body</code></p>\n</body></html>\n";
        assert!(html.ends_with(body), "{html}");
    }

    #[test]
    fn test_a_document_with_a_no_search_field_is_an_empty_page() {
        // Given
        let index = searched_index();
        let empty = search_document(r#"{"path":"a.rst","nodes":[]}"#, &index);
        let guide = |field: &str| {
            let mut document = document(GUIDE);
            document
                .metadata
                .insert(field.to_string(), "false".to_string());
            let output = crate::render(&document, &index, &document.path);
            render_search_document(&output, &document, &SiteLanguage::default())
        };

        // When / Then
        assert_eq!(guide("no-search"), empty);
        assert_eq!(guide("orphan"), search_document(GUIDE, &index));
    }

    #[test]
    fn test_a_search_document_names_the_sites_language() {
        // Given
        let document = document(GUIDE);
        let output = crate::render(&document, &searched_index(), &document.path);
        let language = SiteLanguage::parse("zh_CN").unwrap();

        // When
        let html = render_search_document(&output, &document, &language);

        // Then
        assert!(
            html.starts_with("<!DOCTYPE html>\n<html lang=\"zh-CN\"><head>"),
            "{html}"
        );
    }

    #[test]
    fn test_the_text_behind_an_embedded_one_is_found_in_the_section_around_it() {
        // Given a page with raw HTML too, and one with no section around
        let page = r#"{"path":"a.md","nodes":[
            {"Heading":{"level":1,"text":[{"Text":"A \"b\""}]}},
            {"RawHtml":{"html":"<i data-pagefind-ignore>"}},
            {"Heading":{"level":2,"text":[{"Text":"Embedded"}]}},
            {"SectionEnd":{"level":1}},
            {"Paragraph":{"content":[{"Text":"After."}]}}]}"#;
        let without = r#"{"path":"a.md","nodes":[
            {"Heading":{"level":1,"text":[{"Text":"Embedded"}]}},
            {"SectionEnd":{"level":0}},
            {"Paragraph":{"content":[{"Text":"After."}]}}]}"#;

        // When / Then
        for (json, expected) in [
            (
                page,
                "<h1 id=\"a-b\" data-pagefind-title=\"A &quot;b&quot;\"></h1>",
            ),
            (
                without,
                "<h1 id=\"\" data-pagefind-title=\"Embedded\"></h1>",
            ),
        ] {
            let html = search_document(json, &searched_index());
            let shown = format!("Embedded</h2>\n{expected}\n<p>After.</p>");
            assert!(
                html.replace("</h1>\n<h1", "</h2>\n<h1").contains(&shown),
                "{html}"
            );
            let page = crate::render(&document(json), &searched_index(), "a.md").html;
            assert!(!page.contains("data-pagefind-title"), "{page}");
        }
    }

    #[test]
    fn test_section_numbers_change_nothing() {
        // Given
        let mut numbers = rinx_index::DocumentNumbers::default();
        numbers.set_document(vec![2]);
        numbers.set_section(&rinx_ast::SectionId::from_title("Install"), vec![2, 1]);
        let mut numbered = searched_index();
        numbered
            .section_numbers
            .insert("guide.rst".to_string(), numbers);

        // When
        let page = crate::render(&document(GUIDE), &numbered, "guide.rst").html;
        let html = search_document(GUIDE, &numbered);

        // Then
        assert!(page.contains("2.1. "), "{page}");
        assert_eq!(html, search_document(GUIDE, &searched_index()));
    }

    #[test]
    fn test_searched_html_drops_a_part_holding_another() {
        // Given
        let mut output = crate::render(&document(GUIDE), &searched_index(), "guide.rst");
        output.html = "<ul>1. A</ul><h2>1. B</h2>".to_string();
        output.unsearched = ["1. ", "<ul>1. A</ul>"].map(String::from).into();

        // When / Then
        assert_eq!(searched_html(&output), "<h2>B</h2>");
    }

    #[test]
    fn test_rewrite_markup_replaces_every_place_and_nothing_else() {
        // Given
        let html = "a<b>1</b>c<b>2</b><i>3</i><b>4";

        // When / Then
        assert_eq!(rewrite_markup(html, "<b>", "</b>", "-"), "a-c-<i>3</i><b>4");
        assert_eq!(
            rewrite_markup(html, "</b><i>", "", "</b> <i>"),
            "a<b>1</b>c<b>2</b> <i>3</i><b>4"
        );
        assert_eq!(rewrite_markup(html, "<u>", "</u>", "-"), html);
    }
}
