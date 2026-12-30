//! What a substitution definition defines, whatever syntax it is written in:
//! `replace`, `unicode` and `image`, read from the invocation of the directive
//! it embeds.
//!
//! `date` and `raw` are deliberately unmodelled (see
//! [`rinx_ast::SubstitutionDefinition`]) and so become
//! [`Directive::Unknown`] like any other unrecognized directive name.
//!
//! Resolving a reference against the definitions is a separate, later concern
//! — a whole-document pass
//! (`crate::blocks::substitutions::resolve_substitutions`) that runs once
//! parsing finishes, since a `|name|` may be written before its definition.

use rinx_ast::{
    Diagnostic, DiagnosticCode, Directive, InlineNode, SubstitutionKind, for_each_inline_node_mut,
};

use crate::diagnostics::Diagnostics;
use crate::directives::error_node::{malformed_directive, malformed_node};
use crate::directives::image::{
    SubstitutionImageOption, image_uri, parse_substitution_image_options, record_target_place,
    report_option_conflicts,
};
use crate::directives::invocation::DirectiveInvocation;
use crate::directives::options::{DirectiveOptions, OptionLine, report_unknown_options};
use crate::directives::placed_text::PlacedText;
use crate::directives::shape::missing_content_message;
use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec, OptionSet};
use crate::inline::{SourceMap, parse_inline_text_mapped};
use crate::nesting::limit_inlines;

use super::unicode::{UNICODE_SPEC, parse_unicode_kind};

/// A directive a substitution definition may embed. docutils' `date` and
/// `raw` are deliberately left out — see [`rinx_ast::SubstitutionDefinition`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::directives) enum EmbeddableDirective {
    Image,
    Replace,
    Unicode,
}

impl EmbeddableDirective {
    /// The directive written as `name`, in any letter case, if a definition
    /// may embed it.
    pub(in crate::directives) fn named(name: &str) -> Option<Self> {
        match name.to_lowercase().as_str() {
            "image" => Some(Self::Image),
            "replace" => Some(Self::Replace),
            "unicode" => Some(Self::Unicode),
            _ => None,
        }
    }

    /// Its shape inside a substitution definition.
    pub(in crate::directives) fn spec(self) -> &'static DirectiveSpec<'static> {
        match self {
            Self::Image => &SUBSTITUTION_IMAGE_SPEC,
            Self::Replace => &REPLACE_SPEC,
            Self::Unicode => &UNICODE_SPEC,
        }
    }
}

/// `name` with every run of blanks, line breaks included, as one space:
/// docutils' `whitespace_normalize_name`.
pub(crate) fn normalized_substitution_name(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What `directive`, invoked as `invocation`, defines the substitution `name`
/// as.
pub(in crate::directives) fn interpret_definition(
    directive: EmbeddableDirective,
    name: &str,
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) -> Result<SubstitutionKind, Lacking> {
    match directive {
        EmbeddableDirective::Replace => parse_replace_kind(invocation, diagnostics),
        EmbeddableDirective::Unicode => parse_unicode_kind(invocation, diagnostics),
        EmbeddableDirective::Image => parse_image_kind(name, invocation, diagnostics),
    }
}

/// What a definition's directive lacks, so that it defines nothing, and the
/// message saying so.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::directives) enum Lacking {
    /// What its shape requires, an argument or content, which the reader has
    /// reported.
    Reported(String),
    /// Content of the kind it defines, not reported yet.
    Unreported(&'static str),
}

impl Lacking {
    /// The error block of `definition`, reporting what it lacks unless its
    /// reader has.
    pub(in crate::directives) fn error_node(
        self,
        definition: &DirectiveInvocation<'_, '_>,
        diagnostics: &mut Diagnostics,
    ) -> Directive {
        match self {
            Self::Reported(message) => malformed_node(definition, message),
            Self::Unreported(message) => malformed_directive(
                definition,
                DiagnosticCode::SubstitutionMalformed,
                message.to_string(),
                diagnostics,
            ),
        }
    }
}

const REPLACE_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["replace"],
    doc: "The text a substitution reference is replaced with.",
    arguments: Arguments::NONE,
    content: ContentRule::Required,
    content_hint: None,
    options: OptionSet::NONE,
    accepts_further: false,
};

/// Reads a `replace` substitution, whose content docutils takes as one
/// paragraph.
///
/// Its markup is placed where the definition writes it, and keeps that place
/// wherever a use of the substitution puts a copy of it.
///
/// docutils refuses a second paragraph and a target with the whole
/// definition; they are reported here, and their text kept.
fn parse_replace_kind(
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) -> Result<SubstitutionKind, Lacking> {
    let content = invocation.content();
    let (text, map) = joined_lines(&content.lines);
    if text.is_empty() {
        return Err(Lacking::Reported(missing_content_message(invocation.name)));
    }
    if let Some(second) = second_paragraph(&content.lines) {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::SubstitutionMalformed,
            "replace: may contain a single paragraph only".to_string(),
            content.ctx.line_span(second, &content.lines[second]),
        ));
    }
    let ctx = &content.ctx;
    let mut inlines = parse_inline_text_mapped(&text, ctx.default_domain, &map, ctx);
    limit_inlines(&mut inlines, invocation.span, diagnostics);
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
    for_each_inline_node_mut(inlines, &mut |inline| {
        if let InlineNode::InternalTarget { text, .. } = inline {
            *inline = InlineNode::Text(std::mem::take(text));
            found = true;
        }
    });
    found
}

