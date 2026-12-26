//! What blocks of HTML and HTML within a line have in common.

use regex::Regex;

use crate::characters::is_stripped_by_python;

/// An opening or closing tag (markdown-it's `html_re.py`).
pub(crate) const TAG: &str = r#"<[A-Za-z][A-Za-z0-9-]*(?:[ \t\n\r]+[a-zA-Z_:][a-zA-Z0-9:._-]*(?:[ \t\n\r]*=[ \t\n\r]*(?:[^"'=<>`\x00-\x20]+|'[^']*'|"[^"]*"))?)*[ \t\n\r]*/?>|</[A-Za-z][A-Za-z0-9-]*[ \t\n\r]*>"#;

/// The regular expression `pattern`, a constant.
pub(crate) fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a constant pattern is valid")
}

/// Whether `tag` opens a link (`isLinkOpen`).
pub(crate) fn opens_anchor(tag: &str) -> bool {
    let name = tag
        .get(..2)
        .is_some_and(|name| name.eq_ignore_ascii_case("<a"));
    name && tag[2..].starts_with(|next| next == '>' || is_stripped_by_python(next))
}

/// Whether `tag` ends a link (`isLinkClose`).
pub(crate) fn closes_anchor(tag: &str) -> bool {
    let name = tag
        .get(..3)
        .is_some_and(|name| name.eq_ignore_ascii_case("</a"));
    name && tag[3..]
        .trim_start_matches(is_stripped_by_python)
        .starts_with('>')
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

    #[test]
    fn test_anchors_are_known_in_any_case() {
        assert!(["<a>", "<A\nb>"].into_iter().all(opens_anchor));
        assert!(!["<ab>", "</a>", "<a/>", "<"].into_iter().any(opens_anchor));
        assert!(["</a>", "</A >"].into_iter().all(closes_anchor));
        assert!(!["<a>", "</abbr>", "</"].into_iter().any(closes_anchor));
    }
}
