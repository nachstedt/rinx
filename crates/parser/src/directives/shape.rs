//! Holding a directive's block to its [`DirectiveSpec`], whatever syntax it was
//! split from: how many arguments it takes, which options it knows by what
//! name, and whether it takes content. Ported from docutils
//! (`parse_directive_arguments`, `parse_directive_block`).
//!
//! Where docutils refuses the whole directive — a missing argument, surplus
//! words, content it takes none of, no content where it needs some — this
//! build reports the mistake under one code shared by all directives and reads
//! the directive anyway, from what was written.

use std::ops::Range;

use rinx_ast::{Diagnostic, DiagnosticCode, SourceFormat, Span};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;

use super::invocation::{DirectiveInvocation, DirectiveSource};
use super::options::{OptionLine, record_option_names};
use super::spec::{Arguments, ContentRule, DirectiveSpec};

/// A directive's block as the reader of its syntax split it, before anything
/// is checked: what a [`DirectiveInvocation`] is made of.
///
/// Every index counts [`Self::lines`], the block's index space (see
/// [`DirectiveInvocation`]).
pub(in crate::directives) struct SplitBlock<'a> {
    /// The whole line the directive opens on.
    pub(in crate::directives) span: Option<Span>,
    pub(in crate::directives) lines: Vec<String>,
    /// The line the directive opens on, counted where it stands.
    pub(in crate::directives) first_line: usize,
    /// The column of that line the text beside the name starts at.
    pub(in crate::directives) argument_column: usize,
    /// The characters taken off each line below it.
    pub(in crate::directives) indent: usize,
    pub(in crate::directives) argument_lines: Range<usize>,
    pub(in crate::directives) options: Vec<OptionLine>,
    pub(in crate::directives) option_lines: Range<usize>,
    pub(in crate::directives) content_start: usize,
    pub(in crate::directives) source: DirectiveSource<'a>,
}

/// The invocation of the directive called `name` that `block` was read from,
/// reporting where it does not have the shape `spec` gives it. Without a spec,
/// nothing is checked and the argument is one text.
///
/// `ctx` is the context the directive stands in. The context of its block is
/// made of it here, so that no reader can let section titles or document
/// metadata into a directive's content.
pub(in crate::directives) fn invoke_directive<'a, 'c>(
    name: &'a str,
    spec: Option<&DirectiveSpec<'_>>,
    mut block: SplitBlock<'a>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'c>,
) -> DirectiveInvocation<'a, 'c> {
    let block_ctx = ctx
        .hanging(block.first_line, block.argument_column, block.indent)
        .without_section_titles()
        .without_heading_offset()
        .outside_example_pair();
    record_option_names(&block.options, &block_ctx);
    let argument = block.lines[block.argument_lines.clone()].join("\n");
    let arguments = if let Some(spec) = spec {
        // docutils lowers an option's name.
        for option in &mut block.options {
            if let Some(spelling) = spec.option_spelling(&option.name) {
                option.name = spelling.to_string();
            }
        }
        let arguments = read_arguments(&argument, spec.arguments, name, block.span, diagnostics);
        match spec.content {
            ContentRule::Refused => {
                let refused = RefusedContent {
                    directive: name,
                    hint: spec.content_hint,
                };
                report_content(
                    &block.lines,
                    block.argument_lines.start,
                    block.content_start,
                    &refused,
                    &block_ctx,
                    diagnostics,
                );
            }
            ContentRule::Required | ContentRule::Optional => {}
        }
        arguments
    } else if argument.is_empty() {
        Vec::new()
    } else {
        vec![argument]
    };
    let invocation = DirectiveInvocation {
        name,
        span: block.span,
        arguments,
        argument_lines: block.argument_lines,
        options: block.options,
        lines: block.lines,
        ctx: block_ctx,
        content_start: block.content_start,
        option_lines: block.option_lines,
        enclosing_titles: ctx.section_titles(),
        enclosing_head: ctx.document_head(),
        enclosing_pair: ctx.example_pair(),
        source: block.source,
    };
    let needs_content = spec.is_some_and(|spec| spec.content == ContentRule::Required);
    if needs_content && !invocation.has_content() {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::DirectiveMissingContent,
            missing_content_message(name),
            invocation.span,
        ));
    }
    invocation
}

/// What is said of the directive `name` written without the content it needs,
/// by the report and by an error block standing for it.
pub(in crate::directives) fn missing_content_message(name: &str) -> String {
    format!("{name}: content required, none supplied")
}

