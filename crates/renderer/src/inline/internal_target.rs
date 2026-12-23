//! An inline internal target, `` _`text` ``.

use std::fmt::Write as _;

/// Renders the `text` of an inline target as docutils' HTML writers do: a
/// `<span class="target">` carrying `id` — `None` in a copy of the content,
/// and for a name the page anchors already.
pub(super) fn render_internal_target(html: &mut String, text: &str, id: Option<&str>) {
    let text = html_escape::encode_text(text);
    let _ = match id {
        Some(id) => write!(
            html,
            "<span class=\"target\" id=\"{}\">{text}</span>",
            html_escape::encode_double_quoted_attribute(id),
        ),
        None => write!(html, "<span class=\"target\">{text}</span>"),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_internal_target_anchors_the_text() {
        // Given
        let mut html = String::new();

        // When
        render_internal_target(&mut html, "a < b", Some("a-b"));

        // Then
        assert_eq!(html, "<span class=\"target\" id=\"a-b\">a &lt; b</span>");
    }

    #[test]
    fn test_render_internal_target_writes_no_id_without_one() {
        // Given
        let mut html = String::new();

        // When
        render_internal_target(&mut html, "spot", None);

        // Then
        assert_eq!(html, "<span class=\"target\">spot</span>");
    }
}
