//! Reading the values several directives' options and arguments share.

/// Reads an option whose value is a percentage — `.. image::`'s `:scale:`
/// and a diagram's alike.
///
/// docutils' `directives.percentage` strips one trailing `%` and then demands
/// a non-negative integer, so `50` and `50%` are the same option and `-50` is
/// no option at all. Shared because two directives agreeing on one ambiguity
/// should not each own a copy of the answer.
pub(in crate::directives) fn parse_percentage(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    let number = trimmed.strip_suffix('%').unwrap_or(trimmed).trim();
    number.parse::<u32>().ok()
}

/// A URI argument as docutils' `directives.uri` reads it: every unescaped
/// whitespace character removed — an argument wrapped onto the next line is
/// still one address — and an escaped one (`my\ logo.png`) kept as a single
/// space, with every other backslash escape resolved.
pub(in crate::directives) fn uri_argument(argument: &str) -> String {
    let mut parts = vec![String::new()];
    let mut chars = argument.chars().peekable();
    while let Some(character) = chars.next() {
        let current = parts.last_mut().expect("parts is never empty");
        if character == '\\' {
            match chars.next() {
                Some(escaped) if escaped.is_whitespace() => parts.push(String::new()),
                Some(escaped) => current.push(escaped),
                None => current.push(character),
            }
        } else if !character.is_whitespace() {
            current.push(character);
        }
    }
    parts.join(" ")
}

/// The names of every value of an enum, for an [`OptionValue::Choice`]
/// computed from the enum its parser reads the value into.
///
/// [`OptionValue::Choice`]: crate::directives::spec::OptionValue::Choice
pub(in crate::directives) fn choice_names<T: Copy>(
    values: &[T],
    name_of: fn(T) -> &'static str,
) -> Vec<&'static str> {
    values.iter().map(|value| name_of(*value)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_choice_names_lists_every_value_by_its_name() {
        // Given / When / Then
        assert_eq!(
            choice_names(rinx_ast::Chevron::ALL, rinx_ast::Chevron::as_str),
            ["right-down", "down-up"]
        );
    }

    #[test]
    fn test_uri_argument_drops_unescaped_whitespace() {
        // Given / When / Then — a wrapped address, and a stray space
        assert_eq!(
            uri_argument("https://example.com/a/\nlong/path"),
            "https://example.com/a/long/path"
        );
        assert_eq!(uri_argument("my logo.png"), "mylogo.png");
    }

    #[test]
    fn test_uri_argument_keeps_an_escaped_space() {
        // Given / When / Then
        assert_eq!(uri_argument("my\\ logo.png"), "my logo.png");
        assert_eq!(uri_argument("a\\_b"), "a_b");
    }

    #[test]
    fn test_parse_percentage_reads_a_bare_integer() {
        // Given / When / Then
        assert_eq!(parse_percentage("50"), Some(50));
    }

    #[test]
    fn test_parse_percentage_strips_one_trailing_percent_sign() {
        // Given — docutils' `directives.percentage` accepts both spellings of
        // the same option
        assert_eq!(parse_percentage("50%"), parse_percentage("50"));
    }

    #[test]
    fn test_parse_percentage_ignores_surrounding_whitespace() {
        // Given / When / Then
        assert_eq!(parse_percentage("  75 % "), Some(75));
    }

    #[test]
    fn test_parse_percentage_accepts_zero() {
        // Given — zero is a real percentage, unlike a depth limit's zero
        assert_eq!(parse_percentage("0"), Some(0));
    }

    #[test]
    fn test_parse_percentage_refuses_a_negative_number() {
        // Given — docutils demands a non-negative integer
        assert_eq!(parse_percentage("-50"), None);
    }

    #[test]
    fn test_parse_percentage_refuses_a_fraction() {
        // Given / When / Then
        assert_eq!(parse_percentage("50.5"), None);
    }

    #[test]
    fn test_parse_percentage_refuses_text() {
        // Given / When / Then
        assert_eq!(parse_percentage("half"), None);
        assert_eq!(parse_percentage(""), None);
        assert_eq!(parse_percentage("%"), None);
    }
}
