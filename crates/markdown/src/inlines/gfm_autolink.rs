//! The autolinks of GitHub (the plugin `gfm_autolink` of mdit-py-plugins):
//! `www.example.org`, `https://example.org`, `mailto:` and `xmpp:` addresses, and
//! `me@example.org`.
//!
//! All that is not a space belongs to an address of the web, but for the
//! punctuation at its end. The plugin reads none within a link, which it knows
//! as it finds the end of the brackets first. Here an address within brackets
//! that are still open ends before the next bracket, and
//! [`without_links_in_links`](super::linkify::without_links_in_links) takes it
//! back if they make a link.

use super::state::{State, TokenKind};
use crate::characters::{is_strict_punctuation, is_stripped_by_python};
use crate::inline_tree::AutolinkKind;

/// Reads the address that starts with the `w` at `state.at`, and tells whether
/// there is one.
pub(super) fn read_www(state: &mut State) -> bool {
    let Some(name) = state
        .rest()
        .strip_prefix("www.")
        .filter(|_| may_start(state, 0))
    else {
        return false;
    };
    // Each `www.` within the name of a host has the same end, and what makes
    // that no host does so for all.
    if state.at < state.no_www_before {
        return false;
    }
    let host = Host::at(name);
    let host_end = "www.".len() + host.length;
    if host.periods == 0 || !host.is_valid(name) {
        state.no_www_before = state.at + host_end;
        return false;
    }
    let length = web_address_length(state.rest(), host_end, !state.openers.is_empty());
    state.push(length, TokenKind::Address(AutolinkKind::Host));
    true
}

/// Reads the address whose scheme ends with the `:` at `state.at`, and tells
/// whether there is one.
pub(super) fn read_with_scheme(state: &mut State) -> bool {
    let before = state.text_before();
    let schemes = ["https", "http", "mailto", "xmpp"];
    let Some(scheme) = schemes.into_iter().find(|scheme| before.ends_with(scheme)) else {
        return false;
    };
    if !may_start(state, scheme.len()) {
        return false;
    }
    let text = &state.source[state.at - scheme.len()..];
    let after = scheme.len() + 1;
    let length = if scheme.starts_with("http") {
        text[after..].strip_prefix("//").and_then(|rest| {
            let host = Host::at(rest);
            let host_end = after + 2 + host.length;
            // One without a name counts, as long as anything follows.
            let is_host = host.is_valid(rest) && !rest.is_empty();
            is_host.then(|| web_address_length(text, host_end, !state.openers.is_empty()))
        })
    } else {
        email_length(&text[after..], scheme == "xmpp").map(|length| after + length)
    };
    let Some(length) = length else {
        return false;
    };
    state.take_back(scheme.len());
    state.push(length, TokenKind::Address(AutolinkKind::Url));
    true
}

/// Reads the email address around the `@` at `state.at`, and tells whether there
/// is one.
pub(super) fn read_email(state: &mut State) -> bool {
    let before = state.text_before();
    let name = before
        .bytes()
        .rev()
        .take_while(|&byte| is_in_name(byte))
        .count();
    if name == 0 || !may_start(state, name) {
        return false;
    }
    let domain = &state.rest()[1..];
    let length = domain_length(domain, false);
    let is_domain = length.is_some_and(|length| {
        domain[..length].ends_with(|last: char| last.is_ascii_alphanumeric())
    });
    let Some(length) = length.filter(|_| is_domain) else {
        return false;
    };
    state.take_back(name);
    state.push(name + 1 + length, TokenKind::Address(AutolinkKind::Email));
    true
}

/// Whether an address may start `length` bytes before `state.at`, where no tag
/// `<a>` is open.
fn may_start(state: &State, length: usize) -> bool {
    if state.open_anchors > 0 {
        return false;
    }
    let before = state.source[..state.at - length].chars().next_back();
    before.is_none_or(|before| " \t\r\n*_~(".contains(before))
}

/// What stands where the name of a host is expected.
struct Host {
    length: usize,
    periods: usize,
    /// Whether one of the last two labels has a `_`.
    has_underscore: bool,
}

impl Host {
    /// The one at the start of `text`, which may be empty.
    fn at(text: &str) -> Self {
        let (mut periods, mut before_last, mut in_last) = (0, false, false);
        let mut length = text.len();
        for (at, character) in text.char_indices() {
            match character {
                '_' => in_last = true,
                '.' => {
                    before_last = std::mem::take(&mut in_last);
                    periods += 1;
                }
                '-' => {}
                _ if is_in_label(character) => {}
                _ => {
                    length = at;
                    break;
                }
            }
        }
        Self {
            length,
            periods,
            has_underscore: before_last || in_last,
        }
    }

