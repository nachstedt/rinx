//! Addresses written in a text without any markup.
//!
//! A port of linkify-it-py 2.2 as markdown-it uses it: its schemes, its
//! domains by name, and no IP address without a scheme. It is a set of regular
//! expressions with lookaheads, which the `regex` crate does not have. They
//! never need to go back, so each is written out here as a reader that goes
//! forward: [`host`] for the names of hosts, [`path`] for what follows them.
//!
//! linkify-it-py makes a list of all addresses with a scheme, one of email
//! addresses and one of hosts, and merges them. Here every place where one may
//! start is asked for all three, which finds the same first and longest one.
//! The outcome differs only for schemes right behind each other
//! (`ftp:http://ftp:http://a`) and an encoded ending with a hyphen behind it.
//! Left out is its limit of 10000 characters, since no text is read twice.

mod host;
mod path;

use std::ops::Range;

use unicode_general_category::{GeneralCategory, get_general_category};

use crate::characters::is_strict_punctuation;

/// An address found in a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    /// Its bytes in the text.
    pub(crate) range: Range<usize>,
    pub(crate) form: Form,
}

/// How an address is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// With its scheme, or with the `//` behind it.
    Whole,
    /// An email address without `mailto:`.
    Email,
    /// Without `http://`.
    Host,
}

/// The first address of `text` that starts at `from` or behind it.
/// `with_hosts` is whether one may do without a scheme (`fuzzy_link`).
pub(crate) fn find(text: &str, from: usize, with_hosts: bool) -> Option<Found> {
    if !text[from..].contains(['@', '.', ':', '/']) {
        return None;
    }
    let mut before = text[..from].chars().next_back();
    // A scheme needs a character before it that is no part of another scheme.
    let mut last_scheme = 0;
    text[from..].char_indices().find_map(|(at, character)| {
        let start = from + at;
        let before = before.replace(character);
        let may_have_scheme = before.is_none_or(may_precede_scheme);
        let scheme = may_have_scheme.then(|| Scheme::at(text, start)).flatten();
        let scheme = scheme.filter(|_| start == 0 || start > last_scheme);
        let whole = scheme.and_then(|(scheme, end)| {
            last_scheme = end;
            scheme.end_of_address(text, end)
        });
        let ends = [
            (whole, Form::Whole),
            (email_end(text, start, before), Form::Email),
            (
                host_end(text, start, before).filter(|_| with_hosts),
                Form::Host,
            ),
        ];
        let ends = ends
            .into_iter()
            .filter_map(|(end, form)| Some((end?, form)));
        // The first of the longest.
        let (end, form) = ends.reduce(|first, next| if next.0 > first.0 { next } else { first })?;
        let range = start..end;
        Some(Found { range, form })
    })
}

/// The end of the address with a scheme of the web at the start of `text`, if
/// there is one.
pub(crate) fn web_address_end(text: &str) -> Option<usize> {
    let (scheme, end) = Scheme::at(text, 0)?;
    let is_web = scheme == Scheme::Web && text[end..].starts_with("//");
    is_web.then(|| scheme.end_of_address(text, end)).flatten()
}

/// What an address starts with that is written with its scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scheme {
    /// `http:`, `https:` or `ftp:`.
    Web,
    /// `//`, for the scheme of the page.
    OfPage,
    /// `mailto:`.
    Mail,
}

impl Scheme {
    /// The scheme at `start` of `text`, and where it ends.
    fn at(text: &str, start: usize) -> Option<(Self, usize)> {
        let known = [
            ("http:", Self::Web),
            ("https:", Self::Web),
            ("ftp:", Self::Web),
            ("//", Self::OfPage),
            ("mailto:", Self::Mail),
        ];
        let rest = &text.as_bytes()[start..];
        let is_there = |written: &str| {
            let found = rest.get(..written.len());
            found.is_some_and(|found| found.eq_ignore_ascii_case(written.as_bytes()))
        };
        let (written, scheme) = known.into_iter().find(|(written, _)| is_there(written))?;
        Some((scheme, start + written.len()))
    }

