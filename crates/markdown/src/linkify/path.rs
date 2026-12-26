//! What follows a host: the path, query and fragment.

use super::{is_letter, is_separator, is_space_or_control};

/// The most characters between two brackets.
const LONGEST_IN_BRACKETS: usize = 1000;

/// The most characters between two quotes.
const LONGEST_IN_QUOTES: usize = 100;

/// The end of the path behind the host that ends at `at`, or `at` where none
/// starts (`src_path`).
pub(super) fn end(text: &str, at: usize) -> usize {
    if !text[at..].starts_with(['/', '?', '#']) {
        return at;
    }
    let mut end = at + 1;
    while let Some(length) = piece(&text[end..]) {
        end += length;
    }
    // A `/` ends an address by itself, `?` and `#` do not.
    if end == at + 1 && !text[at..].starts_with('/') {
        at
    } else {
        end
    }
}

/// The length of what goes on with a path at the start of `rest`, if anything
/// does. Punctuation belongs to it only when more of it follows.
fn piece(rest: &str) -> Option<usize> {
    let first = rest.chars().next()?;
    let run = || rest.len() - rest.trim_start_matches(first).len();
    let goes_on_after = |length: usize| {
        let next = rest[length..].chars().next();
        next.is_some_and(|it| !is_space_or_control(it))
    };
    match first {
        '[' => enclosed(rest, ']', LONGEST_IN_BRACKETS),
        '(' => enclosed(rest, ')', LONGEST_IN_BRACKETS),
        '{' => enclosed(rest, '}', LONGEST_IN_BRACKETS),
        '"' => enclosed(rest, '"', LONGEST_IN_QUOTES).filter(|&length| length > 2),
        '\'' => {
            let quoted = enclosed(rest, '\'', LONGEST_IN_QUOTES).filter(|&length| length > 2);
            let is_apostrophe = || {
                let next = rest[1..].chars().next();
                next.is_some_and(|it| it == '-' || is_letter(it))
            };
            quoted.or_else(|| is_apostrophe().then_some(1))
        }
        '.' if run() > 1 => {
            let next = *rest.as_bytes().get(run())?;
            (next.is_ascii_alphanumeric() || b"%/&".contains(&next)).then_some(run() + 1)
        }
        '.' | ',' | ';' => goes_on_after(1).then_some(1),
        '!' => goes_on_after(run()).then(run),
        '?' => (run() == 1 && goes_on_after(1)).then_some(1),
        '-' => Some(run()),
        ']' | ')' | '}' => None,
        _ if is_separator(first) || is_space_or_control(first) => None,
        _ => Some(first.len_utf8()),
    }
}

/// The length of what `rest` starts with up to `close`, with at most `most`
/// characters and no space between.
fn enclosed(rest: &str, close: char, most: usize) -> Option<usize> {
    let mut inside = rest.char_indices().skip(1).take(most + 1);
    let (length, end) = inside.find(|&(_, it)| it == close || is_space_or_control(it))?;
    (end == close).then_some(length + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_end_leaves_out_what_ends_a_sentence() {
        for (text, path) in [
            ("/", "/"),
            ("?", ""),
            ("# a", ""),
            ("a", ""),
            ("/é?b=c#d e", "/é?b=c#d"),
            ("/a.", "/a"),
            ("/a.b, c", "/a.b"),
            ("/a,;b;", "/a,;b"),
            ("/a...b...", "/a...b"),
            ("/a..-", "/a"),
            ("/a!!!b!!", "/a!!!b"),
            ("/a?b??c", "/a?b"),
            ("/a--", "/a--"),
            ("/(a)[b]{c})", "/(a)[b]{c}"),
            ("/(a b)", "/"),
            ("/\"a\"\"\"", "/\"a\""),
            ("/'a b'", "/'a"),
            ("/a'", "/a"),
            ("/a'-", "/a'-"),
            ("/a>b", "/a"),
            ("/*a*", "/*a*"),
        ] {
            assert_eq!(&text[..end(text, 0)], path, "{text}");
        }
    }

    #[test]
    fn test_piece_takes_one_at_a_time() {
        assert_eq!((piece("éa"), piece("--a")), (Some(2), Some(2)));
        assert_eq!((piece(""), piece(" ")), (None, None));
    }

    #[test]
    fn test_enclosed_ends_at_a_space_or_the_limit() {
        assert_eq!(enclosed("(éa)b", ')', 2), Some(5));
        assert_eq!(enclosed("(abc)", ')', 2), None);
        assert_eq!(enclosed("(a b)", ')', 9), None);
        assert_eq!(enclosed("()", ')', 0), Some(2));
        assert_eq!(enclosed("(a", ')', 9), None);
    }
}