    /// Whether it can be a host at the start of `text`. As on GitHub, underscores
    /// do no harm in the many labels of one that ends the text.
    fn is_valid(&self, text: &str) -> bool {
        !self.has_underscore || self.length == text.len() && self.periods > 10
    }
}

/// Whether `character` may be in a label of a host, beside `-` and `_`.
fn is_in_label(character: char) -> bool {
    !is_stripped_by_python(character) && !is_strict_punctuation(character)
}

/// The length of the address at the start of `text` whose host ends at
/// `host_end`. It ends before a bracket if it stands `in_brackets`.
fn web_address_length(text: &str, host_end: usize, in_brackets: bool) -> usize {
    let is_end = |character: char| match character {
        '[' | ']' => in_brackets,
        _ => matches!(character, ' ' | '\t' | '\r' | '\n' | '\0' | '\x0b' | '\x0c'),
    };
    let length = text[host_end..].find(is_end);
    let end = length.map_or(text.len(), |length| host_end + length);
    // For GitHub the name of a host may have a `<` in it, but not the address.
    let end = text[..end].find('<').unwrap_or(end);
    without_punctuation(&text[..end]).len()
}

/// `address` without what belongs to the sentence around it: punctuation, an
/// entity, and closing parentheses that nothing in it opens (`_autolink_delim`).
fn without_punctuation(address: &str) -> &str {
    let count = |character| address.bytes().filter(|&byte| byte == character).count();
    let unopened = count(b')').saturating_sub(count(b'('));
    let mut unopened = 0..unopened;
    let mut kept = address;
    while let Some(last) = kept.chars().next_back() {
        let shorter = &kept[..kept.len() - last.len_utf8()];
        kept = match last {
            '?' | '!' | '.' | ',' | ':' | '*' | '_' | '~' | '\'' | '"' | '[' | ']' => shorter,
            ';' => {
                let before = shorter.trim_end_matches(char::is_alphabetic);
                let entity = before.strip_suffix('&').filter(|_| before != shorter);
                entity.unwrap_or(shorter)
            }
            ')' if unopened.next().is_some() => shorter,
            _ => break,
        };
    }
    kept
}

/// Whether `byte` may be in the name before the `@` of an email address.
const fn is_in_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-' | b'_')
}

/// The length of the email address at the start of `text` (`match_any_email`).
/// One of XMPP may have a resource: `me@example.org/phone`.
fn email_length(text: &str, is_xmpp: bool) -> Option<usize> {
    let name = text.bytes().position(|byte| !is_in_name(byte))?;
    let domain = text[name..].strip_prefix('@').filter(|_| name > 0)?;
    let length = domain_length(domain, is_xmpp)?;
    let is_domain = domain[..length].ends_with(|last: char| last.is_ascii_alphabetic());
    is_domain.then_some(name + 1 + length)
}

