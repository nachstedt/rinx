//! `.. |name| directive:: …` — reading a substitution definition from
//! reStructuredText. What it defines is `directives::substitution`'s business.

use rinx_ast::{
    Diagnostic, DiagnosticCode, Directive, SubstitutionDefinition, TokenKind, TokenModifier,
    TokenModifiers,
};

use crate::blocks::span_in_block;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::error_node::unknown_directive;
use crate::directives::invocation::{DirectiveInvocation, DirectiveSource};
use crate::directives::placed_text::PlacedText;
use crate::directives::substitution::{
    EmbeddableDirective, interpret_definition, normalized_substitution_name,
};
use crate::indent::indent_width;

use super::body::collect_directive_body;
use super::marker_syntax::record_directive_block;
use super::reader::{RstBlock, read_directive_block};
use super::substitution_marker::{SubstitutionMarker, read_substitution_marker};

/// Parses the substitution definition at `lines[i]`, returning the lines it
/// takes and the directive it yields; `None` when none starts there.
///
/// One docutils refuses is reported, and stays on the page as an error block
/// quoting it.
pub(in crate::directives) fn try_parse_substitution_definition(
    lines: &[&str],
    i: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Directive)> {
    let line = lines[i].trim_end();
    let below = collect_directive_body(lines, i + 1, indent_width(line));
    let text = joined_block(line, below.first_line_offset, &below.lines);
    let read = read_substitution_marker(&text)?;

    record_directive_block(line, i, &below, ctx);
    let consumed = 1 + below.consumed;
    let marker = match read {
        Ok(marker) => marker,
        Err(message) => {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::SubstitutionMalformed,
                message.clone(),
                ctx.line_span(i, line),
            ));
            let source = text.trim_start().to_string();
            return Some((consumed, Directive::RefusedSource { source, message }));
        }
    };
    record_marker_tokens(&text, &marker, ctx, i);
    if let Some(fault) = &marker.fault {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::SubstitutionMalformed,
            fault.clone(),
            ctx.line_span(i, line),
        ));
    }
    let site = DefinitionSite {
        lines: &lines[..i + consumed],
        index: i,
        text: &text,
        marker: &marker,
    };
    Some((consumed, parse_definition(&site, diagnostics, ctx)))
}

/// The definition's text: `line`, then `blank` empty lines, then `below`,
/// joined by line breaks.
fn joined_block(line: &str, blank: usize, below: &[&str]) -> String {
    let mut text = line.to_string();
    text.extend(std::iter::repeat_n('\n', blank));
    for below_line in below {
        text.push('\n');
        text.push_str(below_line);
    }
    text
}

/// Records the name `marker` defines, bars included, and the directive it
/// embeds, `text` being the definition's lines from the `i`th on.
fn record_marker_tokens(text: &str, marker: &SubstitutionMarker, ctx: &ParseCtx<'_>, i: usize) {
    let bars = marker.name.start - "|".len()..marker.name.end + "|".len();
    ctx.record_token(
        TokenKind::Substitution,
        TokenModifiers::NONE.with(TokenModifier::Declaration),
        span_in_block(text, bars, ctx, i),
    );
    ctx.record_token(
        TokenKind::Directive,
        TokenModifiers::NONE,
        span_in_block(text, marker.directive.start..marker.end, ctx, i),
    );
}

/// A definition whose marker was read, and where it stands.
struct DefinitionSite<'a> {
    /// The lines it was found in, up to its last.
    lines: &'a [&'a str],
    /// The index of its first line within them.
    index: usize,
    /// Its own lines, joined by line breaks.
    text: &'a str,
    marker: &'a SubstitutionMarker,
}

