//! `.. |name| replace::`/`unicode::`/`image::` — reading a substitution
//! definition.
//!
//! What is particular to each of the three modelled directives is parsed
//! below, from the block `directives::reader` split; `date` and `raw` are
//! deliberately unmodelled (see [`rinx_ast::SubstitutionDefinition`]) and so
//! become [`Directive::Unknown`] like any other unrecognized directive name.
//!
//! Resolving a reference against the definitions collected here is a
//! separate, later concern — a whole-document pass
//! (`crate::blocks::substitutions::resolve_substitutions`) that runs once
//! parsing finishes, since a `|name|` may be written before its definition.

use rinx_ast::{
    Diagnostic, DiagnosticCode, Directive, InlineNode, SubstitutionDefinition, SubstitutionKind,
    TokenKind, TokenModifier, TokenModifiers,
};

use crate::blocks::span_in_block;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::body::{MarkerLine, MarkerText, collect_directive_body};
use crate::directives::error_node::{malformed_directive, malformed_node, unknown_directive};
use crate::directives::image::{
    SubstitutionImageOption, image_uri, parse_substitution_image_options, report_option_conflicts,
};
use crate::directives::invocation::DirectiveInvocation;
use crate::directives::marker_syntax::record_directive_block;
use crate::directives::options::{DirectiveOptions, OptionLine, report_unknown_options};
use crate::directives::reader::read_directive_block;
use crate::directives::spec::{Arguments, DirectiveSpec, OptionSet};
use crate::indent::indent_width;
use crate::inline::{SourceMap, parse_inline_text_mapped};

use super::marker::{
    EmbeddableDirective, SubstitutionMarker, normalized_substitution_name, read_substitution_marker,
};
use super::unicode::{UNICODE_SPEC, parse_unicode_kind};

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
        lines,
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
    /// The lines it was found in.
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
    let written = &directive_line[marker.end - line_start..];
    let leading = written.len() - written.trim_start().len();
    let argument = MarkerText {
        text: written.trim(),
        column: directive_line[..marker.end - line_start + leading]
            .chars()
            .count(),
    };
    let body = collect_directive_body(lines, directive_index + 1, indent_width(lines[index]));
    let (body_lines, _) = body.for_directive();

    let Some(directive) = EmbeddableDirective::named(inner) else {
        return unknown_directive(
            format!("|{name}| {inner}"),
            &[],
            argument.text.to_string(),
            &body_lines,
            span,
            diagnostics,
        );
    };
    let spec = embedded_spec(directive);
    let invocation = read_directive_block(
        spec.names[0],
        spec,
        &MarkerLine {
            index: directive_index,
            span,
            argument,
        },
        &body,
        &body_lines,
        diagnostics,
        ctx,
    );
    let kind = match directive {
        EmbeddableDirective::Replace => parse_replace_kind(&invocation, diagnostics),
        EmbeddableDirective::Unicode => parse_unicode_kind(&invocation, diagnostics),
        EmbeddableDirective::Image => parse_image_kind(&name, &invocation, diagnostics),
    };
    let marker_name = format!("|{name}| {inner}");
    match kind {
        Ok(kind) => Directive::SubstitutionDefinition(SubstitutionDefinition { name, kind, span }),
        // The reader has reported the missing argument.
        Err(Lacking::Argument(message)) => {
            malformed_node(&marker_name, "", &body_lines, message.to_string())
        }
        Err(Lacking::Content(message)) => malformed_directive(
            &marker_name,
            "",
            &body_lines,
            DiagnosticCode::SubstitutionMalformed,
            message.to_string(),
            span,
            diagnostics,
        ),
    }
}

/// What a definition's directive lacks, so that it defines nothing, and the
/// message saying so.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Lacking {
    /// Its argument, which the reader has reported.
    Argument(&'static str),
    /// Its content, not reported yet.
    Content(&'static str),
}

/// The shape of `directive` inside a substitution definition.
fn embedded_spec(directive: EmbeddableDirective) -> &'static DirectiveSpec<'static> {
    match directive {
        EmbeddableDirective::Image => &SUBSTITUTION_IMAGE_SPEC,
        EmbeddableDirective::Replace => &REPLACE_SPEC,
        EmbeddableDirective::Unicode => &UNICODE_SPEC,
    }
}

const REPLACE_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["replace"],
    doc: "The text a substitution reference is replaced with.",
    arguments: Arguments::NONE,
    takes_content: true,
    content_hint: None,
    options: OptionSet::NONE,
    accepts_further: false,
};