    /// The end of the address whose scheme ends at `at`.
    fn end_of_address(self, text: &str, at: usize) -> Option<usize> {
        let host_end = match self {
            Self::Mail => return host::strict_end(text, email_name_end(text, at)?),
            Self::OfPage if text[..at - 2].ends_with([':', '/']) => return None,
            Self::OfPage => behind_user(text, at, host::public_end)?,
            Self::Web if text[at..].starts_with("//") => {
                behind_user(text, at + 2, host::end_with_port)?
            }
            Self::Web => return None,
        };
        Some(path::end(text, host_end))
    }
}

/// The end of what `read` finds at `at` behind a name of a user, `user:word@`.
/// Without one that counts, what it finds at `at` itself.
fn behind_user(
    text: &str,
    at: usize,
    read: impl Fn(&str, usize) -> Option<usize>,
) -> Option<usize> {
    let is_in_user = |character| !is_space_or_control(character) && !"@/[]()".contains(character);
    let mut characters = text[at..].char_indices().take(LONGEST_USER + 1);
    let end = characters.find(|&(_, character)| !is_in_user(character));
    let host = end.filter(|&(length, end)| end == '@' && length > 0);
    let behind = host.and_then(|(length, _)| read(text, at + length + 1));
    behind.or_else(|| read(text, at))
}

/// The most characters of a user's name and password.
const LONGEST_USER: usize = 50;

/// The end of the address without a scheme at `start`, behind `before`.
fn host_end(text: &str, start: usize, before: Option<char>) -> Option<usize> {
    let may_start =
        before.is_none_or(may_precede_host) && !text[start..].starts_with(is_sign_before_host);
    let end = may_start.then(|| host::named_end(text, start)).flatten()?;
    Some(path::end(text, end))
}

/// The end of the email address at `start`, behind `before`, whose domain must
/// have a known ending or be an IP address.
fn email_end(text: &str, start: usize, before: Option<char>) -> Option<usize> {
    if !before.is_none_or(may_precede_email) {
        return None;
    }
    let at = email_name_end(text, start)?;
    host::named_or_ip_end(text, at)
}

/// The place behind the `@` of the email address at `start`.
fn email_name_end(text: &str, start: usize) -> Option<usize> {
    let bytes = &text.as_bytes()[start..];
    let is_in_name = |byte: &u8| byte.is_ascii_alphanumeric() || b"-;:&=+$,._\"".contains(byte);
    let mut name = bytes.iter().take(LONGEST_EMAIL_NAME + 1);
    let length = name.position(|byte| !is_in_name(byte))?;
    (length > 0 && bytes[0] != b'"' && bytes[length] == b'@').then_some(start + length + 1)
}

/// The most characters before the `@` of an email address.
const LONGEST_EMAIL_NAME: usize = 64;

/// Whether an address with a scheme may start behind `character`.
fn may_precede_scheme(character: char) -> bool {
    character != '_' && (is_separator(character) || is_boundary(character))
}

/// Whether an email address may start behind `character`.
fn may_precede_email(character: char) -> bool {
    matches!(character, '"' | '(') || is_separator(character) || is_space_or_control(character)
}

/// Whether an address without a scheme may start behind `character`.
fn may_precede_host(character: char) -> bool {
    !".:/\\-_@".contains(character) && (is_sign_before_host(character) || is_boundary(character))
}

/// Whether `character` may stand before a host, and starts none, though it is no
/// punctuation.
fn is_sign_before_host(character: char) -> bool {
    "$+<=>^`|｜".contains(character)
}

/// Whether `character` can be in no address at all (`TEXT_SEPARATORS`).
const fn is_separator(character: char) -> bool {
    matches!(character, '<' | '>' | '｜')
}

/// Whether `character` is a space, a control character or punctuation
/// (`SRC_ZPCC`). Symbols such as `$` are not.
fn is_boundary(character: char) -> bool {
    is_space_or_control(character) || is_strict_punctuation(character)
}

/// Whether `character` is a space or a control character (`SRC_ZCC`).
fn is_space_or_control(character: char) -> bool {
    use GeneralCategory as Category;
    if character.is_ascii() {
        return character == ' ' || character.is_ascii_control();
    }
    matches!(
        get_general_category(character),
        Category::SpaceSeparator
            | Category::LineSeparator
            | Category::ParagraphSeparator
            | Category::Control
    )
}

/// Whether `character` may be in the name of a host, beside the hyphen
/// (`SRC_PSEUDO_LETTER`).
fn is_letter(character: char) -> bool {
    !is_separator(character) && !is_boundary(character)
}

#[cfg(test)]
mod tests;
