//! `.. |name| unicode::` — a substitution naming characters by their codes.

use rinx_ast::{Diagnostic, DiagnosticCode, Span, SubstitutionKind, TrimSides};

use crate::diagnostics::Diagnostics;
use crate::directives::invocation::DirectiveInvocation;
use crate::directives::options::report_unknown_options;
use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec, OptionSet};

use super::definition::Lacking;

/// Its options are the trim flags [`parse_unicode_kind`] reads itself.
pub(super) const UNICODE_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["unicode"],
    doc: "The characters a substitution reference is replaced with.",
    arguments: Arguments::ONE_TEXT,
    content: ContentRule::Refused,
    content_hint: None,
    options: OptionSet::NONE,
    accepts_further: true,
};

pub(super) fn parse_unicode_kind(
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) -> Result<SubstitutionKind, Lacking> {
    let mut trim = TrimSides::default();
    let mut unrecognized = Vec::new();
    for line in &invocation.options {
        match line.name.as_str() {
            "trim" => {
                trim.ltrim = true;
                trim.rtrim = true;
            }
            "ltrim" => trim.ltrim = true,
            "rtrim" => trim.rtrim = true,
            _ => unrecognized.push(line),
        }
    }
    report_unknown_options(&unrecognized, invocation.name, diagnostics, &invocation.ctx);

    let argument = invocation.argument(0);
    if argument.is_empty() {
        return Err(Lacking::Reported(
            "unicode: the directive needs character codes as its argument".to_string(),
        ));
    }
    let codes = without_comment(argument);
    if codes.is_empty() {
        return Err(Lacking::Unreported(
            "unicode: the directive holds nothing but a comment, so it defines no text",
        ));
    }
    let text = decode_unicode_codes(codes, invocation.span, diagnostics);
    Ok(SubstitutionKind::Unicode { text, trim })
}

/// `argument` up to the comment a `.. ` starts at the beginning of a line or
/// after a space.
fn without_comment(argument: &str) -> &str {
    let comment = argument
        .match_indices(".. ")
        .map(|(at, _)| at)
        .find(|&at| at == 0 || argument[..at].ends_with([' ', '\n']));
    argument[..comment.unwrap_or(argument.len())].trim_end()
}

/// The text a `unicode` substitution's `codes` define: each
/// whitespace-separated token decoded and joined without the whitespace, as
/// docutils does. A token that is no character code stands for itself.
///
/// docutils refuses the whole definition over a code naming no character; it
/// is reported here, and kept as written.
fn decode_unicode_codes(codes: &str, span: Option<Span>, diagnostics: &mut Diagnostics) -> String {
    let mut text = String::new();
    for token in codes.split_whitespace() {
        match decode_unicode_token(token) {
            UnicodeToken::Character(character) => text.push(character),
            UnicodeToken::Text => text.push_str(token),
            UnicodeToken::NoCharacter => {
                diagnostics.push(Diagnostic::at(
                    DiagnosticCode::SubstitutionInvalidUnicodeCode,
                    format!("unicode: '{token}' is the code of no character text can hold"),
                    span,
                ));
                text.push_str(token);
            }
        }
    }
    text
}

/// What one token of a `unicode` substitution's argument is.
#[derive(Debug, PartialEq, Eq)]
enum UnicodeToken {
    /// The code of this character.
    Character(char),
    /// Written as a code, but of no character text can hold: too large, a
    /// surrogate, or the null character, which docutils drops.
    NoCharacter,
    /// Not a code.
    Text,
}

/// Reads `token` as docutils' `unicode_code` does: a decimal number or
/// [`hexadecimal_digits`] is a code, and anything else is text.
fn decode_unicode_token(token: &str) -> UnicodeToken {
    let value = if token.bytes().all(|byte| byte.is_ascii_digit()) {
        token.parse()
    } else if let Some(digits) = hexadecimal_digits(token) {
        u32::from_str_radix(digits, 16)
    } else {
        return UnicodeToken::Text;
    };
    // The digits are checked, so parsing fails only on a number too large.
    value
        .ok()
        .and_then(char::from_u32)
        .filter(|&character| character != '\0')
        .map_or(UnicodeToken::NoCharacter, UnicodeToken::Character)
}

