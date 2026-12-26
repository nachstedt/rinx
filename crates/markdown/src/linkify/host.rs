//! The names of hosts.
//!
//! A name is only taken whole: what follows it must be the end of the text, a
//! space or punctuation that ends a host. So no shorter name is ever tried.

use super::{is_boundary, is_letter, is_separator};

/// The most characters of a label.
const LONGEST_LABEL: usize = 63;

/// The most labels of a host without a scheme, its ending included.
const MOST_LABELS: usize = 11;

/// The endings by which a host without a scheme is known, beside those of two
/// letters in [`COUNTRIES`] and the encoded ones, `xn--…` (`tlds_default`).
///
/// linkify-it-py has a list of all endings as well, which a program may set in
/// place of these. MyST-Parser does not.
const ENDINGS: [&str; 18] = [
    "biz", "com", "edu", "gov", "net", "org", "pro", "web", "xxx", "aero", "asia", "coop", "info",
    "museum", "name", "shop", "рф", "РФ",
];

/// The endings of two letters: for each first letter, in the order of the
/// alphabet, the second ones (`tlds_2ch_src_re`).
const COUNTRIES: [&str; 26] = [
    "cdefgilmnoqrstuwxz",
    "abdefghijmnorstvwyz",
    "acdfghiklmnoruvwxyz",
    "ejkmoz",
    "cegrstu",
    "ijkmor",
    "abdefghilmnpqrstuwy",
    "kmnrtu",
    "delmnoqrst",
    "emop",
    "eghimnprwyz",
    "abcikrstuvy",
    "acdeghklmnopqrstuvwxyz",
    "acefgilopruz",
    "m",
    "aefghklmnrstwy",
    "a",
    "eosuw",
    "abcdeghijklmnortuvxyz",
    "cdfghjklmnortvwz",
    "agksyz",
    "aceginu",
    "fs",
    "",
    "et",
    "amw",
];

/// The labels of a host.
struct Labels<'t> {
    /// The byte behind the last one.
    end: usize,
    count: usize,
    last: &'t str,
}

/// The labels at `start` of `text`, unless one of them cannot be one or there
/// are more than `most`.
fn labels(text: &str, start: usize, most: usize) -> Option<Labels<'_>> {
    let mut at = start;
    for count in 1..=most {
        let last = label(&text[at..])?;
        let end = at + last.len();
        let next = text[end..].strip_prefix('.');
        let goes_on = |after: &str| after.starts_with(|next| next == '-' || is_letter(next));
        if !next.is_some_and(goes_on) {
            return Some(Labels { end, count, last });
        }
        at = end + 1;
    }
    None
}

/// The letters and hyphens at the start of `text`, if they can be a label.
fn label(text: &str) -> Option<&str> {
    let is_outside = |character| character != '-' && !is_letter(character);
    let mut length = 0;
    let mut last = '-';
    for (count, character) in text.chars().enumerate() {
        if is_outside(character) {
            break;
        }
        if count == LONGEST_LABEL || count == 0 && character == '-' {
            return None;
        }
        length += character.len_utf8();
        last = character;
    }
    (last != '-').then(|| &text[..length])
}

/// Whether a host may end at `end` (`src_host_terminator`).
fn is_end(text: &str, end: usize) -> bool {
    let mut rest = text[end..].chars();
    let Some(next) = rest.next() else {
        return true;
    };
    let after = rest.next();
    match next {
        '-' | '_' => false,
        ':' => !after.is_some_and(|it| it.is_ascii_digit()),
        '.' => after.is_none_or(|it| it != '-' && is_boundary(it)),
        _ => is_separator(next) || is_boundary(next),
    }
}

/// The end of the port at `at`, which is `at` where none stands.
fn port_end(text: &str, at: usize) -> usize {
    let Some(rest) = text[at..].strip_prefix(':') else {
        return at;
    };
    let length = rest.bytes().take_while(u8::is_ascii_digit).count();
    let digits = &rest[..length];
    let is_port = match length {
        1..=4 => true,
        5 => !digits.starts_with('0') && digits.parse::<u16>().is_ok(),
        _ => false,
    };
    if is_port { at + 1 + length } else { at }
}