/// Reads a `replace` substitution, whose content docutils takes as one
/// paragraph.
///
/// Joined with spaces and inline-parsed under [`SourceMap::none`], so a
/// cross-reference written inside a `replace` substitution degrades to a
/// positionless diagnostic rather than a wrong one — the same trade-off
/// `.. csv-table::`'s generated cells make, and for the same reason: there is
/// no single source line this text belongs to.
///
/// docutils refuses a second paragraph and a target with the whole
/// definition; they are reported here, and their text kept.
fn parse_replace_kind(
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) -> Result<SubstitutionKind, Lacking> {
    let content = invocation.content();
    let text = joined_lines(&content.lines);
    if text.is_empty() {
        return Err(Lacking::Content(
            "replace: the directive needs the text to show as its content",
        ));
    }
    if let Some(second) = second_paragraph(&content.lines) {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::SubstitutionMalformed,
            "replace: may contain a single paragraph only".to_string(),
            content.ctx.line_span(second, &content.lines[second]),
        ));
    }
    let ctx = &invocation.ctx;
    let mut inlines = parse_inline_text_mapped(&text, ctx.default_domain, &SourceMap::none(), ctx);
    if flatten_internal_targets(&mut inlines) {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::SubstitutionMalformed,
            "replace: a target cannot be defined in a substitution".to_string(),
            invocation.span,
        ));
    }
    Ok(SubstitutionKind::Replace(inlines))
}

/// Replaces each inline target among `inlines` with its text, returning
/// whether there was one: every use of the substitution would define it again.
fn flatten_internal_targets(inlines: &mut [InlineNode]) -> bool {
    let mut found = false;
    for inline in inlines {
        if let InlineNode::InternalTarget { text, .. } = inline {
            *inline = InlineNode::Text(std::mem::take(text));
            found = true;
        }
    }
    found
}

