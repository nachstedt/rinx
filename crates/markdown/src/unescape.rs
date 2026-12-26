//! Backslash escapes and HTML entities: in link destinations and titles
//! (markdown-it's `unescapeAll`), and one by one in text.

use html_escape::NAMED_ENTITIES;

/// `text` with every escaped punctuation character and every entity replaced
/// by the character it stands for. Anything else that starts like one stays.
#[must_use]
pub fn unescape_all(text: &str) -> String {
    let mut unescaped = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['\\', '&']) {
        unescaped.push_str(&rest[..at]);
        rest = &rest[at..];
        let length = match escaped_character(rest) {
            Some(character) => {
                unescaped.push(character);
                2
            }
            None => push_entity(rest, &mut unescaped).unwrap_or_else(|| {
                unescaped.push_str(&rest[..1]);
                1
            }),
        };
        rest = &rest[length..];
    }
    unescaped + rest
}

/// The punctuation character that `text` starts with a backslash before.
pub(crate) fn escaped_character(text: &str) -> Option<char> {
    text.strip_prefix('\\')?
        .chars()
        .next()
        .filter(char::is_ascii_punctuation)
}

/// Appends what the entity at the start of `text` stands for, and gives the
/// entity's length. `None` when there is none.
fn push_entity(text: &str, output: &mut String) -> Option<usize> {
    let name = entity_name(text)?;
    if let Some(number) = name.strip_prefix('#') {
        output.push(numbered_character(number)?);
    } else {
        output.push_str(named_characters(name)?);
    }
    Some(name.len() + 2)
}

/// The length of the entity that `text` starts with, and what it stands for:
/// markdown-it's `entity` rule. Unlike in a destination, a number may have only
/// 7 digits, or 6 hexadecimal ones, and U+FFFD stands for an invalid one.
pub(crate) fn text_entity(text: &str) -> Option<(usize, String)> {
    let name = entity_name(text)?;
    let characters = match name.strip_prefix('#') {
        Some(number) if is_text_number(number) => numbered_character(number)
            .unwrap_or(char::REPLACEMENT_CHARACTER)
            .to_string(),
        Some(_) => return None,
        None => named_characters(name)?.to_string(),
    };
    Some((name.len() + 2, characters))
}

/// Whether `number` is one of a [`text_entity`].
fn is_text_number(number: &str) -> bool {
    match number.strip_prefix(['x', 'X']) {
        Some(digits) => {
            (1..=6).contains(&digits.len()) && digits.bytes().all(|it| it.is_ascii_hexdigit())
        }
        None => (1..=7).contains(&number.len()) && number.bytes().all(|it| it.is_ascii_digit()),
    }
}

/// The name between `&` and `;` at the start of `text`: a letter or `#`, then
/// 1 to 31 letters and digits.
fn entity_name(text: &str) -> Option<&str> {
    const LONGEST: usize = 32;
    let after = text.strip_prefix('&')?;
    let first = after.bytes().next()?;
    let alphanumeric = after
        .bytes()
        .skip(1)
        .take(LONGEST)
        .take_while(u8::is_ascii_alphanumeric)
        .count();
    let length = 1 + alphanumeric;
    let is_name = (first == b'#' || first.is_ascii_alphabetic())
        && (2..=LONGEST).contains(&length)
        && after.as_bytes().get(length) == Some(&b';');
    is_name.then(|| &after[..length])
}

/// The characters HTML's entity `name` stands for.
fn named_characters(name: &str) -> Option<&'static str> {
    NAMED_ENTITIES
        .binary_search_by_key(&name.as_bytes(), |(known, _)| known)
        .ok()
        .map(|index| NAMED_ENTITIES[index].1)
}

/// The character with the decimal `number`, or a hexadecimal one after `x`,
/// of at most 8 digits.
fn numbered_character(number: &str) -> Option<char> {
    let (digits, radix) = match number.strip_prefix(['x', 'X']) {
        Some(digits) => (digits, 16),
        None => (number, 10),
    };
    if digits.len() > 8 {
        return None;
    }
    char::from_u32(u32::from_str_radix(digits, radix).ok()?).filter(|&found| is_valid(found))
}