/// The lines that are not blank, trimmed and joined by spaces, with where each
/// was written.
fn joined_lines(lines: &[String]) -> (String, SourceMap) {
    let mut text = String::new();
    let mut map = SourceMap::none();
    for (index, line) in lines.iter().enumerate() {
        let written = PlacedText::after(line, 0);
        if written.text.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        map.push(text.len(), written.text, index, written.column);
        text.push_str(written.text);
    }
    (text, map)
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
    content: ContentRule::Refused,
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

    let uri = image_uri(invocation).ok_or_else(|| {
        Lacking::Reported(
            "image: the directive needs an image path or URL as its argument".to_string(),
        )
    })?;
    let mut image = common.with_uri(uri);
    image.span = invocation.span;
    image.alt.get_or_insert_with(|| defined.to_string());
    report_option_conflicts(&image, &invocation.options, name, diagnostics, ctx);
    record_target_place(&image, &invocation.options, ctx);
    Ok(SubstitutionKind::Image(Box::new(image)))
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{codes, dispatch};
    use super::*;
    use crate::directives::spec::{OptionSupport, OptionValue, substitution_directive_spec};
    use rinx_ast::{AssetUri, ImageAlign, SubstitutionDefinition};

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
    fn test_spec_is_the_embedded_directives_own() {
        // Given / When / Then
        for name in ["image", "replace", "unicode"] {
            let directive = EmbeddableDirective::named(name).unwrap();
            assert_eq!(directive.spec().names, [name]);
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
        assert_eq!(joined_lines(&lines(" a\n\n b ")).0, "a b");
        assert_eq!(second_paragraph(&lines("a\n\n\nb")), Some(3));
        assert_eq!(second_paragraph(&lines("a\nb\n")), None);
    }

    #[test]
    fn test_parse_replace_places_markup_where_it_is_written() {
        // Given — in the definition's first line, in one below it, over two
        // lines, and in a definition whose text starts below it
        let text = "\t.. |é| replace:: é :ref:`a`\n\t      and :ref:`b <c\n\t   d>`\n\n\
                    .. |t| replace::\n\n   |é| :doc:`e`\n";
        let document = crate::parse("test.rst", text, &crate::ParseCtx::default()).document;

        // When
        let mut spans = Vec::new();
        rinx_ast::walk_nodes(&document.nodes, &mut |node| {
            if let rinx_ast::Node::Directive {
                directive: Directive::SubstitutionDefinition(definition),
                ..
            } = node
            {
                let places = definition.text().iter().filter_map(InlineNode::span);
                spans.extend(places.map(|span| {
                    let (start, end) = (span.start, span.end);
                    ((start.line, start.column), (end.line, end.column))
                }));
            }
        });

        // Then
        assert_eq!(
            spans,
            [
                ((1, 21), (1, 29)),
                ((2, 12), (3, 8)),
                ((7, 4), (7, 7)),
                ((7, 8), (7, 16)),
            ]
        );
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
            SubstitutionKind::Replace(vec![InlineNode::Emphasis(vec![InlineNode::Text(
                "Python".to_string()
            )])])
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
            InlineNode::Emphasis(vec![InlineNode::Text("a".to_string())]),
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
                InlineNode::Emphasis(vec![InlineNode::Text("a".to_string())]),
                InlineNode::Text("Spot".to_string())
            ]
        );
        assert!(!flatten_internal_targets(&mut inlines));
    }

    #[test]
    fn test_flatten_internal_targets_reaches_nested_content() {
        // Given
        let strong = |held| [InlineNode::Strong(vec![held])];
        let mut inlines = strong(InlineNode::InternalTarget {
            text: "a".to_string(),
            name: rinx_ast::TargetName::new("a").into(),
        });

        // When
        let found = flatten_internal_targets(&mut inlines);

        // Then
        assert!(found);
        assert_eq!(inlines, strong(InlineNode::Text("a".to_string())));
    }

    #[test]
    fn test_embeddable_directive_knows_the_modelled_names_only() {
        // Given / When / Then
        assert_eq!(
            EmbeddableDirective::named("unicode"),
            Some(EmbeddableDirective::Unicode)
        );
        assert_eq!(EmbeddableDirective::named("date"), None);
    }

    #[test]
    fn test_normalized_substitution_name_joins_blanks() {
        // Given / When / Then
        assert_eq!(normalized_substitution_name("a  b\n   c"), "a b c");
    }
}
