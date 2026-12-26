//! Addresses between angle brackets.

use super::state::{State, TokenKind};
use crate::inline_tree::AutolinkKind;
use crate::link_syntax::{is_allowed_destination, trimmed_destination};

/// Reads the address in angle brackets at `state.at`, and tells whether there
/// is one.
pub(super) fn read(state: &mut State) -> bool {
    let Some(address) = address_at_start(state.rest()) else {
        return false;
    };
    let Some(kind) = kind_of(address) else {
        return false;
    };
    let length = address.len() + 2;
    if kind == AutolinkKind::Url && !is_allowed_destination(trimmed_destination(address)) {
        state.refuse(state.at..state.at + length);
        return false;
    }
    state.push(length, TokenKind::Autolink(kind));
    true
}

/// What stands between the `<` that `text` starts with and the next `>`,
/// unless there is another `<` before that.
fn address_at_start(text: &str) -> Option<&str> {
    let after = text.strip_prefix('<')?;
    let end = after.find(['<', '>'])?;
    after[end..].starts_with('>').then(|| &after[..end])
}

/// What `address` leads to, if it is an address.
fn kind_of(address: &str) -> Option<AutolinkKind> {
    if is_url(address) {
        Some(AutolinkKind::Url)
    } else {
        is_email(address).then_some(AutolinkKind::Email)
    }
}

/// Whether `address` has a scheme of 2 to 32 characters and neither spaces nor
/// control characters (`AUTOLINK_RE`).
fn is_url(address: &str) -> bool {
    let Some((scheme, rest)) = address.split_once(':') else {
        return false;
    };
    (2..=32).contains(&scheme.len())
        && scheme.starts_with(|first: char| first.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+.-".contains(&byte))
        && !rest.bytes().any(|byte| byte <= b' ')
}

/// Whether `address` is an email address (`EMAIL_RE`, the one of HTML's
/// `<input type="email">`).
fn is_email(address: &str) -> bool {
    let Some((name, domain)) = address.split_once('@') else {
        return false;
    };
    let is_in_name =
        |byte: u8| byte.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&byte);
    !name.is_empty() && name.bytes().all(is_in_name) && domain.split('.').all(is_domain_label)
}

/// Whether `label` may stand between two periods of a domain: 1 to 63 letters,
/// digits and hyphens, the first and last of which is no hyphen.
fn is_domain_label(label: &str) -> bool {
    (1..=63).contains(&label.len())
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        && !label.starts_with('-')
        && !label.ends_with('-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;
    use crate::definitions::LinkDefinitions;
    use crate::inlines::test_support::read as outline;

    #[test]
    fn test_read_takes_urls_and_email_addresses() {
        // Given / When / Then
        assert_eq!(outline("<ab:c*d*>"), "{auto ab:c*d*}");
        assert_eq!(outline("<a@b.c>"), "{auto mailto:a@b.c}");
        assert_eq!(outline("<ab:c d>"), "<ab:c d>");
        assert_eq!(outline("<ab:c"), "<ab:c");
    }

    #[test]
    fn test_read_notes_a_refused_url() {
        // Given
        let definitions = LinkDefinitions::default();
        let mut state = State::new("é<JavaScript:a>", &definitions, &Options::myst(1));
        state.push_text(2);

        // When
        let is_read = read(&mut state);

        // Then
        assert_eq!((is_read, state.at), (false, 2));
        assert_eq!(state.refused.first(), Some(&(2..16)));
    }

    #[test]
    fn test_address_at_start_ends_at_the_first_bracket() {
        // Given / When / Then
        assert_eq!(address_at_start("<a>b>"), Some("a"));
        assert_eq!(address_at_start("<a<b>"), None);
        assert_eq!(address_at_start("<a"), None);
    }

    #[test]
    fn test_kind_of_tells_urls_from_email_addresses() {
        // Given / When / Then
        assert_eq!(kind_of("http://a"), Some(AutolinkKind::Url));
        assert_eq!(kind_of("a@b"), Some(AutolinkKind::Email));
        assert_eq!(kind_of("b"), None);
    }

    #[test]
    fn test_is_url_needs_a_scheme() {
        // Given
        let longest = "a".repeat(32) + ":";
        let longer = "a".repeat(33) + ":";

        // When / Then
        assert!(["ab:", "a+.-1:é\u{a0}", &longest].into_iter().all(is_url));
        let other = ["a:b", "1a:b", "ab", "a_b:c", "ab:c\n", "ab: c", &longer];
        assert!(!other.into_iter().any(is_url));
    }

    #[test]
    fn test_is_email_needs_a_name_and_a_domain() {
        // Given / When / Then
        assert!(["a@b", "a.b+c@d-e.f"].into_iter().all(is_email));
        assert!(
            !["a", "@b", "a@", "é@b", "a@b@c", "a@b."]
                .into_iter()
                .any(is_email)
        );
    }

    #[test]
    fn test_is_domain_label_has_no_hyphen_at_its_ends() {
        // Given
        let longest = "a".repeat(63);
        let longer = "a".repeat(64);

        // When / Then
        assert!(["a", "a-b", &longest].into_iter().all(is_domain_label));
        assert!(
            !["", "-a", "a-", "a_b", &longer]
                .into_iter()
                .any(is_domain_label)
        );
    }
}