/// Whether an entity may stand for `character`: not a control character, nor
/// one Unicode assigns to nothing (markdown-it's `isValidEntityCode`).
fn is_valid(character: char) -> bool {
    let code = u32::from(character);
    !matches!(code, 0..=8 | 0xb | 0xe..=0x1f | 0x7f..=0x9f | 0xfdd0..=0xfdef)
        && code & 0xfffe != 0xfffe
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unescape_all_replaces_escapes_and_entities() {
        // Given
        let text = r"a\*b\c &amp; &copy;&#65;&#x42; \&amp; \\";

        // When
        let unescaped = unescape_all(text);

        // Then
        assert_eq!(unescaped, "a*b\\c & ©AB &amp; \\");
    }

    #[test]
    fn test_unescape_all_keeps_what_is_no_entity() {
        // Given
        let text = "a & b &unknown; &amp &#0; &é; é\\é \\";

        // When
        let unescaped = unescape_all(text);

        // Then
        assert_eq!(unescaped, text);
    }

    #[test]
    fn test_escaped_character_is_punctuation_only() {
        // Given / When / Then
        assert_eq!(escaped_character(r"\~x"), Some('~'));
        assert_eq!(escaped_character(r"\a"), None);
        assert_eq!(escaped_character("*"), None);
    }

    #[test]
    fn test_push_entity_gives_the_length_with_its_delimiters() {
        // Given
        let mut output = String::new();

        // When
        let length = push_entity("&ngE; rest", &mut output);

        // Then
        assert_eq!(length, Some(5));
        assert_eq!(output, "\u{2267}\u{338}");
        assert_eq!(push_entity("&nope;", &mut output), None);
    }

    #[test]
    fn test_text_entity_replaces_an_invalid_number() {
        // Given
        let entity = |text| text_entity(text).map(|(length, found)| (&text[length..], found));

        // When / Then
        assert_eq!(entity("&amp;;"), Some((";", "&".to_string())));
        assert_eq!(entity("&#X41;a"), Some(("a", "A".to_string())));
        for invalid in ["&#0;", "&#xD800;", "&#9999999;", "&#xffffff;"] {
            assert_eq!(entity(invalid), Some(("", "\u{fffd}".to_string())));
        }
        for text in ["&nope;", "&#12345678;", "&#x1234567;", "&#x;", "&#a;", "&"] {
            assert_eq!(entity(text), None, "{text}");
        }
    }

    #[test]
    fn test_is_text_number_limits_the_digits() {
        // Given / When / Then
        assert!(
            ["0", "1234567", "x0", "XabCDef"]
                .into_iter()
                .all(is_text_number)
        );
        let other = ["", "12345678", "x", "x1234567", "a", "xg"];
        assert!(!other.into_iter().any(is_text_number));
    }

    #[test]
    fn test_entity_name_is_limited_in_length() {
        // Given
        let longest = format!("&{};", "a".repeat(32));
        let longer = format!("&{};", "a".repeat(33));

        // When / Then
        assert_eq!(entity_name(&longest).map(str::len), Some(32));
        assert_eq!(entity_name(&longer), None);
        assert_eq!(entity_name("&a;"), None, "one character is too short");
        assert_eq!(entity_name("&#;"), None);
    }

    #[test]
    fn test_named_characters_tells_upper_from_lower_case() {
        // Given / When / Then
        assert_eq!(named_characters("Auml"), Some("Ä"));
        assert_eq!(named_characters("auml"), Some("ä"));
        assert_eq!(named_characters("AUML"), None);
    }

    #[test]
    fn test_numbered_character_reads_both_radixes() {
        // Given / When / Then
        assert_eq!(numbered_character("228"), Some('ä'));
        assert_eq!(numbered_character("XE4"), Some('ä'));
        assert_eq!(numbered_character("000000228"), None, "nine digits");
        assert_eq!(numbered_character("x"), None);
        assert_eq!(numbered_character("e4"), None);
        assert_eq!(numbered_character("xd800"), None);
    }

    #[test]
    fn test_is_valid_refuses_control_characters_and_noncharacters() {
        // Given
        let invalid = [
            '\0',
            '\u{8}',
            '\u{b}',
            '\u{7f}',
            '\u{fdd0}',
            '\u{fffe}',
            '\u{1ffff}',
        ];

        // When / Then
        assert!(!invalid.into_iter().any(is_valid));
        assert!(
            ['\t', '\u{c}', ' ', '\u{a0}', '\u{fffd}']
                .into_iter()
                .all(is_valid)
        );
    }
}