/// The length of the domain at the start of `text`, which has a period in it.
fn domain_length(text: &str, is_xmpp: bool) -> Option<usize> {
    let bytes = text.as_bytes();
    let (mut periods, mut slashes) = (0, 0);
    let mut length = 0;
    while let Some(&byte) = bytes.get(length) {
        let is_followed = || bytes.get(length + 1).is_some_and(u8::is_ascii_alphanumeric);
        match byte {
            b'@' if !is_xmpp => return None,
            b'.' if is_followed() => periods += 1,
            b'/' if is_xmpp && slashes == 0 => slashes += 1,
            b'@' | b'-' | b'_' => {}
            _ if byte.is_ascii_alphanumeric() => {}
            _ => break,
        }
        length += 1;
    }
    (periods > 0).then_some(length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inlines::test_support::read_with;
    use crate::{Feature, Syntax};

    fn read(source: &str) -> String {
        let features = [Feature::GfmWww, Feature::GfmProtocol, Feature::GfmEmail];
        read_with(
            source,
            features.into_iter().fold(Syntax::MYST, Syntax::with),
        )
    }

    #[test]
    fn test_read_www_takes_a_host_and_its_path() {
        for (source, outline) in [
            (
                "www.a.b, *www.a.b*",
                "{auto http://www.a.b}, {em {auto http://www.a.b}}",
            ),
            ("www.a.b/`c`d e", "{auto http://www.a.b/`c`d} e"),
            ("(www.a.b/(c))", "({auto http://www.a.b/(c)})"),
            (
                "www.a awww.a.b -www.a.b www.a.b_c",
                "www.a awww.a.b -www.a.b www.a.b_c",
            ),
            ("www.a_www.b", "www.a_www.b"),
            (
                "[www.a.b (www.a.b/c] www.c.d",
                "[www.a.b ({auto http://www.a.b/c}] {auto http://www.c.d}",
            ),
            ("[ www.a.b/[x]](c)", "{link  www.a.b/[x]|c}"),
            ("![ www.a.b](c)", "{image  {auto http://www.a.b}|c}"),
        ] {
            // Given / When / Then
            assert_eq!(read(source), outline, "{source}");
        }
    }

    #[test]
    fn test_read_with_scheme_takes_what_starts_a_word() {
        for (source, outline) in [
            (
                "http://a https://b_.c.d",
                "{auto http://a} {auto https://b_.c.d}",
            ),
            (
                "mailto:a@b.c. xmpp:a@b.c/d",
                "{auto mailto:a@b.c}. {auto xmpp:a@b.c/d}",
            ),
            ("[ http://a](b) ahttp://a", "{link  http://a|b} ahttp://a"),
            ("http://a_b ftp://a.b http:", "http://a_b ftp://a.b http:"),
            (r"\http://a HTTP://a", r"\http://a HTTP://a"),
            ("http://a<b>", "{auto http://a}{html <b>}"),
            (
                "<a>www.a.b a@b.c</a>www.a.b",
                "{html <a>}www.a.b a@b.c{html </a>}www.a.b",
            ),
            (
                "<a> www.a.b</a> www.a.b",
                "{html <a>} www.a.b{html </a>} {auto http://www.a.b}",
            ),
        ] {
            // Given / When / Then
            assert_eq!(read(source), outline, "{source}");
        }
    }

    #[test]
    fn test_read_email_takes_the_name_back() {
        for (source, outline) in [
            ("a a.b+c@d.e.", "a {auto mailto:a.b+c@d.e}."),
            ("(a@b-c.d/e)", "({auto mailto:a@b-c.d}/e)"),
            ("a@b a@b.c@d @b.c é@b.c", "a@b a@b.c@d @b.c é@b.c"),
            ("a_b@c.d_", "a_b@c.d_"),
        ] {
            // Given / When / Then
            assert_eq!(read(source), outline, "{source}");
        }
    }

    #[test]
    fn test_may_start_looks_at_the_character_before() {
        // Given
        let definitions = crate::LinkDefinitions::default();
        let mut state = State::new("(aéb", &definitions, &crate::Options::myst(1));
        state.push_text(2);

        // When / Then
        assert!(may_start(&state, 1) && may_start(&state, 2));
        assert!(!may_start(&state, 0));
    }

    #[test]
    fn test_host_counts_its_labels() {
        // Given
        let read = |text| {
            let host = Host::at(text);
            (host.length, host.periods, host.has_underscore)
        };

        // When / Then
        assert_eq!(read("a.é-b/c"), (6, 1, false));
        assert_eq!(read("a_.b.c"), (6, 2, false));
        assert_eq!(read("a_.b"), (4, 1, true));
        assert_eq!(read(" "), (0, 0, false));
        let long = "a_.".repeat(11);
        assert!(Host::at(&long).is_valid(&long));
        assert!(!Host::at("a_.b").is_valid("a_.b"));
        assert!(is_in_label('$') && !is_in_label('/') && !is_in_label('\u{a0}'));
    }

    #[test]
    fn test_web_address_length_ends_at_a_space_or_bracket() {
        assert_eq!(web_address_length("a/b c", 1, false), 3);
        assert_eq!(web_address_length("a/b<c", 1, false), 3);
        assert_eq!(web_address_length("a/]b", 1, false), 4);
        assert_eq!(web_address_length("a/b[c]", 1, true), 3);
        assert_eq!(web_address_length("a/b[c]d", 1, false), 7);
    }

    #[test]
    fn test_without_punctuation_leaves_what_is_in_the_address() {
        for (address, kept) in [
            ("a?!.,:*_~'\"[]", "a"),
            ("a/(b))).", "a/(b)"),
            ("a&b;", "a"),
            ("a&;", "a&"),
            ("ab;", "ab"),
            ("a?b", "a?b"),
            ("a)", "a"),
        ] {
            assert_eq!(without_punctuation(address), kept);
        }
    }

    #[test]
    fn test_email_length_ends_with_a_letter() {
        assert_eq!(email_length("a@b.c d", false), Some(5));
        assert_eq!(email_length("a@b.1", false), None);
        assert_eq!(email_length("@b.c", false), None);
        assert_eq!(email_length("a@b.c/d@e/f", true), Some(9));
        assert!(is_in_name(b'+') && !is_in_name(b'@'));
    }

    #[test]
    fn test_domain_length_needs_a_period_within() {
        assert_eq!(domain_length("a-b.c_.", false), Some(6));
        assert_eq!(domain_length("a.", false), None);
        assert_eq!(domain_length("a.b@", false), None);
        assert_eq!(domain_length("a.b@", true), Some(4));
    }
}
