//! What the full-text search reads of a document
//! (`docs/decisions/053-search.md` §5).
//!
//! This is the cache firewall in front of Pagefind, which reads every document
//! of the site in one action. Whatever is in this file and is no text of the
//! document runs it again for nothing, so it holds neither the template nor
//! what the navigation decides: the list of a `.. toctree::` and the numbers
//! `:numbered:` gives to headings.

use std::cmp::Reverse;

use rinx_ast::Document;

use super::page_title;
use crate::RenderOutput;

/// The body `output` of `document` as a page for Pagefind, without what a
/// search is not to find. Pagefind skips a file with no outer `<html>`.
///
/// The title is given apart from the body, or a heading's equation or role
/// would be read as part of it. A document with none gets none, and the
/// script shows its path. The language is the one every page is in.
#[must_use]
pub fn render_search_document(output: &RenderOutput, document: &Document) -> String {
    let title = page_title(document);
    let head = if title.is_empty() {
        String::new()
    } else {
        format!(
            "<head><title data-pagefind-meta=\"title\">{}</title></head>",
            html_escape::encode_text(&title)
        )
    };
    let body = searched_html(output);
    format!("<!DOCTYPE html>\n<html lang=\"en\">{head}<body>\n{body}</body></html>\n")
}

/// The body of `output` without the parts left unsearched.
fn searched_html(output: &RenderOutput) -> String {
    let mut parts: Vec<&str> = output.unsearched.iter().map(String::as_str).collect();
    // A list of links holds numbers that are parts themselves.
    parts.sort_by_key(|part| Reverse(part.len()));
    parts
        .into_iter()
        .fold(output.html.clone(), |html, part| html.replace(part, ""))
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
        render_search_document(&output, &document)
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
}