/// `end` if a host may end there.
fn checked(text: &str, end: usize) -> Option<usize> {
    is_end(text, end).then_some(end)
}

/// The end of the host at `start`, whatever its name.
pub(super) fn strict_end(text: &str, start: usize) -> Option<usize> {
    checked(text, labels(text, start, usize::MAX)?.end)
}

/// The end of the host at `start` with its port.
pub(super) fn end_with_port(text: &str, start: usize) -> Option<usize> {
    let end = labels(text, start, usize::MAX)?.end;
    checked(text, port_end(text, end))
}

/// The same for a host of two labels or more, or `localhost`.
pub(super) fn public_end(text: &str, start: usize) -> Option<usize> {
    let Labels { end, count, last } = labels(text, start, usize::MAX)?;
    let is_public = if count == 1 {
        last.eq_ignore_ascii_case("localhost")
    } else {
        !last.contains('-') || is_encoded(last)
    };
    is_public.then(|| checked(text, port_end(text, end)))?
}

/// The end of the host at `start` with its port, if it has a known ending.
pub(super) fn named_end(text: &str, start: usize) -> Option<usize> {
    checked(text, port_end(text, known_end(text, start)?))
}

/// The end of the host at `start`, which has a known ending or is an IP
/// address.
pub(super) fn named_or_ip_end(text: &str, start: usize) -> Option<usize> {
    let end = ip_end(text, start).or_else(|| known_end(text, start));
    checked(text, end?)
}

/// The end of the host at `start`, if it has a known ending.
fn known_end(text: &str, start: usize) -> Option<usize> {
    let Labels { end, count, last } = labels(text, start, MOST_LABELS)?;
    (count > 1 && is_ending(last)).then_some(end)
}

/// The end of the IP address at `start` that nothing makes a longer name.
fn ip_end(text: &str, start: usize) -> Option<usize> {
    let Labels { end, count, .. } = labels(text, start, 4)?;
    let is_byte = |label: &str| {
        let is_number = label.bytes().all(|byte| byte.is_ascii_digit());
        is_number && label.len() <= 3 && label.parse::<u8>().is_ok()
    };
    (count == 4 && text[start..end].split('.').all(is_byte)).then_some(end)
}

/// Whether a host whose last label is `label` is known without a scheme.
fn is_ending(label: &str) -> bool {
    let is_country = || {
        let &[first, second] = label.as_bytes() else {
            return false;
        };
        let first = first.to_ascii_lowercase().wrapping_sub(b'a');
        let seconds = COUNTRIES.get(usize::from(first));
        seconds.is_some_and(|it| it.as_bytes().contains(&second.to_ascii_lowercase()))
    };
    let is_same = |ending: &&str| ending.eq_ignore_ascii_case(label);
    is_country() || ENDINGS.iter().any(is_same) || is_encoded(label)
}

