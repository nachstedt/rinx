use super::*;

/// The addresses in `text`, one after another.
fn addresses(text: &str, with_hosts: bool) -> Vec<(&str, Form)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(Found { range, form }) = find(text, at, with_hosts) {
        at = range.end;
        found.push((&text[range], form));
    }
    found
}

/// The lines of `file` that are not empty, without its comments.
fn lines(file: &str) -> impl Iterator<Item = &str> {
    let lines = file.lines().map(|line| {
        let comment = if line.starts_with('%') {
            Some(0)
        } else {
            line.find(" % ")
        };
        let text = &line[..comment.unwrap_or(line.len())];
        text.trim_end()
    });
    lines.filter(|line| !line.is_empty())
}

/// The texts of `links.txt` with an IP address and no scheme, which MyST-Parser
/// leaves alone, though linkify-it-py can link them.
const IP_ADDRESSES: [&str; 2] = ["4.4.4.4", "192.168.1.1/abc"];

#[test]
fn test_the_links_of_linkify_it_are_found() {
    // Given — a text and the first address in it, line by line
    let lines: Vec<_> = lines(include_str!("../../tests/linkify/links.txt")).collect();
    let mut at = 0;
    let mut compared = 0;

    while let Some(text) = lines.get(at) {
        // When
        let found = addresses(text, true);
        let first = found.first().map(|(address, _)| *address);

        // Then — an address alone is not repeated
        let expected = lines.get(at + 1).copied();
        let is_pair = expected.is_some_and(|it| text.contains(it) && it != *text);
        let expected = if is_pair { expected } else { Some(*text) };
        let expected = expected.filter(|it| !IP_ADDRESSES.contains(it));
        assert_eq!(first, expected, "{text}");
        at += if is_pair { 2 } else { 1 };
        compared += 1;
    }
    assert_eq!(compared, 123);
}

#[test]
fn test_what_linkify_it_leaves_alone_is_no_link() {
    for text in lines(include_str!("../../tests/linkify/not_links.txt")) {
        // Given / When / Then
        assert_eq!(addresses(text, true), [], "{text}");
    }
}

#[test]
fn test_find_takes_the_first_and_longest_address() {
    for (text, expected) in [
        (
            "a.de b.de",
            vec![("a.de", Form::Host), ("b.de", Form::Host)],
        ),
        ("http://a.de/b", vec![("http://a.de/b", Form::Whole)]),
        ("mailto:a@b.de", vec![("mailto:a@b.de", Form::Whole)]),
        ("a@b.de", vec![("a@b.de", Form::Email)]),
        ("a.de@b.de/c", vec![("a.de@b.de", Form::Email)]),
        ("ftp:http://a", vec![]),
        ("a b", vec![]),
    ] {
        // Given / When / Then
        assert_eq!(addresses(text, true), expected, "{text}");
    }
    assert_eq!(addresses("a.de a@b.de", false), [("a@b.de", Form::Email)]);
    assert_eq!(find("a.de b.de", 1, true).map(|it| it.range), Some(5..9));
}

#[test]
fn test_web_address_end_needs_a_scheme_of_the_web() {
    // Given / When / Then
    assert_eq!(web_address_end("HTTPS://a/b c"), Some(11));
    for text in ["//a.de", "mailto:a@b", "http:a", "xhttp://a", ""] {
        assert_eq!(web_address_end(text), None, "{text}");
    }
}

#[test]
fn test_scheme_is_read_in_any_case() {
    // Given / When / Then
    assert_eq!(Scheme::at("é Ftp:", 3), Some((Scheme::Web, 7)));
    assert_eq!(Scheme::at("//a", 0), Some((Scheme::OfPage, 2)));
    assert_eq!(Scheme::at("mailto:é", 0), Some((Scheme::Mail, 7)));
    assert_eq!(Scheme::at("mailté", 0), None);
}

#[test]
fn test_end_of_address_depends_on_the_scheme() {
    // Given
    let end = |scheme: Scheme, text: &str, at| scheme.end_of_address(text, at);

    // When / Then
    assert_eq!(end(Scheme::Web, "http://a/b", 5), Some(10));
    assert_eq!(end(Scheme::Web, "http:a.de", 5), None);
    assert_eq!(end(Scheme::OfPage, "//a.b/c", 2), Some(7));
    assert_eq!(end(Scheme::OfPage, "://a.b/c", 3), None);
    assert_eq!(end(Scheme::OfPage, "//a", 2), None);
    assert_eq!(end(Scheme::Mail, "mailto:a@b/c", 7), Some(10));
}

#[test]
fn test_behind_user_reads_the_host_behind_the_at_sign() {
    // Given
    let read = |text: &str| behind_user(text, 0, host::end_with_port);
    let longest = "a".repeat(LONGEST_USER) + "@b";
    let longer = "a".repeat(LONGEST_USER + 1) + "@b";

    // When / Then
    assert_eq!(read("a:b@c/"), Some(5));
    assert_eq!(read("a@-"), Some(1), "without what stands behind it");
    assert_eq!(read(&longest), Some(LONGEST_USER + 2));
    assert_eq!(read(&longer), Some(LONGEST_USER + 1));
}

#[test]
fn test_host_and_email_end_look_at_what_stands_before() {
    // Given / When / Then
    assert_eq!(host_end("a.de/b", 0, Some('=')), Some(6));
    assert_eq!(host_end("a.de/b", 0, Some('-')), None);
    assert_eq!(host_end("$a.de", 0, None), None);
    assert_eq!(email_end("a@b.de/c", 0, Some('"')), Some(6));
    assert_eq!(email_end("a@b.de", 0, Some('=')), None);
}

#[test]
fn test_email_name_end_is_behind_the_at_sign() {
    // Given
    let longest = "a".repeat(LONGEST_EMAIL_NAME) + "@";
    let longer = "a".repeat(LONGEST_EMAIL_NAME + 1) + "@";

    // When / Then
    assert_eq!(email_name_end("a\"b.c@d", 0), Some(6));
    assert_eq!(email_name_end(&longest, 0), Some(LONGEST_EMAIL_NAME + 1));
    for text in ["\"a@b", "@b", "a", "a b@c", &longer] {
        assert_eq!(email_name_end(text, 0), None, "{text}");
    }
}

#[test]
fn test_each_kind_of_address_has_its_characters_before_it() {
    // Given
    let all = "a_-.:/\\@\"(>$ é";
    let those = |is_one: fn(char) -> bool| all.chars().filter(|&it| is_one(it)).collect::<String>();

    // When / Then
    assert_eq!(those(may_precede_scheme), "-.:/\\@\"(> ");
    assert_eq!(those(may_precede_email), "\"(> ");
    assert_eq!(those(may_precede_host), "\"(>$ ");
    assert_eq!(those(is_sign_before_host), ">$");
    assert_eq!(those(is_separator), ">");
    assert_eq!(those(is_boundary), "_-.:/\\@\"( ");
    assert_eq!(those(is_letter), "a$é");
    assert_eq!(those(is_space_or_control), " ");
    assert!(
        ['\u{3000}', '\u{2028}', '\u{85}', '\n']
            .into_iter()
            .all(is_space_or_control)
    );
}