/// Splits `text` into `shape`'s arguments, as `parse_directive_arguments`
/// does, reporting too few or too many.
fn read_arguments(
    text: &str,
    shape: Arguments,
    name: &str,
    span: Option<Span>,
    diagnostics: &mut Diagnostics,
) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let accepted = shape.required + shape.optional;
    if words.len() < shape.required {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::DirectiveMissingArgument,
            format!(
                "{name}: {} argument(s) required, {} supplied",
                shape.required,
                words.len()
            ),
            span,
        ));
    }
    if words.len() <= accepted {
        return words.into_iter().map(str::to_string).collect();
    }
    if shape.final_whitespace {
        return split_keeping_rest(text, accepted);
    }
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::DirectiveTooManyArguments,
        format!(
            "{name}: maximum {accepted} argument(s) allowed, {} supplied; ignoring '{}'",
            words.len(),
            words[accepted..].join(" ")
        ),
        span,
    ));
    words[..accepted]
        .iter()
        .map(|word| (*word).to_string())
        .collect()
}

/// `text` split into `count` arguments, the last keeping the rest — Python's
/// `text.split(None, count - 1)`.
fn split_keeping_rest(text: &str, count: usize) -> Vec<String> {
    let mut arguments = Vec::with_capacity(count);
    let mut rest = text.trim_start();
    while arguments.len() + 1 < count {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        arguments.push(rest[..end].to_string());
        rest = rest[end..].trim_start();
    }
    arguments.push(rest.trim_end().to_string());
    arguments
}

/// A directive refusing content, and what it suggests instead.
struct RefusedContent<'a> {
    /// The name, as written.
    directive: &'a str,
    /// What to write instead.
    hint: Option<&'a str>,
}

