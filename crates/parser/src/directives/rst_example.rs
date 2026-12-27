//! `.. rst-example::` and `.. myst-example::` — markup shown as its source and
//! as what it renders to, written once.
//!
//! The names, the argument and `:output-prefix:`, `:class:` and `:name:` are
//! sphinx-immaterial's (`theme_result.py`). `.. rest-example::` is
//! sphinx-toolbox's name for the same construct (`rest_example.py`), whose
//! options shape the source block as they would a `.. code-block::`'s. Either
//! name takes either's options.
//!
//! The body is parsed as any container's is, without section titles: both
//! extensions read it with docutils' plain `nested_parse`. The name says which
//! markup it is in, also in a document of the other. The extensions would
//! parse it as the document is.

use rinx_ast::{
    CodeBlock, CodeBlockSource, CodeLanguage, Diagnostic, DiagnosticCode, Directive, InlineNode,
    Named, Node, RstExample, RstExampleSource, SourceFormat, TargetName,
};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::example_pair::ExamplePair;
use crate::section_levels::SectionLevels;

use super::body::DirectiveContent;
use super::code_block::{Dedent, apply_dedent, resolve_emphasize_lines};
use super::inline_text::{parse_option_text, parse_title_argument};
use super::invocation::{DirectiveInvocation, ParseState, single, unknown};
use super::option_value::{Classes, Located};
use super::options::{DirectiveOptions, OptionLine, classify_options, directive_options};
use super::spec::{Arguments, ContentRule, DirectiveSpec};

/// What an `:output-prefix:` without a value says, in sphinx-immaterial's
/// words.
const DEFAULT_OUTPUT_PREFIX: &str = "Which renders the following content:";

/// The language the source, written in `format`, is highlighted as.
const fn language(format: SourceFormat) -> &'static str {
    match format {
        SourceFormat::Rst => "rst",
        SourceFormat::Markdown => "markdown",
    }
}

directive_options! {
    /// The options `.. rst-example::` takes: sphinx-immaterial's three, then
    /// sphinx-toolbox's four.
    enum RstExampleOption {
        /// `:output-prefix:`.
        OutputPrefix => (["output-prefix"], Text, "Text between the source and the result, or a default one with no value."),
        /// `:class:`.
        Class(Classes) => (["class"], "Classes for the whole example."),
        /// `:name:`.
        Name(Named<TargetName>) => (["name"], "A label to reference the example by."),
        /// `:emphasize-lines:`.
        EmphasizeLines(Located<String>) => (["emphasize-lines"], "The lines of the source to emphasize, as numbers and ranges."),
        /// `:dedent:`.
        Dedent(Dedent) => (["dedent"], CodeBlockInvalidInteger, "Strips this much indentation from the source shown."),
        /// `:force:`.
        Force => (["force"], Flag, "Highlights the source even where it does not fit the language."),
        _ => (["tab-width"], Integer, "How wide a tab of the source is.", "tabs are always expanded to 8 columns"),
    }
}

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const SPEC: DirectiveSpec = DirectiveSpec {
    names: &["rst-example", "rest-example"],
    doc: "reStructuredText shown as its source and as what it renders to.",
    arguments: Arguments::OPTIONAL_TEXT,
    content: ContentRule::Optional,
    content_hint: None,
    options: <RstExampleOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// The entry of `.. myst-example::`, the same for Markdown.
pub(in crate::directives) const MYST_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["myst-example"],
    doc: "MyST Markdown shown as its source and as what it renders to.",
    ..SPEC
};

