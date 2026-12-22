//! `.. |name| unicode::` — a substitution naming characters by their codes.

use rinx_ast::{Diagnostic, DiagnosticCode, Span, SubstitutionKind, TrimSides};

use crate::diagnostics::Diagnostics;
use crate::directives::invocation::DirectiveInvocation;
use crate::directives::options::report_unknown_options;
use crate::directives::spec::{Arguments, DirectiveSpec, OptionSet};

use super::definition::Lacking;

/// Its options are the trim flags [`parse_unicode_kind`] reads itself.
pub(super) const UNICODE_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["unicode"],
    doc: "The characters a substitution reference is replaced with.",
    arguments: Arguments::ONE_TEXT,
    takes_content: false,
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
        return Err(Lacking::Argument(
            "unicode: the directive needs character codes as its argument",
        ));
    }
    let text = decode_unicode_codes(argument, invocation.span, diagnostics);
    Ok(SubstitutionKind::Unicode { text, trim })
}

/// Decodes a `unicode` substitution's argument into the literal text it
/// names: decimal numbers, hexadecimal numbers prefixed by `0x`, `x`, `\x`,
/// `U+`, `u` or `\u`, or XML-style hexadecimal character entities
/// (`&#x1a2b;`), whitespace-separated — with anything from a literal `" .. "`
/// onward treated as an author's comment, exactly as docutils documents it.
fn decode_unicode_codes(
    argument: &str,
    span: Option<Span>,
    diagnostics: &mut Diagnostics,
) -> String {
    let codes = argument.find(" .. ").map_or(argument, |at| &argument[..at]);
    let mut text = String::new();
    for token in codes.split_whitespace() {
        match decode_unicode_token(token) {
            Some(ch) => text.push(ch),
            None => diagnostics.push(Diagnostic::at(
                DiagnosticCode::SubstitutionInvalidUnicodeCode,
                format!(
                    "unicode: '{token}' is not a decimal number, a recognized \
                     hexadecimal form, or a valid Unicode codepoint"
                ),
                span,
            )),
        }
    }
    text
}

/// Decodes one whitespace-separated token of a `unicode` substitution's
/// argument into the character it names.
fn decode_unicode_token(token: &str) -> Option<char> {
    let value = if let Some(hex) = token.strip_prefix("&#x").and_then(|s| s.strip_suffix(';')) {
        u32::from_str_radix(hex, 16).ok()?
    } else if let Some(hex) = token.strip_prefix("0x") {
        u32::from_str_radix(hex, 16).ok()?
    } else if let Some(hex) = token.strip_prefix("\\x") {
        u32::from_str_radix(hex, 16).ok()?
    } else if let Some(hex) = token.strip_prefix("U+") {
        u32::from_str_radix(hex, 16).ok()?
    } else if let Some(hex) = token.strip_prefix("\\u") {
        u32::from_str_radix(hex, 16).ok()?
    } else if let Some(hex) = token.strip_prefix('x') {
        u32::from_str_radix(hex, 16).ok()?
    } else if let Some(hex) = token.strip_prefix('u') {
        u32::from_str_radix(hex, 16).ok()?
    } else {
        token.parse::<u32>().ok()?
    };
    char::from_u32(value)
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

    #[test]
    fn test_parse_unicode_reports_an_unrecognized_token() {
        // Given
        let (_, diagnostics) = dispatch("|bogus| unicode", "not-a-code", &[]);

        // Then
        assert_eq!(
            diagnostics
                .entries()
                .iter()
                .map(|d| d.code)
                .collect::<Vec<_>>(),
            vec![DiagnosticCode::SubstitutionInvalidUnicodeCode]
        );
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
