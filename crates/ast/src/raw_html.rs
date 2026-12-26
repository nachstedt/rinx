//! What rinx reads out of raw HTML, which it otherwise passes on unchanged.

/// Whether `html`, one tag or comment as written, is a start tag of the
/// element `name`, given in lower case.
///
/// HTML ignores the case of a name, and ends it at a blank, a `/` or the `>`.
#[must_use]
pub fn is_start_tag(html: &str, name: &str) -> bool {
    html.strip_prefix('<')
        .and_then(|tag| tag.split_at_checked(name.len()))
        .is_some_and(|(written, rest)| {
            written.eq_ignore_ascii_case(name)
                && rest.starts_with(|next: char| {
                    next.is_ascii_whitespace() || matches!(next, '>' | '/')
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_start_tag_reads_the_whole_name_in_any_case() {
        // Given
        for (html, name, expected) in [
            ("<a>", "a", true),
            ("<A HREF=x>", "a", true),
            ("<a\nhref=\"x\">", "a", true),
            ("<br/>", "br", true),
            ("<Br />", "br", true),
            ("<br class=\"x\">", "br", true),
            ("</a>", "a", false),
            ("<abbr>", "a", false),
            ("<b>", "br", false),
            ("<!-- <a> -->", "a", false),
            ("<a", "a", false),
            ("<ä>", "a", false),
            ("", "a", false),
        ] {
            // When / Then
            assert_eq!(is_start_tag(html, name), expected, "{html} {name}");
        }
    }
}
