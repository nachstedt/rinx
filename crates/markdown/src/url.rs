//! The form in which a page shows a link's destination (markdown-it's
//! `normalize_url` and the parts of `mdurl` it needs).
//!
//! The tree has destinations as written. What makes a page of it writes them
//! with [`normalize_link`], and shows an autolink's address with
//! [`normalize_link_text`].

use std::fmt::Write;

use crate::link_syntax::trimmed_destination;
use crate::punycode;

/// `destination` as the `href` or `src` markdown-it writes: percent-encoded,
/// and the name of an international host in ASCII.
#[must_use]
pub fn normalize_link(destination: &str) -> String {
    let mut url = Url::parse(destination);
    if url.has_known_host()
        && let Some(host) = map_labels(&url.host, ascii_label)
    {
        url.host = host;
    }
    if url.host.contains(':') {
        // The brackets of an IPv6 address stay.
        let host = percent_encoded(&url.host);
        return format!(
            "{}[{host}]{}{}",
            percent_encoded(&url.before_host()),
            url.port_with_colon(),
            percent_encoded(&url.rest)
        );
    }
    percent_encoded(&url.format())
}

/// The address of an autolink as markdown-it shows it: with the characters that
/// percent-encoding and an ASCII host name stand for.
#[must_use]
pub fn normalize_link_text(address: &str) -> String {
    let mut url = Url::parse(address);
    if url.has_known_host()
        && let Some(host) = map_labels(&url.host, unicode_label)
    {
        url.host = host;
    }
    percent_decoded(&url.format())
}

/// The characters [`percent_encoded`] leaves, beside letters and digits.
const NOT_ENCODED: &[u8] = b";/?:@&=+$,-_.!~*'()#";

/// The characters [`percent_decoded`] leaves encoded.
const NOT_DECODED: &[u8] = b";/?:@&=+$,#%";

/// The most characters of a host.
const LONGEST_HOST: usize = 255;

/// The most characters of a label in it.
const LONGEST_LABEL: usize = 63;

/// A URL taken apart as far as its host needs it (`mdurl.parse` with
/// `slashes_denote_host`).
#[derive(Debug, Default, PartialEq, Eq)]
struct Url<'u> {
    /// The scheme with its colon, or nothing.
    protocol: &'u str,
    /// Whether `//` follows.
    has_slashes: bool,
    /// What stands before an `@`.
    auth: &'u str,
    /// The host, without the brackets of an IPv6 address.
    host: String,
    /// The port without its colon, or nothing.
    port: &'u str,
    /// The path, query and fragment.
    rest: String,
}

impl<'u> Url<'u> {
    /// Takes `url` apart.
    fn parse(url: &'u str) -> Self {
        let url = trimmed_destination(url);
        let protocol = protocol(url);
        let after = &url[protocol.len()..];
        let is_script = protocol == "javascript:";
        let unslashed = after.strip_prefix("//").filter(|_| !is_script);
        let is_slashed = ["http:", "https:", "ftp:", "gopher:", "file:"].contains(&protocol);
        let mut parsed = Self {
            protocol,
            has_slashes: unslashed.is_some(),
            ..Self::default()
        };
        let after = unslashed.unwrap_or(after);
        if is_script || !parsed.has_slashes && (protocol.is_empty() || is_slashed) {
            parsed.rest = after.to_string();
        } else {
            parsed.parse_host(after);
        }
        parsed
    }

    /// Reads the host at the start of `text`, and what stands around it.
    fn parse_host(&mut self, text: &'u str) {
        // An `@` counts up to the end of the host, the last one.
        let end = text.find(['/', '?', '#']).unwrap_or(text.len());
        let mut after = text;
        if let Some(at) = text[..end].rfind('@') {
            self.auth = &text[..at];
            after = &text[at + 1..];
        }
        let is_outside = |character| "%/?;#'{}|\\^`<>\" \r\n\t".contains(character);
        let end = after.find(is_outside).unwrap_or(after.len());
        let written = &after[..end];
        let written = written.strip_suffix(':').unwrap_or(written);
        self.rest = after[written.len()..].to_string();

        let mut host = written;
        if let Some((name, port)) = written.rsplit_once(':')
            && port.bytes().all(|byte| byte.is_ascii_digit())
        {
            host = name;
            self.port = port;
        }
        let address = host
            .strip_prefix('[')
            .and_then(|host| host.strip_suffix(']'));
        if let Some(address) = address {
            self.host = address.to_string();
        } else {
            let (name, others) = host.split_at(host_name_length(host));
            self.host = name.to_string();
            self.rest.insert_str(0, others);
        }
        let brackets = if address.is_some() { 2 } else { 0 };
        if self.host.chars().count() + brackets > LONGEST_HOST {
            self.host.clear();
        }
    }

