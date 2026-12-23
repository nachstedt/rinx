//! Telling a standalone URI or email address from other text, ported from
//! the `uri` and `email` patterns of docutils' inliner, which decide what a
//! link destination is.
//!
//! Read by hand rather than by a pattern: docutils' look ahead at what
//! follows, over the Unicode tables [`super::punctuation`] holds.

use super::escapes::{MARKER, is_escaped_at};
use super::punctuation::can_follow_end_string;

/// Whether `escaped`, its backslash escapes already markers, starts with an
/// absolute URI or an email address that ends where inline markup could.
pub(super) fn starts_with_uri(escaped: &str) -> bool {
    starts_with_absolute_uri(escaped) || email_host(escaped).is_some_and(ends_within)
}

/// Whether all of `text` is an email address.
pub(super) fn is_email_address(text: &str) -> bool {
    email_host(text).is_some_and(|host| {
        host.chars().all(|c| c == '.' || is_email_char(c))
            && host.chars().count() > 1
            && host.ends_with(is_last_uri_char)
    })
}

/// Whether `text` starts with `scheme:` and a URI's characters, then maybe a
/// `?query` and a `#fragment`.
fn starts_with_absolute_uri(text: &str) -> bool {
    let Some((scheme, mut rest)) = text.split_once(':') else {
        return false;
    };
    let is_scheme = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-'));
    if !is_scheme {
        return false;
    }
    // Each part after the first is there only if the one before it reaches it.
    for next in ["?#", "#", ""] {
        let (part, after) = rest.split_at(run_length(rest, is_uri_char));
        if ends_in_run(part, after) {
            return true;
        }
        let separator = after.chars().next().filter(|c| next.contains(*c));
        if separator.is_none() || !part.ends_with(is_last_uri_char) {
            return false;
        }
        rest = &after[1..];
    }
    false
}

/// What follows the `@` of the email address `text` starts with: its host,
/// with whatever comes after it, or `None` when no address starts there.
fn email_host(text: &str) -> Option<&str> {
    let (name, host) = text.split_once('@')?;
    let is_name = !is_escaped_at(text, name.len())
        && name
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(is_email_char));
    (is_name && host.starts_with(is_email_char)).then_some(host)
}

/// Whether an email's host may end somewhere in `host`, after more than one
/// character.
fn ends_within(host: &str) -> bool {
    let (host, after) = host.split_at(run_length(host, |c| c == '.' || is_email_char(c)));
    host.chars()
        .next()
        .is_some_and(|first| ends_in_run(&host[first.len_utf8()..], after))
}

/// Whether a URI may end after some character of `run`, which `after`
/// follows: one that is no punctuation, where inline markup could end, or any
/// right before a `>`.
fn ends_in_run(run: &str, after: &str) -> bool {
    let following = run.chars().skip(1).map(Some);
    run.chars()
        .zip(following.chain(std::iter::once(after.chars().next())))
        .any(|(last, next)| {
            next == Some('>') || is_last_uri_char(last) && next.is_none_or(can_follow_end_string)
        })
}

/// How many bytes of `text` all satisfy `is_part` from its start on.
fn run_length(text: &str, is_part: impl Fn(char) -> bool) -> usize {
    text.find(|c| !is_part(c)).unwrap_or(text.len())
}

/// docutils' `uric`: an escape marker lets a URI hold an escaped character.
fn is_uri_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == MARKER || "-_.!~*'()[];/:@&=+$,%".contains(c)
}

/// docutils' `urilast`: a URI's character that is no punctuation.
fn is_last_uri_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_~*/=+".contains(c)
}

/// docutils' `emailc`.
fn is_email_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == MARKER || "-_!~*'{|}/#?^`&=+$%".contains(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_starts_with_uri_as_docutils_uri_pattern_matches() {
        // Given — each checked against docutils' `Inliner.patterns.uri`
        for (text, expected) in [
            ("https://example.org/foo_", true),
            ("mailto:foo_", true),
            ("py:mod_", true),
            ("a:b c_", true),
            ("a:b?c_", true),
            ("a:b#c_", true),
            ("a:b?c#d_", true),
            ("a:.#c_", false),
            ("a:b\0>c_", true),
            ("me@example.org_", true),
            ("me@x_ y_", true),
            ("me@x", false),
            ("m\0@xy_", false),
            (".me@xy_", false),
            ("foo_", false),
            ("foo.html_", false),
            ("a: b_", false),
            ("a b:c_", false),
            ("1a:b_", false),
            ("a:_é", false),
            ("a:", false),
            ("", false),
        ] {
            // When / Then
            assert_eq!(starts_with_uri(text), expected, "{text:?}");
        }
    }

    #[test]
    fn test_is_email_address_needs_the_whole_text() {
        // Given / When / Then
        for (text, expected) in [
            ("me@example.org", true),
            ("a.b@c.d", true),
            ("me@x", false),
            ("me@example.org.", false),
            ("me@example.org x", false),
            ("a@b@cd", false),
            ("mailto:me@example.org", false),
            ("page.html", false),
        ] {
            assert_eq!(is_email_address(text), expected, "{text:?}");
        }
    }

    #[test]
    fn test_email_host_is_what_follows_a_whole_name() {
        // Given / When / Then
        assert_eq!(email_host("a.b@c d"), Some("c d"));
        assert_eq!(email_host("a b@c"), None);
        assert_eq!(email_host("a@ c"), None);
    }

    #[test]
    fn test_ends_in_run_asks_what_follows_each_character() {
        // Given / When / Then
        assert!(ends_in_run("ab", ""));
        assert!(!ends_in_run("ab", "é"));
        assert!(ends_in_run("a.b", "é"));
        assert!(!ends_in_run(".", ""));
        assert!(ends_in_run(".", ">"));
        assert!(!ends_in_run("", ""));
    }

    #[test]
    fn test_run_length_counts_the_leading_matches() {
        // Given / When / Then
        assert_eq!(run_length("ab c", is_uri_char), 2);
        assert_eq!(run_length("ab", is_uri_char), 2);
    }
}