/// Reports the content of a directive taking none, from `start` on. The line it
/// opens on is that at `opening`.
fn report_content(
    lines: &[String],
    opening: usize,
    start: usize,
    refused: &RefusedContent<'_>,
    ctx: &ParseCtx<'_>,
    diagnostics: &mut Diagnostics,
) {
    let Some(line) = lines.get(start).filter(|line| !line.trim().is_empty()) else {
        return;
    };
    let name = refused.directive;
    let refusal = if start == opening {
        let end = match ctx.format() {
            SourceFormat::Rst => "'::'",
            SourceFormat::Markdown => "name",
        };
        format!("{name}: takes no argument or content, but '{line}' follows the {end}")
    } else {
        format!("{name}: takes no content")
    };
    let message = match refused.hint {
        Some(hint) => format!("{refusal}; {hint}"),
        None => refusal,
    };
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::DirectiveContentNotPermitted,
        message,
        ctx.line_span(start, line),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::SectionTitles;
    use crate::directives::rst_block::option_line;
    use crate::directives::spec::OptionSet;
    use rinx_ast::{Domain, Position};

    #[test]
    fn test_split_keeping_rest_splits_off_all_but_the_last_argument() {
        // Given / When / Then — Python's `str.split(None, 1)`
        assert_eq!(split_keeping_rest("  a b  c ", 2), ["a", "b  c"]);
        assert_eq!(split_keeping_rest("a", 1), ["a"]);
    }

    /// A block of `lines` whose first is its argument and whose last is its
    /// content, with an option called `CLASS`.
    fn block(lines: &[&str]) -> SplitBlock<'static> {
        SplitBlock {
            span: None,
            lines: lines.iter().map(ToString::to_string).collect(),
            argument_lines: 0..1,
            options: vec![option_line("CLASS", "a")],
            option_lines: 1..1,
            content_start: lines.len() - 1,
            first_line: 0,
            argument_column: 0,
            indent: 0,
            source: DirectiveSource::new(&[]),
        }
    }

    #[test]
    fn test_invoke_directive_holds_a_block_to_its_spec() {
        // Given — a directive of one word and no content
        let options = [crate::directives::spec::OptionSpec {
            name: "class",
            aliases: &[],
            value: crate::directives::spec::OptionValue::Text,
            doc: "",
            support: crate::directives::spec::OptionSupport::Supported,
            only_in: None,
        }];
        let spec = DirectiveSpec {
            names: &["x"],
            doc: "A test directive.",
            arguments: Arguments::ONE_WORD,
            content: ContentRule::Refused,
            content_hint: None,
            options: OptionSet {
                own: &options,
                shared: &[],
            },
            accepts_further: false,
        };
        let ctx = ParseCtx::with_domain(Domain::Py);
        let mut diagnostics = Diagnostics::default();
        let block = block(&["a b", "text"]);

        // When
        let invocation = invoke_directive("x", Some(&spec), block, &mut diagnostics, &ctx);

        // Then
        assert_eq!(invocation.arguments, ["a"]);
        assert_eq!(invocation.options[0].name, "class");
        let codes: Vec<_> = diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(
            codes,
            [
                DiagnosticCode::DirectiveTooManyArguments,
                DiagnosticCode::DirectiveContentNotPermitted
            ]
        );
    }

    #[test]
    fn test_invoke_directive_checks_nothing_without_a_spec() {
        for (argument, arguments) in [("a b", vec!["a b"]), ("", vec![])] {
            // Given
            let ctx = ParseCtx::with_domain(Domain::Py);
            let mut diagnostics = Diagnostics::default();
            let block = block(&[argument, "text"]);

            // When
            let invocation = invoke_directive("x", None, block, &mut diagnostics, &ctx);

            // Then
            assert_eq!(invocation.arguments, arguments);
            assert_eq!(invocation.options[0].name, "CLASS");
            assert!(diagnostics.is_empty());
        }
    }

    #[test]
    fn test_invoke_directive_forbids_titles_in_the_block_and_keeps_what_was_outside() {
        for (outer, enclosing) in [
            (ParseCtx::with_domain(Domain::Py), SectionTitles::Allowed),
            (
                ParseCtx::with_domain(Domain::Py).without_section_titles(),
                SectionTitles::Forbidden,
            ),
        ] {
            // Given
            let block = SplitBlock {
                first_line: 4,
                argument_column: 8,
                indent: 2,
                ..block(&["a", "text"])
            };

            // When
            let invocation =
                invoke_directive("x", None, block, &mut Diagnostics::default(), &outer);

            // Then
            assert_eq!(invocation.ctx.section_titles(), SectionTitles::Forbidden);
            assert_eq!(invocation.enclosing_titles, enclosing);
            let position = |line, column| invocation.ctx.position(line, column).unwrap().position;
            assert_eq!(position(0, 0), Position::new(5, 9));
            assert_eq!(position(1, 0), Position::new(6, 3));
        }
    }

    #[test]
    fn test_a_directive_needing_content_is_reported_without_any() {
        // Given — in both syntaxes, every directive the reference refuses empty
        let admonitions = [
            "attention",
            "caution",
            "danger",
            "error",
            "hint",
            "important",
            "note",
            "tip",
            "warning",
        ];
        let others = [
            "seealso",
            "admonition",
            "grid",
            "code",
            "table",
            "list-table",
        ];
        for name in admonitions.iter().chain(&others) {
            let argument = if *name == "admonition" { " T" } else { "" };
            let rst = format!("Intro.\n\n.. {name}::{argument}\n   :class: x\n\nAfter.\n");
            let markdown = format!("Intro.\n\n```{{{name}}}{argument}\n:class: x\n\n```\n");
            for (path, input) in [("a.rst", rst), ("a.md", markdown)] {
                // When
                let found = crate::parse_document(path, &input).diagnostics;

                // Then — once, on the directive's line
                let reported: Vec<_> = found
                    .iter()
                    .filter(|d| d.code != DiagnosticCode::DirectiveUnknownOption)
                    .map(|d| (d.code, d.span.map(|span| span.start.line)))
                    .collect();
                assert_eq!(
                    reported,
                    [(DiagnosticCode::DirectiveMissingContent, Some(3))],
                    "{path} {name}"
                );
            }
        }
    }

    #[test]
    fn test_any_written_line_is_content() {
        // Given — a comment, text beside the name, and a directive needing none
        for (path, input) in [
            ("a.rst", ".. note::\n\n   .. just a comment\n"),
            ("a.rst", ".. note:: Beside the name.\n"),
            ("a.rst", ".. seealso::\n   Below it.\n"),
            ("a.rst", ".. |x| replace:: y\n"),
            ("a.rst", ".. code-block:: python\n"),
            ("a.rst", ".. dropdown:: T\n"),
            ("a.md", "```{note}\n% a comment\n```\n"),
            ("a.md", "```{note} Beside the name.\n:class: x\n```\n"),
        ] {
            // When
            let found = crate::parse_document(path, input).diagnostics;

            // Then
            assert!(
                !found
                    .iter()
                    .any(|d| d.code == DiagnosticCode::DirectiveMissingContent),
                "{input}: {found:?}"
            );
        }
    }

    #[test]
    fn test_a_substitution_without_its_text_is_reported_once() {
        // Given
        let input = "Intro.\n\n.. |x| replace::\n";

        // When
        let found = crate::parse_document("a.rst", input).diagnostics;

        // Then
        let codes: Vec<_> = found.iter().map(|d| d.code).collect();
        assert_eq!(codes, [DiagnosticCode::DirectiveMissingContent]);
    }
}