    /// Whether the host is one of the internet: other schemes may write
    /// something else in its place.
    fn has_known_host(&self) -> bool {
        !self.host.is_empty() && ["", "http:", "https:", "mailto:"].contains(&self.protocol)
    }

    /// What stands before the host.
    fn before_host(&self) -> String {
        let slashes = if self.has_slashes { "//" } else { "" };
        let at = if self.auth.is_empty() { "" } else { "@" };
        format!("{}{slashes}{}{at}", self.protocol, self.auth)
    }

    /// The port with its colon, or nothing.
    fn port_with_colon(&self) -> String {
        if self.port.is_empty() {
            String::new()
        } else {
            format!(":{}", self.port)
        }
    }

    /// The URL in one piece (`mdurl.format`).
    fn format(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        let (before, port) = (self.before_host(), self.port_with_colon());
        format!("{before}{host}{port}{}", self.rest)
    }
}

/// The scheme that `url` starts with and its colon, or nothing.
///
/// Only ASCII counts. In markdown-it-py three other letters do as well, those
/// that Python takes for `i`, `s` or `k` when it ignores case.
fn protocol(url: &str) -> &str {
    let is_in_scheme = |byte: u8| byte.is_ascii_alphanumeric() || b".+-".contains(&byte);
    let length = url.bytes().take_while(|&byte| is_in_scheme(byte)).count();
    if length > 0 && url[length..].starts_with(':') {
        &url[..=length]
    } else {
        ""
    }
}

/// How many bytes of `host` can be a host's name. Characters that are not ASCII
/// can, but only in a label of nothing else that cannot.
fn host_name_length(host: &str) -> usize {
    let is_ascii_name =
        |character: char| character.is_ascii_alphanumeric() || "+-_".contains(character);
    let mut start = 0;
    for label in host.split('.') {
        let is_name = |character: char| is_ascii_name(character) || !character.is_ascii();
        if !label.chars().all(is_name) || label.chars().count() > LONGEST_LABEL {
            let name = label.chars().take(LONGEST_LABEL);
            return start + name.take_while(|&it| is_ascii_name(it)).count();
        }
        start += label.len() + 1;
    }
    host.len()
}

/// `host` with `map` applied to each of its labels, and periods between them.
/// `None` if that fails for one.
fn map_labels(host: &str, map: impl Fn(&str) -> Option<String>) -> Option<String> {
    let labels: Option<Vec<String>> = host
        .split(['.', '\u{3002}', '\u{ff0e}', '\u{ff61}'])
        .map(map)
        .collect();
    Some(labels?.join("."))
}

/// A `label` of a host in ASCII.
fn ascii_label(label: &str) -> Option<String> {
    if label.bytes().all(|byte| byte < 0x7f) {
        Some(label.to_string())
    } else {
        Some(format!("xn--{}", punycode::encode(label)?))
    }
}

/// A `label` of a host with the characters its ASCII form stands for.
fn unicode_label(label: &str) -> Option<String> {
    match label.strip_prefix("xn--") {
        Some(encoded) => punycode::decode(&encoded.to_lowercase()),
        None => Some(label.to_string()),
    }
}

/// `text` with everything but [`NOT_ENCODED`], letters and digits
/// percent-encoded. What is encoded already stays (`mdurl.encode`).
fn percent_encoded(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for (at, &byte) in text.as_bytes().iter().enumerate() {
        let stays = byte.is_ascii_alphanumeric()
            || NOT_ENCODED.contains(&byte)
            || byte == b'%' && escaped_byte(&text.as_bytes()[at..]).is_some();
        if stays {
            encoded.push(char::from(byte));
        } else {
            push_escaped(byte, &mut encoded);
        }
    }
    encoded
}

/// `text` with what is percent-encoded replaced by what it stands for, except
/// for [`NOT_DECODED`] (`mdurl.decode`).
fn percent_decoded(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        decoded.push_str(&rest[..start]);
        rest = &rest[start..];
        let bytes: Vec<u8> = rest.as_bytes().chunks(3).map_while(escaped_byte).collect();
        if bytes.is_empty() {
            decoded.push('%');
            rest = &rest[1..];
        } else {
            push_decoded(&bytes, &mut decoded);
            rest = &rest[3 * bytes.len()..];
        }
    }
    decoded + rest
}