/// Interprets a directive of either entry, recording which was written.
pub(in crate::directives) fn interpret_rst_example(
    input: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<Node> {
    let Ok(source) = input.name.parse::<RstExampleSource>() else {
        return unknown(input, state);
    };
    match input.enclosing_pair {
        Some(pair) => {
            let example = parse_paired_source(source, input, pair, state);
            pair.add(example);
            Vec::new()
        }
        None => single(Directive::RstExample(Box::new(parse_rst_example(
            source,
            input,
            state.section_levels,
            state.diagnostics,
        )))),
    }
}

/// Parses a source of `pair`: what is about the example as a whole is reported,
/// since the `.. markup-example::` says it for both.
fn parse_paired_source(
    source: RstExampleSource,
    invocation: &DirectiveInvocation<'_, '_>,
    pair: &ExamplePair,
    state: &mut ParseState<'_>,
) -> RstExample {
    let ctx = &invocation.ctx;
    let (options, dropped) = read_options(invocation, state.diagnostics);
    let caption = invocation.argument_span().or(invocation.span);
    let has_caption = !invocation.argument_text().is_empty();
    let dropped = has_caption
        .then(|| ("the caption".to_string(), caption))
        .into_iter()
        .chain(
            dropped
                .into_iter()
                .map(|line| (format!("`:{}:`", line.name), line.span(ctx))),
        );
    for (what, span) in dropped {
        state.diagnostics.push(Diagnostic::at(
            DiagnosticCode::MarkupExampleMisplacedOption,
            format!(
                "{}: {what} belongs on the `{}` around it",
                invocation.name,
                ctx.directive("markup-example")
            ),
            span,
        ));
    }
    let (code, content) = read_source(source, invocation, &options, state.diagnostics);
    RstExample {
        source,
        code,
        output_prefix: None,
        classes: Vec::new(),
        name: None,
        body: parse_paired_body(source.format(), &content, pair, state),
        span: invocation.span,
    }
}

/// Parses the content of a source of `pair`. Only the result of the
/// reStructuredText is shown, so the Markdown leaves nothing in the document.
fn parse_paired_body(
    format: SourceFormat,
    content: &DirectiveContent<'_>,
    pair: &ExamplePair,
    state: &mut ParseState<'_>,
) -> Vec<Node> {
    if !pair.has_result() {
        return Vec::new();
    }
    match format {
        SourceFormat::Rst => content.parse_as(format, state.section_levels, state.diagnostics),
        SourceFormat::Markdown => pair.read_apart(&content.ctx, |section_levels| {
            content.parse_as(format, section_levels, state.diagnostics)
        }),
    }
}

/// The options of an example, read.
#[derive(Default)]
struct ExampleOptions {
    output_prefix: Option<Vec<InlineNode>>,
    classes: Vec<String>,
    name: Option<Named<TargetName>>,
    emphasize_lines: Option<Located<String>>,
    dedent: Option<Dedent>,
    force: bool,
}

/// Reads the options of `invocation`. Also gives back the lines of those about
/// the example as a whole, not about its source.
fn read_options<'i>(
    invocation: &'i DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) -> (ExampleOptions, Vec<&'i OptionLine>) {
    let ctx = &invocation.ctx;
    let mut options = ExampleOptions::default();
    let mut about_example = Vec::new();
    for (option, line) in
        classify_options::<RstExampleOption>(&invocation.options, invocation.name, diagnostics, ctx)
    {
        match option {
            RstExampleOption::OutputPrefix => {
                options.output_prefix = Some(parse_output_prefix(line, ctx));
                about_example.push(line);
            }
            RstExampleOption::Class(written) => {
                options.classes = written.0;
                about_example.push(line);
            }
            RstExampleOption::Name(written) => {
                options.name = Some(written);
                about_example.push(line);
            }
            RstExampleOption::EmphasizeLines(written) => options.emphasize_lines = Some(written),
            RstExampleOption::Dedent(written) => options.dedent = Some(written),
            RstExampleOption::Force => options.force = true,
        }
    }
    (options, about_example)
}

/// The text of an `:output-prefix:`, or the default one without a value.
pub(super) fn parse_output_prefix(line: &OptionLine, ctx: &ParseCtx<'_>) -> Vec<InlineNode> {
    parse_option_text(line, ctx)
        .unwrap_or_else(|| vec![InlineNode::Text(DEFAULT_OUTPUT_PREFIX.to_string())])
}