/// The digits of a hexadecimal character code: prefixed by `0x`, `x`, `\x`,
/// `U+`, `u` or `\u`, or an XML character entity (`&#x1a2b;`), in any letter
/// case.
fn hexadecimal_digits(token: &str) -> Option<&str> {
    let after = |prefix: &str| {
        let (start, rest) = token.split_at_checked(prefix.len())?;
        start.eq_ignore_ascii_case(prefix).then_some(rest)
    };
    let digits = match after("&#x") {
        Some(entity) => entity.strip_suffix(';')?,
        // `u+` before `u`, which it starts with
        None => ["0x", "x", r"\x", "u+", "u", r"\u"]
            .into_iter()
            .find_map(after)?,
    };
    let is_hexadecimal = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_hexadecimal.then_some(digits)
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{codes, dispatch};
    use super::*;
    use rinx_ast::Directive;

    #[test]
    fn test_parse_unicode_reads_codes_over_several_lines() {
        // Given
        let (directive, diagnostics) = dispatch("|a| unicode", "0xA9", &["   0xAE", "   :trim:"]);

        // Then
        let Directive::SubstitutionDefinition(definition) = directive else {
            panic!("expected a substitution definition");
        };
        let SubstitutionKind::Unicode { text, trim } = definition.kind else {
            panic!("expected Unicode");
        };
        assert_eq!(text, "\u{a9}\u{ae}");
        assert!(trim.ltrim && trim.rtrim);
        assert_eq!(codes(&diagnostics), []);
    }

    #[test]
    fn test_parse_unicode_decodes_a_hex_codepoint_with_0x_prefix() {
        // Given
        let (directive, diagnostics) = dispatch("|copy| unicode", "0xA9", &[]);

        // Then
        let Directive::SubstitutionDefinition(definition) = directive else {
            panic!("expected a substitution definition");
        };
        assert_eq!(
            definition.kind,
            SubstitutionKind::Unicode {
                text: "\u{a9}".to_string(),
                trim: TrimSides::default(),
            }
        );
        assert!(diagnostics.entries().is_empty());
    }

    #[test]
    fn test_parse_unicode_drops_a_trailing_comment() {
        // Given
        let (directive, _) = dispatch("|copy| unicode", "0xA9 .. copyright sign", &[]);

        // Then
        let Directive::SubstitutionDefinition(definition) = directive else {
            panic!("expected a substitution definition");
        };
        assert_eq!(
            definition.kind,
            SubstitutionKind::Unicode {
                text: "\u{a9}".to_string(),
                trim: TrimSides::default(),
            }
        );
    }

    #[test]
    fn test_parse_unicode_decodes_several_forms_in_one_argument() {
        // Given — U+2122 and a decimal number
        let (directive, _) = dispatch("|mixed| unicode", "U+2122 65", &[]);

        // Then
        let Directive::SubstitutionDefinition(definition) = directive else {
            panic!("expected a substitution definition");
        };
        assert_eq!(
            definition.kind,
            SubstitutionKind::Unicode {
                text: "\u{2122}A".to_string(),
                trim: TrimSides::default(),
            }
        );
    }

    /// The text `.. |a| unicode:: {argument}` defines over `body`, and the
    /// codes reported.
    fn defined_text(argument: &str, body: &[&str]) -> (String, Vec<DiagnosticCode>) {
        let (directive, diagnostics) = dispatch("|a| unicode", argument, body);
        let Directive::SubstitutionDefinition(definition) = directive else {
            panic!("expected a substitution definition, got {directive:?}");
        };
        let SubstitutionKind::Unicode { text, .. } = definition.kind else {
            panic!("expected Unicode");
        };
        (text, codes(&diagnostics))
    }

    #[test]
    fn test_parse_unicode_keeps_text_that_is_no_code() {
        // Given — what docutils defines for each argument
        for (argument, expected) in [
            ("BogusMegaCorp U+2122", "BogusMegaCorp\u{2122}"),
            ("not-a-code", "not-a-code"),
            ("(C) 0xA9 2024x", "(C)\u{a9}2024x"),
            (
                "-5 +5 U++5 x+5 0x U+ &#169; &copy;",
                "-5+5U++5x+50xU+&#169;&copy;",
            ),
            ("0xA9 ..", "\u{a9}.."),
        ] {
            // When
            let (text, reported) = defined_text(argument, &[]);

            // Then
            assert_eq!(text, expected, "{argument}");
            assert_eq!(reported, [], "{argument}");
        }
    }

    #[test]
    fn test_parse_unicode_reads_every_code_form_in_any_case() {
        // Given / When / Then
        for code in [
            "169",
            "0xA9",
            "0XA9",
            "xa9",
            "XA9",
            "\\xA9",
            "\\XA9",
            "U+A9",
            "u+a9",
            "UA9",
            "uA9",
            "\\u00A9",
            "\\U000000A9",
            "&#xA9;",
            "&#Xa9;",
        ] {
            assert_eq!(
                defined_text(code, &[]),
                ("\u{a9}".to_string(), vec![]),
                "{code}"
            );
        }
    }

    #[test]
    fn test_parse_unicode_reports_a_code_naming_no_character_and_keeps_it() {
        // Given / When / Then — too large, a surrogate, past 32 bits, and null
        for code in [
            "0",
            "U+0000",
            "1114112",
            "U+110000",
            "0xD800",
            "xFFFFFFFFFF",
            "99999999999",
        ] {
            assert_eq!(
                defined_text(&format!("{code} 0xA9"), &[]),
                (
                    format!("{code}\u{a9}"),
                    vec![DiagnosticCode::SubstitutionInvalidUnicodeCode]
                ),
                "{code}"
            );
        }
    }

    #[test]
    fn test_parse_unicode_drops_a_comment_starting_a_line() {
        // Given / When / Then
        assert_eq!(
            defined_text("0xA9", &["   .. copyright", "   sign"]),
            ("\u{a9}".to_string(), vec![])
        );
    }

    #[test]
    fn test_parse_unicode_refuses_a_comment_alone() {
        // Given / When — docutils: "empty or invalid"
        let (directive, diagnostics) = dispatch("|a| unicode", ".. nothing", &[]);

        // Then
        assert!(matches!(directive, Directive::Malformed { .. }));
        assert_eq!(codes(&diagnostics), [DiagnosticCode::SubstitutionMalformed]);
    }

    #[test]
    fn test_without_comment_cuts_at_the_first_marker_only() {
        // Given / When / Then
        for (argument, expected) in [
            ("a .. b .. c", "a"),
            ("a\n.. b", "a"),
            (".. b", ""),
            ("a.. b", "a.. b"),
            ("a ..b", "a ..b"),
        ] {
            assert_eq!(without_comment(argument), expected, "{argument:?}");
        }
    }

    #[test]
    fn test_hexadecimal_digits_needs_a_prefix_and_digits() {
        // Given / When / Then
        assert_eq!(hexadecimal_digits("U+2122"), Some("2122"));
        assert_eq!(hexadecimal_digits("&#x2122;"), Some("2122"));
        for token in ["2122", "U+", "&#x2122", "x21g", "é"] {
            assert_eq!(hexadecimal_digits(token), None, "{token}");
        }
    }

    #[test]
    fn test_decode_unicode_token_tells_text_from_a_bad_code() {
        // Given / When / Then
        assert_eq!(decode_unicode_token("65"), UnicodeToken::Character('A'));
        assert_eq!(decode_unicode_token("word"), UnicodeToken::Text);
        assert_eq!(decode_unicode_token("0xD800"), UnicodeToken::NoCharacter);
    }

    #[test]
    fn test_parse_unicode_reads_the_trim_flag() {
        // Given
        let (directive, _) = dispatch("|nbsp| unicode", "0x20", &["   :trim:"]);

        // Then
        let Directive::SubstitutionDefinition(definition) = directive else {
            panic!("expected a substitution definition");
        };
        let SubstitutionKind::Unicode { trim, .. } = definition.kind else {
            panic!("expected Unicode");
        };
        assert!(trim.ltrim && trim.rtrim);
    }

    #[test]
    fn test_parse_unicode_reads_ltrim_and_rtrim_independently() {
        // Given
        let (directive, _) = dispatch("|x| unicode", "0x20", &["   :ltrim:"]);

        // Then
        let Directive::SubstitutionDefinition(definition) = directive else {
            panic!("expected a substitution definition");
        };
        let SubstitutionKind::Unicode { trim, .. } = definition.kind else {
            panic!("expected Unicode");
        };
        assert!(trim.ltrim && !trim.rtrim);
    }
}