/// The byte that the `%` and two digits at the start of `text` stand for.
fn escaped_byte(text: &[u8]) -> Option<u8> {
    let &[b'%', high, low, ..] = text else {
        return None;
    };
    let digit = |byte| char::from(byte).to_digit(16);
    u8::try_from(digit(high)? * 16 + digit(low)?).ok()
}

/// Appends `byte` as `%` and two digits.
fn push_escaped(byte: u8, output: &mut String) {
    // Writing to a string cannot fail.
    let _ = write!(output, "%{byte:02X}");
}

/// Appends the characters that `bytes` are in UTF-8, or U+FFFD for each byte
/// that belongs to none.
fn push_decoded(bytes: &[u8], output: &mut String) {
    let mut rest = bytes;
    while let Some(&first) = rest.first() {
        if NOT_DECODED.contains(&first) {
            push_escaped(first, output);
            rest = &rest[1..];
            continue;
        }
        let length = match first {
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf7 => 4,
            _ => 1,
        };
        let character = rest.get(..length).map(std::str::from_utf8);
        if let Some(Ok(character)) = character {
            output.push_str(character);
            rest = &rest[length..];
        } else {
            output.push(char::REPLACEMENT_CHARACTER);
            rest = &rest[1..];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_link_writes_what_markdown_it_does() {
        // Given
        let cases = [
            ("/a b?ä=\"%20%zz#c|", "/a%20b?%C3%A4=%22%20%25zz#c%7C"),
            ("http://münchen.de/ü", "http://xn--mnchen-3ya.de/%C3%BC"),
            ("//ü。de", "//xn--tda.de"),
            ("mailto:a@ü.de", "mailto:a@xn--tda.de"),
            ("skype:ü", "skype:%C3%BC"),
            ("http://[::1]:80/[a]", "http://[::1]:80/%5Ba%5D"),
            ("http://u ser@a:80/", "http://u%20ser@a:80/"),
            ("http://a:/x", "http://a:/x"),
            ("http://[a\u{7f}]/", "http://xn--a%7F-/"),
            (" a\u{a0}", "a"),
            ("", ""),
        ];

        for (destination, expected) in cases {
            // When / Then
            assert_eq!(normalize_link(destination), expected);
        }
    }

    #[test]
    fn test_normalize_link_text_writes_what_markdown_it_does() {
        // Given
        let cases = [
            (
                "http://xn--mnchen-3ya.de/%C3%BC%2F",
                "http://münchen.de/ü%2F",
            ),
            ("http://xn--!.xn--tda/", "http://!.xn--tda/"),
            ("http://xn--MNCHEN-3ya.de/", "http://münchen.de/"),
            ("ab:%F0%9F%98%80%25%zz", "ab:😀%25%zz"),
        ];

        for (address, expected) in cases {
            // When / Then
            assert_eq!(normalize_link_text(address), expected);
        }
    }

    #[test]
    fn test_parse_finds_the_parts_around_a_host() {
        // Given / When
        let url = Url::parse("http://a:b@c@d.e:80/f?g#h");

        // Then
        let expected = Url {
            protocol: "http:",
            has_slashes: true,
            auth: "a:b@c",
            host: "d.e".to_string(),
            port: "80",
            rest: "/f?g#h".to_string(),
        };
        assert_eq!(url, expected);
        assert_eq!(url.format(), "http://a:b@c@d.e:80/f?g#h");
        assert_eq!(url.before_host(), "http://a:b@c@");
        assert_eq!(url.port_with_colon(), ":80");
        assert_eq!(Url::parse("a").port_with_colon(), "");
    }

    #[test]
    fn test_parse_finds_no_host_where_none_is_written() {
        // Given / When / Then
        for text in ["a/b", "http:a", "gopher:a", "javascript://a", "/a//b"] {
            let url = Url::parse(text);
            assert_eq!(url.host, "", "{text}");
            assert_eq!(url.format(), text);
        }
        assert_eq!(Url::parse("ab:c").host, "c");
    }

    #[test]
    fn test_parse_host_leaves_what_cannot_be_a_host_in_the_rest() {
        // Given
        let long = "a.".repeat(128);
        let mut url = Url::default();

        // When
        url.parse_host("a.b!c.d/e");

        // Then
        assert_eq!((url.host.as_str(), url.rest.as_str()), ("a.b", "!c.d/e"));
        assert_eq!(Url::parse(&format!("//{long}/b")).format(), "///b");
    }

    #[test]
    fn test_parse_host_limits_its_length() {
        // Given — an IPv6 address counts with its brackets
        let host = |length: usize| "a.".repeat(length / 2) + &"a".repeat(length % 2);
        let length_of = |text: &str| Url::parse(text).host.len();

        // When / Then
        assert_eq!(length_of(&format!("//{}", host(255))), 255);
        assert_eq!(length_of(&format!("//{}", host(256))), 0);
        assert_eq!(length_of(&format!("//[{}]", host(253))), 253);
        assert_eq!(length_of(&format!("//[{}]", host(254))), 0);
    }

    #[test]
    fn test_parse_host_takes_no_colon_at_its_end() {
        // Given / When
        let url = Url::parse("http://a:/x");

        // Then
        assert_eq!((url.host.as_str(), url.port), ("a", ""));
        assert_eq!(url.rest, ":/x");
    }

    #[test]
    fn test_has_known_host_only_with_schemes_of_the_internet() {
        // Given
        let is_known = |text| Url::parse(text).has_known_host();

        // When / Then
        assert!(["//a", "https://a", "mailto:a@b"].into_iter().all(is_known));
        assert!(!["a", "ftp://a", "ab:c"].into_iter().any(is_known));
    }

    #[test]
    fn test_protocol_is_a_scheme_with_its_colon() {
        // Given / When / Then
        assert_eq!(protocol("a+b.1-:c:d"), "a+b.1-:");
        assert_eq!(protocol(":a"), "");
        assert_eq!(protocol("a/b:c"), "");
    }

    #[test]
    fn test_host_name_length_ends_in_the_first_wrong_label() {
        // Given
        let longest = "é".repeat(63);

        // When / Then
        assert_eq!(host_name_length("a.é.b"), 6);
        assert_eq!(host_name_length("a.bé!.c"), 3);
        assert_eq!(host_name_length(&longest), 126);
        assert_eq!(host_name_length(&"a".repeat(64)), 63);
    }

    #[test]
    fn test_map_labels_splits_at_every_kind_of_period() {
        // Given / When / Then
        let twice = map_labels("a.b。c", |label| Some(label.repeat(2)));
        assert_eq!(twice.as_deref(), Some("aa.bb.cc"));
        assert_eq!(map_labels("a.b", |_| None), None);
    }

    #[test]
    fn test_ascii_label_and_unicode_label_are_opposites() {
        // Given / When / Then
        assert_eq!(ascii_label("ü").as_deref(), Some("xn--tda"));
        assert_eq!(unicode_label("xn--TDA").as_deref(), Some("ü"));
        assert_eq!(ascii_label("a").as_deref(), Some("a"));
        assert_eq!(unicode_label("a").as_deref(), Some("a"));
        assert_eq!(unicode_label("xn--é"), None);
    }

    #[test]
    fn test_percent_encoded_keeps_what_is_encoded() {
        // Given / When / Then
        assert_eq!(percent_encoded("%2f%2 [é]"), "%2f%252%20%5B%C3%A9%5D");
        assert_eq!(percent_encoded("%"), "%25");
    }

    #[test]
    fn test_percent_decoded_leaves_separators_encoded() {
        // Given / When / Then
        assert_eq!(percent_decoded("a%20%2f%c3%A9%"), "a %2Fé%");
        assert_eq!(percent_decoded("%é%41"), "%éA");
    }

    #[test]
    fn test_escaped_byte_needs_two_digits() {
        // Given / When / Then
        assert_eq!(escaped_byte(b"%fFa"), Some(255));
        assert_eq!(escaped_byte(b"%f"), None);
        assert_eq!(escaped_byte(b"%fg"), None);
        assert_eq!(escaped_byte(b"a41"), None);
    }

    #[test]
    fn test_push_escaped_writes_two_upper_case_digits() {
        // Given
        let mut output = String::new();

        // When
        push_escaped(0x0a, &mut output);

        // Then
        assert_eq!(output, "%0A");
    }

    #[test]
    fn test_push_decoded_replaces_broken_characters() {
        // Given
        let cases: [(&[u8], &str); 5] = [
            (b"a#", "a%23"),
            (&[0xe2, 0x82, 0xac], "€"),
            (&[0xe2, 0x82], "\u{fffd}\u{fffd}"),
            (&[0xc3, b'a'], "\u{fffd}a"),
            (&[0xed, 0xa0, 0x80], "\u{fffd}\u{fffd}\u{fffd}"),
        ];

        for (bytes, expected) in cases {
            // When
            let mut output = String::new();
            push_decoded(bytes, &mut output);

            // Then
            assert_eq!(output, expected, "{bytes:?}");
        }
    }
}