/// The lines that are not blank, trimmed and joined by spaces.
fn joined_lines(lines: &[String]) -> String {
    lines
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The first line after a blank one, `lines` starting with none.
fn second_paragraph(lines: &[String]) -> Option<usize> {
    let blank = lines.iter().position(|line| line.trim().is_empty())?;
    let text = lines[blank..]
        .iter()
        .position(|line| !line.trim().is_empty())?;
    Some(blank + text)
}

/// The spec of `.. image::` inside a substitution definition, for an editor
/// to offer what [`parse_image_kind`] reads: the vertical `:align:` values
/// a block-level image refuses, and no `:name:`.
pub(in crate::directives) const SUBSTITUTION_IMAGE_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["image"],
    doc: "A picture a substitution reference shows inline.",
    arguments: Arguments::ONE_TEXT,
    takes_content: false,
    content_hint: None,
    options: <SubstitutionImageOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// Reads the `image` substitution `defined`, whose name is its alternative
/// text unless it gives one, as in docutils.
fn parse_image_kind(
    defined: &str,
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) -> Result<SubstitutionKind, Lacking> {
    let name = invocation.name;
    let ctx = &invocation.ctx;
    let options: Vec<&OptionLine> = invocation.options.iter().collect();
    let (common, unrecognized) = parse_substitution_image_options(&options, name, diagnostics, ctx);
    report_unknown_options(&unrecognized, name, diagnostics, ctx);

    let uri = image_uri(invocation).ok_or(Lacking::Argument(
        "image: the directive needs an image path or URL as its argument",
    ))?;
    let mut image = common.with_uri(uri);
    image.span = invocation.span;
    image.alt.get_or_insert_with(|| defined.to_string());
    report_option_conflicts(&image, &invocation.options, name, diagnostics, ctx);
    Ok(SubstitutionKind::Image(Box::new(image)))
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{codes, dispatch, parsed};
    use super::*;
    use crate::directives::spec::{OptionSupport, OptionValue, substitution_directive_spec};
    use rinx_ast::{AssetUri, Domain, ImageAlign};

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
            }
        );
        assert_eq!(codes(&diagnostics), [DiagnosticCode::DirectiveUnknown]);
    }

    #[test]
    fn test_an_image_without_alternative_text_has_the_name_as_one() {
        // Given / When / Then
        for (options, alt) in [(&[][..], "my logo"), (&["   :alt: Logo"], "Logo")] {
            let (directive, _) = dispatch("|my  logo| image", "logo.png", options);
            let Directive::SubstitutionDefinition(SubstitutionDefinition {
                kind: SubstitutionKind::Image(image),
                ..
            }) = directive
            else {
                panic!("expected an image, got {directive:?}");
            };
            assert_eq!(image.alt.as_deref(), Some(alt));
        }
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
            ("replace", DiagnosticCode::SubstitutionMalformed),
            ("unicode", DiagnosticCode::DirectiveMissingArgument),
            ("image", DiagnosticCode::DirectiveMissingArgument),
        ] {
            let (directive, diagnostics) = dispatch(&format!("|a| {inner}"), "", &[]);
            assert!(
                matches!(&directive, Directive::Malformed { name, .. }
                    if *name == format!("|a| {inner}")),
                "{directive:?}"
            );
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

    #[test]
    fn test_embedded_spec_is_the_named_directives() {
        // Given / When / Then
        for name in ["image", "replace", "unicode"] {
            let directive = EmbeddableDirective::named(name).unwrap();
            assert_eq!(embedded_spec(directive).names, [name]);
        }
    }

    #[test]
    fn test_parse_replace_reports_a_second_paragraph_and_keeps_it() {
        // Given
        let (directive, diagnostics) = dispatch("|a| replace", "x", &["", "   y"]);

        // Then
        let Directive::SubstitutionDefinition(definition) = directive else {
            panic!("expected a substitution definition");
        };
        assert_eq!(
            definition.kind,
            SubstitutionKind::Replace(vec![InlineNode::Text("x y".to_string())])
        );
        assert_eq!(codes(&diagnostics), [DiagnosticCode::SubstitutionMalformed]);
        assert_eq!(diagnostics.entries()[0].span.unwrap().start.line, 3);
    }

    #[test]
    fn test_joined_lines_and_second_paragraph_read_paragraphs() {
        // Given
        let lines = |text: &str| text.split('\n').map(str::to_string).collect::<Vec<_>>();

        // When / Then
        assert_eq!(joined_lines(&lines(" a\n\n b ")), "a b");
        assert_eq!(second_paragraph(&lines("a\n\n\nb")), Some(3));
        assert_eq!(second_paragraph(&lines("a\nb\n")), None);
    }

    #[test]
    fn test_parse_replace_produces_inline_parsed_content() {
        // Given
        let (directive, diagnostics) = dispatch("|reST| replace", "reStructuredText", &[]);

        // Then
        let Directive::SubstitutionDefinition(definition) = directive else {
            panic!("expected a substitution definition");
        };
        assert_eq!(definition.name, "reST");
        assert_eq!(
            definition.kind,
            SubstitutionKind::Replace(vec![InlineNode::Text("reStructuredText".to_string())])
        );
        assert!(diagnostics.entries().is_empty());
    }

    #[test]
    fn test_parse_replace_parses_inline_markup_in_its_content() {
        // Given
        let (directive, _) = dispatch("|Python| replace", "*Python*", &[]);

        // Then
        let Directive::SubstitutionDefinition(definition) = directive else {
            panic!("expected a substitution definition");
        };
        assert_eq!(
            definition.kind,
            SubstitutionKind::Replace(vec![InlineNode::Emphasis("Python".to_string())])
        );
    }

    #[test]
    fn test_parse_replace_joins_continuation_lines() {
        // Given — docutils reads the content as one paragraph
        let (directive, _) = dispatch(
            "|long| replace",
            "This is a rather long",
            &["   replacement."],
        );

        // Then
        let Directive::SubstitutionDefinition(definition) = directive else {
            panic!("expected a substitution definition");
        };
        assert_eq!(
            definition.kind,
            SubstitutionKind::Replace(vec![InlineNode::Text(
                "This is a rather long replacement.".to_string()
            )])
        );
    }

    #[test]
    fn test_parse_image_produces_image_options() {
        // Given
        let (directive, diagnostics) = dispatch("|biohazard| image", "biohazard.png", &[]);

        // Then
        let Directive::SubstitutionDefinition(definition) = directive else {
            panic!("expected a substitution definition");
        };
        let SubstitutionKind::Image(options) = definition.kind else {
            panic!("expected Image");
        };
        assert_eq!(options.uri, AssetUri::new("biohazard.png"));
        assert!(diagnostics.entries().is_empty());
    }

    #[test]
    fn test_parse_records_a_substitution_images_option_names() {
        // When
        let map = crate::blocks::parse_source_map(
            "test.rst",
            ".. |logo| image:: logo.png\n   :alt: Logo\n\n.. |c| unicode:: U+00A9\n   :trim:\n",
        );

        // Then — each option's `:name:`, at its own line and column
        let options: Vec<(u32, u32, u32)> = map
            .syntax
            .tokens
            .iter()
            .filter(|token| token.kind == rinx_ast::TokenKind::Option)
            .map(|token| {
                (
                    token.span.start.line,
                    token.span.start.column,
                    token.span.end.column,
                )
            })
            .collect();
        assert_eq!(options, vec![(2, 4, 9), (5, 4, 10)]);
    }

    #[test]
    fn test_parse_image_accepts_a_vertical_alignment() {
        // Given
        let (directive, diagnostics) =
            dispatch("|red light| image", "red_light.png", &["   :align: top"]);

        // Then
        let Directive::SubstitutionDefinition(definition) = directive else {
            panic!("expected a substitution definition");
        };
        let SubstitutionKind::Image(options) = definition.kind else {
            panic!("expected Image");
        };
        assert_eq!(options.align, Some(ImageAlign::Top));
        assert!(diagnostics.entries().is_empty());
    }

    #[test]
    fn test_parse_image_rejects_a_name_option() {
        // Given
        let (_, diagnostics) = dispatch("|logo| image", "logo.png", &["   :name: the logo"]);

        // Then
        assert_eq!(
            diagnostics
                .entries()
                .iter()
                .map(|d| d.code)
                .collect::<Vec<_>>(),
            vec![DiagnosticCode::SubstitutionImageNameNotAllowed]
        );
    }

    /// Values an author would give an option completion offers as `value`:
    /// each word of a choice, or one the kind describes.
    fn sample_values(value: OptionValue<'_>) -> Vec<&'static str> {
        match value {
            OptionValue::Choice(words) => words(),
            OptionValue::Flag => vec![""],
            OptionValue::Integer => vec!["50"],
            OptionValue::Length => vec!["20px"],
            _ => vec!["sample"],
        }
    }

    #[test]
    fn test_every_option_a_substitution_s_spec_offers_is_accepted_there() {
        for inner in ["image", "replace", "unicode"] {
            let Some(spec) = substitution_directive_spec(inner) else {
                continue;
            };
            for option in spec.option_specs() {
                // Given — an option completion offers
                assert_eq!(option.support, OptionSupport::Supported);
                for value in sample_values(option.value) {
                    for name in option.names() {
                        let line = format!("   :{name}: {value}");
                        // `:scale:` has an effect only beside a dimension
                        let mut body = vec![line.as_str()];
                        if name == "scale" {
                            body.push("   :width: 20px");
                        }

                        // When
                        let (_, diagnostics) =
                            dispatch(&format!("|sub| {inner}"), "logo.png", &body);

                        // Then
                        let reported: Vec<&str> = diagnostics
                            .entries()
                            .iter()
                            .map(|diagnostic| diagnostic.message.as_str())
                            .collect();
                        assert!(reported.is_empty(), "{inner} `{line}`: {reported:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn test_an_image_without_a_path_is_reported_on_the_definition_line() {
        // Given — options, then a blank line and the next paragraph
        let input = "Intro.\n\n.. |logo| image::\n   :alt: Logo\n\nAfter.\n";

        // When / Then — not on the option line
        assert_eq!(
            crate::diagnostics::lines_reported(input, DiagnosticCode::DirectiveMissingArgument),
            [3]
        );
    }

    #[test]
    fn test_flatten_internal_targets_keeps_the_text_of_each() {
        // Given
        let mut inlines = vec![
            InlineNode::Emphasis("a".to_string()),
            InlineNode::InternalTarget {
                text: "Spot".to_string(),
                name: rinx_ast::TargetName::new("spot").into(),
            },
        ];

        // When
        let found = flatten_internal_targets(&mut inlines);

        // Then
        assert!(found);
        assert_eq!(
            inlines,
            [
                InlineNode::Emphasis("a".to_string()),
                InlineNode::Text("Spot".to_string())
            ]
        );
        assert!(!flatten_internal_targets(&mut inlines));
    }
}