/// The source `invocation` shows, without a caption, and the content it is of.
fn read_source<'c>(
    source: RstExampleSource,
    invocation: &DirectiveInvocation<'_, 'c>,
    options: &ExampleOptions,
    diagnostics: &mut Diagnostics,
) -> (CodeBlock, DirectiveContent<'c>) {
    // A comment in the content would be shown with it.
    let content = invocation.content().without_suppression_sites();
    let written = apply_dedent(&content, options.dedent);
    let emphasize_lines = resolve_emphasize_lines(
        options.emphasize_lines.as_ref(),
        written.lines().count(),
        invocation.name,
        diagnostics,
    );
    let code = CodeBlock {
        source: CodeBlockSource::CodeBlock,
        language: CodeLanguage::parse(language(source.format())),
        content: written,
        caption: None,
        name: None,
        classes: Vec::new(),
        linenos: false,
        lineno_start: None,
        emphasize_lines,
        force: options.force,
        span: invocation.content_span(),
    };
    (code, content)
}

/// Parses any of the names, standing for itself.
fn parse_rst_example(
    source: RstExampleSource,
    invocation: &DirectiveInvocation<'_, '_>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
) -> RstExample {
    let (options, _) = read_options(invocation, diagnostics);
    let caption = parse_title_argument(invocation);
    let (code, content) = read_source(source, invocation, &options, diagnostics);
    RstExample {
        source,
        code: CodeBlock { caption, ..code },
        output_prefix: options.output_prefix,
        classes: options.classes,
        name: options.name,
        body: content.parse_as(source.format(), section_levels, diagnostics),
        span: invocation.span,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::inline_plain_text;

    /// The one example of `input`, with what the document reports.
    fn parse_example(input: &str) -> (RstExample, Vec<Diagnostic>) {
        parse_example_in("test.rst", input)
    }

    /// [`parse_example`] for the document at `path`.
    fn parse_example_in(path: &str, input: &str) -> (RstExample, Vec<Diagnostic>) {
        let document = crate::parse_document(path, input);
        let example = document
            .nodes
            .iter()
            .find_map(|node| match node {
                Node::Directive {
                    directive: Directive::RstExample(example),
                    ..
                } => Some((**example).clone()),
                _ => None,
            })
            .expect("an example");
        (example, document.diagnostics)
    }

    #[test]
    fn test_the_content_is_kept_as_written_and_parsed() {
        // Given
        let input = ".. rst-example::\n\n   .. note::\n\n      Some *prose*.\n";

        // When
        let (example, diagnostics) = parse_example(input);

        // Then
        assert_eq!(example.source, RstExampleSource::RstExample);
        assert_eq!(example.code.content, ".. note::\n\n   Some *prose*.");
        assert_eq!(example.code.language, CodeLanguage::parse("rst"));
        assert!(matches!(
            example.body.as_slice(),
            [Node::Directive {
                directive: Directive::Admonition { .. },
                ..
            }]
        ));
        assert_eq!(example.code.caption, None);
        assert_eq!(example.output_prefix, None);
        assert_eq!(diagnostics, []);
    }

    #[test]
    fn test_reads_the_caption_and_every_option() {
        // Given
        let input = ".. rst-example:: A *note*\n\
             \x20  :output-prefix: Gives:\n\
             \x20  :class: one two\n\
             \x20  :name: the-example\n\
             \x20  :emphasize-lines: 2\n\
             \x20  :force:\n\
             \n\
             \x20  First.\n\
             \x20  Second.\n";

        // When
        let (example, diagnostics) = parse_example(input);

        // Then
        let caption = example.code.caption.expect("a caption");
        assert_eq!(inline_plain_text(&caption), "A note");
        let prefix = example.output_prefix.expect("a prefix");
        assert_eq!(inline_plain_text(&prefix), "Gives:");
        assert_eq!(example.classes, ["one", "two"]);
        assert_eq!(
            example.name.expect("a name").value(),
            &TargetName::new("the-example")
        );
        assert_eq!(example.code.name, None);
        assert_eq!(
            example.code.emphasize_lines,
            [std::num::NonZeroU32::new(2).unwrap()]
        );
        assert!(example.code.force);
        assert_eq!(diagnostics, []);
    }

    #[test]
    fn test_an_output_prefix_without_a_value_has_a_default() {
        // Given / When
        let (example, _) = parse_example(".. rst-example::\n   :output-prefix:\n\n   Text.\n");

        // Then
        assert_eq!(
            inline_plain_text(&example.output_prefix.expect("a prefix")),
            DEFAULT_OUTPUT_PREFIX
        );
    }

    #[test]
    fn test_a_dedent_changes_only_the_source_shown() {
        // Given
        let input = ".. rst-example::\n   :dedent: 3\n\n   * a\n\n     b\n";

        // When
        let (example, diagnostics) = parse_example(input);

        // Then
        assert_eq!(example.code.content, "* a\n\nb");
        assert_eq!(example.body.len(), 1);
        assert_eq!(diagnostics, []);
    }

    #[test]
    fn test_sphinx_toolbox_s_name_is_recorded() {
        // Given / When
        let (example, diagnostics) = parse_example(".. rest-example::\n\n   Text.\n");

        // Then
        assert_eq!(example.source, RstExampleSource::RestExample);
        assert_eq!(diagnostics, []);
    }

    #[test]
    fn test_a_finding_in_the_content_is_reported_once_at_its_own_line() {
        // Given
        let input = ".. rst-example::\n\n   Text.\n\n   .. nonesuch::\n";

        // When
        let (_, diagnostics) = parse_example(input);

        // Then
        let [finding] = diagnostics.as_slice() else {
            panic!("{diagnostics:?}");
        };
        assert_eq!(finding.code, DiagnosticCode::DirectiveUnknown);
        assert_eq!(finding.span.expect("a span").start.line, 5);
    }

    #[test]
    fn test_an_emphasized_line_the_source_lacks_is_reported() {
        // Given / When
        let (example, diagnostics) =
            parse_example(".. rst-example::\n   :emphasize-lines: 4\n\n   Text.\n");

        // Then
        assert_eq!(example.code.emphasize_lines, []);
        let codes: Vec<_> = diagnostics.iter().map(|finding| finding.code).collect();
        assert_eq!(codes, [DiagnosticCode::CodeBlockEmphasizeLinesInvalid]);
    }

    #[test]
    fn test_the_language_is_that_of_the_format() {
        // Given / When
        let languages = SourceFormat::ALL.map(language);

        // Then
        assert_eq!(languages, ["rst", "markdown"]);
    }

    #[test]
    fn test_a_myst_example_is_markdown_in_a_document_of_either_format() {
        // Given
        let content = "[site]: https://example.org\n\n**Go** to [it][site].";
        let rst = format!(
            ".. myst-example::\n\n   {}\n\nA [text][site].\n",
            content.replace("\n\n", "\n\n   ")
        );
        let markdown = format!("```{{myst-example}}\n{content}\n```\n");

        // When
        let (in_rst, of_rst) = parse_example(&rst);
        let (in_markdown, of_markdown) = parse_example_in("test.md", &markdown);

        // Then
        for example in [&in_rst, &in_markdown] {
            assert_eq!(example.source, RstExampleSource::MystExample);
            assert_eq!(example.code.content, content);
            assert_eq!(example.code.language, CodeLanguage::parse("markdown"));
            let [Node::Paragraph { content, .. }] = example.body.as_slice() else {
                panic!("{:?}", example.body);
            };
            assert_eq!(inline_plain_text(content), "Go to it.");
        }
        assert_eq!((of_rst, of_markdown), (Vec::new(), Vec::new()));
    }

    #[test]
    fn test_a_finding_in_markdown_in_rst_is_reported_at_its_own_place() {
        // Given
        let input = ".. myst-example::\n\n   ---\n   a: b\n\n   ```{nonesuch}\n   ```\n";

        // When
        let (_, diagnostics) = parse_example(input);

        // Then
        let [finding] = diagnostics.as_slice() else {
            panic!("{diagnostics:?}");
        };
        assert_eq!(finding.code, DiagnosticCode::DirectiveUnknown);
        let start = finding.span.expect("a span").start;
        assert_eq!((start.line, start.column), (6, 4));
    }
}
