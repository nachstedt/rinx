//! The address of a link or an image as an author wrote it, fit for a page.

use std::fmt::{self, Write as _};

use serde::{Deserialize, Serialize};

/// The schemes by which an address runs a script, opens a local file or is a
/// page itself (markdown-it's `validateLink`).
const REFUSED_SCHEMES: [&str; 4] = ["vbscript:", "javascript:", "file:", "data:"];

/// The data an address may hold nevertheless: a picture that runs no script.
const ALLOWED_DATA: [&str; 4] = [
    "data:image/gif;",
    "data:image/png;",
    "data:image/jpeg;",
    "data:image/webp;",
];

/// What the URL standard gives a meaning, beside letters and digits.
const NOT_ENCODED: &[u8] = b";/?:@&=+$,-_.!~*'()#[]";

/// An address that Markdown writes, percent-encoded, which leads a browser to no
/// script, no local file and no page made of data.
///
/// A browser drops control characters and spaces around an address, and tabs
/// and line endings anywhere in it, before it looks at the scheme:
/// `java<TAB>script:` is a script to it. Encoded they are part of the address,
/// which is then a relative one. So the scheme is judged after encoding, and
/// nothing may be done to an address between that and the page. That is why
/// [`Self::moved`] judges again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct LinkAddress(String);

impl LinkAddress {
    /// The address written as `written`, encoded or not, or `None` for one that
    /// no link may have.
    #[must_use]
    pub fn new(written: &str) -> Option<Self> {
        let encoded = encoded(written);
        is_harmless(&encoded).then_some(Self(encoded))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// This address as `relocate` writes it for another page, or as it is where
    /// that would make it one that no link may have.
    #[must_use]
    pub fn moved(&self, relocate: impl FnOnce(&str) -> String) -> Self {
        Self::new(&relocate(&self.0)).unwrap_or_else(|| self.clone())
    }
}

/// `written` with every byte percent-encoded that has no place in a URL. What is
/// encoded already stays.
fn encoded(written: &str) -> String {
    let bytes = written.as_bytes();
    let mut encoded = String::with_capacity(written.len());
    for (at, &byte) in bytes.iter().enumerate() {
        let is_escape = byte == b'%'
            && bytes
                .get(at + 1..at + 3)
                .is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit));
        if byte.is_ascii_alphanumeric() || NOT_ENCODED.contains(&byte) || is_escape {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// Whether a browser may follow `encoded`, which holds nothing that a browser
/// drops: its scheme is what stands before the first colon, in any case.
fn is_harmless(encoded: &str) -> bool {
    let starts_with = |start: &&str| {
        encoded
            .get(..start.len())
            .is_some_and(|found| found.eq_ignore_ascii_case(start))
    };
    !REFUSED_SCHEMES.iter().any(&starts_with) || ALLOWED_DATA.iter().any(starts_with)
}

/// Why a [`LinkAddress`] could not be read: no link may lead there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefusedAddress;

impl fmt::Display for RefusedAddress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("no link may lead to a script, a local file or a page made of data")
    }
}

impl TryFrom<String> for LinkAddress {
    type Error = RefusedAddress;

    fn try_from(written: String) -> Result<Self, Self::Error> {
        Self::new(&written).ok_or(RefusedAddress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_refuses_what_a_browser_should_not_follow() {
        // Given
        let refused = [
            "javascript:a",
            "JavaScript:a",
            "vbscript:a",
            "file:///a",
            "data:text/html,a",
            "data:image/svg+xml;a",
            "data:",
        ];
        let allowed = [
            "",
            "a",
            "#javascript:a",
            "./data:a",
            "data:image/PNG;base64,a",
            "tel:1",
        ];

        // When / Then
        for written in refused {
            assert_eq!(LinkAddress::new(written), None, "{written}");
        }
        for written in allowed {
            let address = LinkAddress::new(written).expect("a link may lead there");
            assert_eq!(address.as_str(), written);
        }
    }

    #[test]
    fn test_new_keeps_what_hides_a_scheme_encoded() {
        for (written, expected) in [
            ("java\tscript:a", "java%09script:a"),
            ("java%09script:a", "java%09script:a"),
            (" javascript:a", "%20javascript:a"),
            ("\u{1}javascript:a", "%01javascript:a"),
            ("java\r\nscript:a", "java%0D%0Ascript:a"),
        ] {
            // Given / When
            let address = LinkAddress::new(written).expect("a relative address");

            // Then
            assert_eq!(address.as_str(), expected);
        }
    }

    #[test]
    fn test_encoded_encodes_once() {
        for (written, expected) in [
            ("https://[::1]:8/a?b=c&d#e", "https://[::1]:8/a?b=c&d#e"),
            ("ü <b>", "%C3%BC%20%3Cb%3E"),
            ("%C3%bc", "%C3%bc"),
            ("100% %2 %ü", "100%25%20%252%20%25%C3%BC"),
        ] {
            // Given / When
            let once = encoded(written);

            // Then
            assert_eq!(once, expected);
            assert_eq!(encoded(&once), once);
        }
    }

    #[test]
    fn test_is_harmless_compares_schemes_whatever_their_case() {
        // Given / When / Then
        assert!(!is_harmless("FILE:a"));
        assert!(is_harmless("DATA:Image/Gif;a"));
        assert!(is_harmless("dat"));
    }

    #[test]
    fn test_moved_never_makes_a_script_of_an_address() {
        // Given
        let address = LinkAddress::new("a.html").expect("an address");

        // When
        let moved = address.moved(|address| format!("x y/{address}"));
        let refused = address.moved(|_| "javascript:a".to_string());

        // Then
        assert_eq!(moved.as_str(), "x%20y/a.html");
        assert_eq!(refused, address);
    }

    #[test]
    fn test_an_address_is_judged_when_it_is_read() {
        // Given
        let read = serde_json::from_str::<LinkAddress>;

        // When / Then
        assert_eq!(read("\"a%20b\"").expect("reads").as_str(), "a%20b");
        let refused = read("\"javascript:a\"").expect_err("a script");
        assert!(
            refused.to_string().contains("no link may lead"),
            "{refused}"
        );
    }
}