/// Whether `label` is one that is not written in ASCII, encoded (`src_xn`).
fn is_encoded(label: &str) -> bool {
    let has_prefix = label
        .get(..4)
        .is_some_and(|it| it.eq_ignore_ascii_case("xn--"));
    let is_ascii = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-';
    has_prefix && label.len() > 4 && label.bytes().all(is_ascii)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How much of `text` is a host, by `read`.
    fn read(read: impl Fn(&str, usize) -> Option<usize>, text: &str) -> Option<&str> {
        Some(&text[..read(text, 0)?])
    }

    #[test]
    fn test_labels_are_counted_up_to_the_limit() {
        // Given
        let read = |text, most| labels(text, 0, most).map(|it| (it.end, it.count, it.last));

        // When / Then
        assert_eq!(read("a.b-c.dé. e", 3), Some((9, 3, "dé")));
        assert_eq!(read("a.b.c", 2), None);
        assert_eq!(read("a.-b", 2), None);
        assert_eq!(read("a..b", 2), Some((1, 1, "a")));
    }

    #[test]
    fn test_label_has_no_hyphen_at_its_ends() {
        // Given
        let longest = "é".repeat(LONGEST_LABEL);
        let longer = "é".repeat(LONGEST_LABEL + 1);

        // When / Then
        assert_eq!(label("a-b.c"), Some("a-b"));
        assert_eq!(label("a$1/"), Some("a$1"));
        assert_eq!(label(&longest), Some(longest.as_str()));
        for text in ["", "-a", "a-", "a-.b", "_a", ">", &longer] {
            assert_eq!(label(text), None, "{text}");
        }
    }

    #[test]
    fn test_is_end_looks_at_two_characters() {
        for text in [
            "", " ", ".", ". a", "..", "/", ":", ":a", ">", "｜", ")", "@",
        ] {
            assert!(is_end(text, 0), "{text}");
        }
        for text in ["-", "_", ":1", ".-", ".a", ".>", "$", "|"] {
            assert!(!is_end(text, 0), "{text}");
        }
    }

    #[test]
    fn test_port_end_takes_what_can_be_a_port() {
        for (text, end) in [
            (":1", 2),
            (":0080a", 5),
            (":65535", 6),
            (":65536", 0),
            (":01234", 0),
            (":123456", 0),
            (":", 0),
            ("", 0),
        ] {
            assert_eq!(port_end(text, 0), end, "{text}");
        }
    }

    #[test]
    fn test_checked_is_an_end_where_a_host_may_end() {
        assert_eq!((checked("ab c", 2), checked("abc", 2)), (Some(2), None));
    }

    #[test]
    fn test_hosts_behind_a_scheme_may_have_any_name() {
        // Given / When / Then
        assert_eq!(read(strict_end, "a/"), Some("a"));
        assert_eq!(read(strict_end, "a:80"), None);
        assert_eq!(read(end_with_port, "a.b:80/"), Some("a.b:80"));
        assert_eq!(read(end_with_port, "a.b:x"), Some("a.b"));
        assert_eq!(read(end_with_port, "a_b"), None);
    }

    #[test]
    fn test_public_end_needs_two_labels() {
        for text in ["localhost", "LocalHost:1", "a.b", "a.xn--p1ai"] {
            assert_eq!(read(public_end, text), Some(text));
        }
        for text in ["a", "a.b-c", "a.xn--é"] {
            assert_eq!(read(public_end, text), None, "{text}");
        }
    }

    #[test]
    fn test_named_end_needs_a_known_ending() {
        // Given
        let longest = "a.".repeat(MOST_LABELS - 1) + "de";
        let longer = format!("a.{longest}");

        // When / Then
        for text in ["a.de", "A.COM", "a.b.рф:1", "a.xn--p1ai", &longest] {
            assert_eq!(read(named_end, text), Some(text));
        }
        for text in ["com", "a.b", "a.txt", "1.2.3.4", "a.dex", "a.xn--", &longer] {
            assert_eq!(read(named_end, text), None, "{text}");
        }
    }

    #[test]
    fn test_named_or_ip_end_takes_an_ip_address() {
        for text in ["1.2.3.4", "255.099.0.1", "1.2.3.4.de", "a.de"] {
            assert_eq!(read(named_or_ip_end, text), Some(text));
        }
        for text in ["1.2.3", "1.2.3.256", "1.2.3.0001", "1.2.3.4.5"] {
            assert_eq!(read(named_or_ip_end, text), None, "{text}");
        }
        assert_eq!(
            (ip_end("1.2.3.4", 0), ip_end("1.2.3.a", 0)),
            (Some(7), None)
        );
        assert_eq!((known_end("a.de", 0), known_end("de", 0)), (Some(4), None));
    }

    #[test]
    fn test_is_ending_ignores_case() {
        for ending in ["de", "AT", "zw", "museum", "Org", "РФ", "xn--A"] {
            assert!(is_ending(ending), "{ending}");
        }
        for other in ["", "a", "xy", "md", "rs", "1a", "comm", "é"] {
            assert_eq!(is_ending(other), ["md", "rs"].contains(&other), "{other}");
        }
    }

    #[test]
    fn test_is_encoded_needs_more_than_the_prefix() {
        assert!(is_encoded("XN--a-"));
        assert!(!["xn--", "xn-a", "xn--é", ""].into_iter().any(is_encoded));
    }
}
