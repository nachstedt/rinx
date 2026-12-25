//! What blocks of HTML and HTML within a line have in common.

use regex::Regex;

/// An opening or closing tag (markdown-it's `html_re.py`).
pub(crate) const TAG: &str = r#"<[A-Za-z][A-Za-z0-9-]*(?:[ \t\n\r]+[a-zA-Z_:][a-zA-Z0-9:._-]*(?:[ \t\n\r]*=[ \t\n\r]*(?:[^"'=<>`\x00-\x20]+|'[^']*'|"[^"]*"))?)*[ \t\n\r]*/?>|</[A-Za-z][A-Za-z0-9-]*[ \t\n\r]*>"#;

/// The regular expression `pattern`, a constant.
pub(crate) fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a constant pattern is valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tag_matches_opening_and_closing_tags() {
        // Given
        let tag = compile(&format!("^(?:{TAG})$"));
        let tags = ["<a>", "<a-1 b c=d e='\n>' f = \">\"/>", "</a\n>"];
        let other = [
            "<1>",
            "<a b='c'd>",
            "</a b>",
            "<a b=>",
            "< a>",
            "<a\u{a0}b>",
        ];

        // When / Then
        assert!(tags.iter().all(|text| tag.is_match(text)));
        assert!(!other.iter().any(|text| tag.is_match(text)));
    }
}