/// Parses the directive a definition embeds: into the definition, or into the
/// error block of a directive a definition cannot embed or that lacks what it
/// is to define.
fn parse_definition(
    site: &DefinitionSite<'_>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Directive {
    let &DefinitionSite {
        lines,
        index,
        text,
        marker,
    } = site;
    let name = normalized_substitution_name(&text[marker.name.clone()]);
    let inner = &text[marker.directive.clone()];
    let span = ctx.line_span(index, lines[index].trim_end());

    // The embedded directive may stand below the line the definition starts
    // on; its own arguments, options and content follow from there.
    let directive_index = index + text[..marker.end].matches('\n').count();
    let line_start = text[..marker.end].rfind('\n').map_or(0, |end| end + 1);
    let directive_line = lines[directive_index].trim_end();
    let block = RstBlock {
        index: directive_index,
        span,
        argument: PlacedText::after(directive_line, marker.end - line_start),
        body: &collect_directive_body(lines, directive_index + 1, indent_width(lines[index])),
        source: DirectiveSource::new(&lines[index..]),
    };

    let written_name = format!("|{name}| {inner}");
    let Some(directive) = EmbeddableDirective::named(inner) else {
        let invocation = read_directive_block(&written_name, None, &block, diagnostics, ctx);
        return unknown_directive(&invocation, &[], diagnostics);
    };
    let spec = directive.spec();
    let invocation = read_directive_block(spec.names[0], Some(spec), &block, diagnostics, ctx);
    match interpret_definition(directive, &name, &invocation, diagnostics) {
        Ok(kind) => Directive::SubstitutionDefinition(SubstitutionDefinition { name, kind, span }),
        Err(lacking) => {
            let refused = DirectiveInvocation {
                name: &written_name,
                arguments: Vec::new(),
                ..invocation
            };
            lacking.error_node(&refused, diagnostics)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::directives::substitution::test_support::{codes, dispatch, parsed};
    use rinx_ast::{AssetUri, Domain, SubstitutionKind};

    #[test]
    fn test_try_parse_substitution_definition_keeps_an_unmodelled_directive_unknown() {
        // Given — `date` is deliberately unmodelled, see the module doc
        let (directive, diagnostics) = dispatch("|today| date", "%Y", &[]);

        // Then
        assert_eq!(
            directive,
            Directive::Unknown {
                name: "|today| date".to_string(),
                argument: "%Y".to_string(),
                body: String::new(),
                source: ".. |today| date:: %Y".to_string(),
            }
        );
        assert_eq!(codes(&diagnostics), [DiagnosticCode::DirectiveUnknown]);
    }

    #[test]
    fn test_try_parse_substitution_definition_quotes_a_malformed_one() {
        // Given
        let lines = [".. |a| text", "", "     more", "   end"];

        // When
        let (directive, diagnostics) = parsed(&lines);

        // Then
        let Directive::RefusedSource { source, message } = directive else {
            panic!("expected a malformed definition, got {directive:?}");
        };
        assert_eq!(source, lines.join("\n"));
        assert_eq!(codes(&diagnostics), [DiagnosticCode::SubstitutionMalformed]);
        assert_eq!(diagnostics.entries()[0].message, message);
    }

    #[test]
    fn test_try_parse_substitution_definition_leaves_other_lines() {
        // Given
        let ctx = ParseCtx::with_domain(Domain::Py);

        // When / Then
        for line in [".. note::", ".. | a|", "|a| x"] {
            let found =
                try_parse_substitution_definition(&[line], 0, &mut Diagnostics::default(), &ctx);
            assert_eq!(found, None, "{line}");
        }
    }

    #[test]
    fn test_try_parse_substitution_definition_reads_a_directive_below_the_name() {
        // Given — the options stand at the directive's own indent
        let (directive, diagnostics) =
            parsed(&[".. |a", "   b|", "   image:: x.png", "   :alt: A"]);

        // Then
        let Directive::SubstitutionDefinition(definition) = directive else {
            panic!("expected a substitution definition");
        };
        assert_eq!(definition.name, "a b");
        let SubstitutionKind::Image(image) = definition.kind else {
            panic!("expected Image");
        };
        assert_eq!(image.uri, AssetUri::new("x.png"));
        assert_eq!(image.alt.as_deref(), Some("A"));
        assert_eq!(codes(&diagnostics), []);
    }

    #[test]
    fn test_try_parse_substitution_definition_reports_a_fault_and_defines() {
        // Given / When
        let (directive, diagnostics) = parsed(&[".. |a|replace:: x"]);

        // Then
        assert!(matches!(directive, Directive::SubstitutionDefinition(_)));
        assert_eq!(codes(&diagnostics), [DiagnosticCode::SubstitutionMalformed]);
    }

    #[test]
    fn test_try_parse_substitution_definition_refuses_a_directive_without_its_text() {
        // Given / When / Then
        for (inner, code) in [
            ("replace", DiagnosticCode::DirectiveMissingContent),
            ("unicode", DiagnosticCode::DirectiveMissingArgument),
            ("image", DiagnosticCode::DirectiveMissingArgument),
        ] {
            let (directive, diagnostics) = parsed(&["..  |a|", &format!("     {inner}::")]);
            let Directive::Malformed { name, source, .. } = directive else {
                panic!("expected a malformed directive, got {directive:?}");
            };
            assert_eq!(name, format!("|a| {inner}"));
            assert_eq!(source, format!("..  |a|\n     {inner}::"));
            assert_eq!(codes(&diagnostics), [code], "{inner}");
        }
    }

    #[test]
    fn test_joined_block_keeps_every_line() {
        // Given / When / Then
        assert_eq!(joined_block("a", 0, &[]), "a");
        assert_eq!(joined_block("a", 1, &[" b", "", " c"]), "a\n\n b\n\n c");
    }

    #[test]
    fn test_record_marker_tokens_splits_a_definition() {
        // Given / When
        let map = crate::blocks::parse_source_map("test.rst", ".. |name| replace:: text\n");

        // Then
        let tokens: Vec<_> = map
            .syntax
            .tokens
            .iter()
            .map(|token| {
                let span = token.span;
                (token.kind, span.start.column, span.end.column)
            })
            .collect();
        assert_eq!(
            tokens,
            [
                (TokenKind::Substitution, 4, 10),
                (TokenKind::Directive, 11, 20)
            ]
        );
    }
}
