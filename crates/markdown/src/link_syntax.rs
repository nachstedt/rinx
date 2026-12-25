//! Reading a link's destination and title, which a link definition and an
//! inline link write alike (markdown-it's `helpers`).

use crate::characters::is_stripped_by_python;
use crate::unescape::unescape_all;

/// How many parentheses may be open at once in a destination.
const MAX_OPEN_PARENTHESES: usize = 32;

/// What [`parse_link_destination`] reads.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ScannedDestination {
    /// The byte after its last one, the closing `>` included.
    pub(crate) end: usize,
    /// The destination, unescaped and without the whitespace around it.
    pub(crate) destination: String,
    /// Whether a link may lead there.
    pub(crate) is_allowed: bool,
}

/// Reads the destination at byte `start` of `text`: `<...>`, or everything up
/// to a space, a control character or a closing parenthesis that none opened.
pub(crate) fn parse_link_destination(text: &str, start: usize) -> Option<ScannedDestination> {
    let (written, end) = if text.as_bytes().get(start) == Some(&b'<') {
        let close = bracketed_destination_end(text, start + 1)?;
        (start + 1..close, close + 1)
    } else {
        let end = bare_destination_end(text, start)?;
        (start..end, end)
    };
    // markdown-it trims it while normalizing the URL.
    let destination = trimmed_destination(&unescape_all(&text[written])).to_string();
    Some(ScannedDestination {
        end,
        is_allowed: is_allowed_destination(&destination),
        destination,
    })
}

/// `destination` without the whitespace around it, as markdown-it's
/// `normalizeLink` leaves it.
pub(crate) fn trimmed_destination(destination: &str) -> &str {
    destination.trim_matches(is_stripped_by_python)
}

/// Whether a link may lead to `destination`: not to a script, a local file or
/// data other than an image (markdown-it's `validateLink`).
///
/// It is judged as written. markdown-it judges the normalized URL, from which
/// an empty user name is gone: `data:@image/png;x` is an image to it.
pub(crate) fn is_allowed_destination(destination: &str) -> bool {
    let destination = destination.to_lowercase();
    let is_among = |starts: &[&str]| starts.iter().any(|start| destination.starts_with(start));
    let images = [
        "data:image/gif;",
        "data:image/png;",
        "data:image/jpeg;",
        "data:image/webp;",
    ];
    !is_among(&["vbscript:", "javascript:", "file:", "data:"]) || is_among(&images)
}

/// The byte of the `>` closing a destination whose text starts at `start`.
fn bracketed_destination_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = start;
    loop {
        match bytes.get(at)? {
            b'\n' | b'<' => return None,
            b'>' => return Some(at),
            b'\\' if at + 1 < bytes.len() => at += 2,
            _ => at += 1,
        }
    }
}

/// The byte after a destination written without `<`.
fn bare_destination_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = start;
    let mut open = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            0..=b' ' | 0x7f => break,
            b'\\' if at + 1 < bytes.len() => {
                if bytes[at + 1] == b' ' {
                    break;
                }
                at += 1;
            }
            b'(' => {
                open += 1;
                if open > MAX_OPEN_PARENTHESES {
                    return None;
                }
            }
            b')' if open == 0 => break,
            b')' => open -= 1,
            _ => {}
        }
        at += 1;
    }
    (at > start && open == 0).then_some(at)
}

/// A title whose closing quote has not been found yet. In a definition it may
/// go on in the next line.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct OpenTitle {
    /// The character that will close it.
    close: u8,
    /// Its text so far, unescaped.
    title: String,
}

/// What [`parse_link_title`] and [`OpenTitle::resume`] found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TitleScan {
    /// No title starts here, or a `(` stands in one written in parentheses.
    None,
    /// The text ended inside the title.
    Open(OpenTitle),
    /// A whole title.
    Closed {
        /// The byte after its closing quote.
        end: usize,
        /// Its text, unescaped.
        title: String,
    },
}

/// Reads the title at byte `start` of `text`: `"..."`, `'...'` or `(...)`.
pub(crate) fn parse_link_title(text: &str, start: usize) -> TitleScan {
    let close = match text.as_bytes().get(start) {
        Some(&quote @ (b'"' | b'\'')) => quote,
        Some(b'(') => b')',
        _ => return TitleScan::None,
    };
    let opened = OpenTitle {
        close,
        title: String::new(),
    };
    opened.resume(text, start + 1)
}

impl OpenTitle {
    /// Reads on at byte `start` of `text`.
    pub(crate) fn resume(mut self, text: &str, start: usize) -> TitleScan {
        let bytes = text.as_bytes();
        let mut at = start;
        while let Some(&byte) = bytes.get(at) {
            if byte == self.close {
                return TitleScan::Closed {
                    end: at + 1,
                    title: self.title + &unescape_all(&text[start..at]),
                };
            }
            if byte == b'(' && self.close == b')' {
                return TitleScan::None;
            }
            at += if byte == b'\\' && at + 1 < bytes.len() {
                2
            } else {
                1
            };
        }
        self.title.push_str(&unescape_all(&text[start..]));
        TitleScan::Open(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rest of `text` after a destination at its start, and the
    /// destination.
    fn destination(text: &str) -> Option<(String, &str)> {
        let found = parse_link_destination(text, 0)?;
        Some((found.destination, &text[found.end..]))
    }

    #[test]
    fn test_parse_link_destination_in_angle_brackets() {
        // Given / When / Then
        assert_eq!(
            destination(r"<a b\>&amp;> x"),
            Some(("a b>&".to_string(), " x"))
        );
        assert_eq!(destination("<>"), Some((String::new(), "")));
        assert_eq!(destination("<a<b>"), None);
        assert_eq!(destination("<a\nb>"), None);
        assert_eq!(destination("<a"), None);
        assert_eq!(destination("<a\\"), None);
    }

    #[test]
    fn test_parse_link_destination_without_brackets() {
        // Given / When / Then
        assert_eq!(
            destination("/é(b)c) x"),
            Some(("/é(b)c".to_string(), ") x"))
        );
        assert_eq!(destination(r"a\ b"), Some(("a".to_string(), r"\ b")));
        assert_eq!(destination(r"a\)b"), Some(("a)b".to_string(), "")));
        assert_eq!(destination("a\u{7f}"), Some(("a".to_string(), "\u{7f}")));
        assert_eq!(destination("(a"), None);
        assert_eq!(destination(" a"), None);
        assert_eq!(destination(""), None);
    }

    #[test]
    fn test_parse_link_destination_judges_it_trimmed_and_unescaped() {
        // Given
        let is_allowed = |text| parse_link_destination(text, 0).map(|found| found.is_allowed);

        // When / Then
        assert_eq!(destination("< a\u{a0}>"), Some(("a".to_string(), "")));
        assert_eq!(is_allowed("< a\u{a0}>"), Some(true));
        assert_eq!(is_allowed("< &#74;avascript:x>"), Some(false));
        assert_eq!(is_allowed("file:///x"), Some(false));
    }

    #[test]
    fn test_trimmed_destination_keeps_what_python_does_not_strip() {
        // Given / When / Then
        assert_eq!(trimmed_destination("\u{1c} a b\u{200b}\n"), "a b\u{200b}");
    }

    #[test]
    fn test_is_allowed_refuses_scripts_files_and_data() {
        // Given
        let refused = [
            "JavaScript:x",
            "vbscript:x",
            "file:///x",
            "data:text/html,x",
            "data:@image/png;x",
        ];
        let allowed = ["/x", "http://x", "data:image/PNG;base64,x", "myfile:x"];

        // When / Then
        assert!(!refused.into_iter().any(is_allowed_destination));
        assert!(allowed.into_iter().all(is_allowed_destination));
    }

    #[test]
    fn test_bracketed_destination_end_skips_an_escaped_bracket() {
        // Given / When / Then
        assert_eq!(bracketed_destination_end(r"<\>>", 1), Some(3));
        assert_eq!(bracketed_destination_end("<\\é>", 1), Some(4));
    }

    #[test]
    fn test_bare_destination_end_limits_the_open_parentheses() {
        // Given
        let nested = |depth: usize| "(".repeat(depth) + &")".repeat(depth);

        // When / Then
        assert_eq!(bare_destination_end(&nested(32), 0), Some(64));
        assert_eq!(bare_destination_end(&nested(33), 0), None);
    }

    #[test]
    fn test_parse_link_title_with_each_quote() {
        // Given
        for text in [r#""a\"b&lt;" x"#, r"'a\'b&lt;' x", r"(a\)b&lt;) x"] {
            // When
            let scan = parse_link_title(text, 0);

            // Then
            let TitleScan::Closed { end, title } = scan else {
                panic!("{text} is not closed: {scan:?}");
            };
            assert_eq!(&text[end..], " x");
            assert!(title.starts_with('a') && title.ends_with("b<"), "{title}");
        }
        assert_eq!(parse_link_title("a", 0), TitleScan::None);
        assert_eq!(parse_link_title("", 0), TitleScan::None);
        assert_eq!(parse_link_title("(a(b)", 0), TitleScan::None);
    }

    #[test]
    fn test_resume_reads_a_title_over_two_lines() {
        // Given
        let text = "'a\nb' c";
        let TitleScan::Open(open) = parse_link_title(&text[..3], 0) else {
            panic!("the first line leaves the title open");
        };

        // When
        let scan = open.resume(text, 3);

        // Then
        assert_eq!(
            scan,
            TitleScan::Closed {
                end: 5,
                title: "a\nb".to_string()
            }
        );
    }
}
