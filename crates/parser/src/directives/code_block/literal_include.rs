//! `.. literalinclude::` — a code block whose text is read from a file.
//!
//! Lowers to the same [`Directive::CodeBlock`] the two inline directives
//! produce, because every option it adds is a *source transform*: by the time
//! parsing is done the file has been read, the lines selected, the tabs
//! expanded, the prologue and epilogue spliced on and the dedent applied.
//! What is left is content and presentation options, which is exactly what a
//! code block is. The renderer needs no knowledge of this directive at all.
//!
//! The option vocabulary is Sphinx's, shared with `.. code-block::` for the
//! presentation half ([`super::options`]); the selection half is
//! [`super::selection`]'s. What is left is here: naming a file, `:diff:`,
//! `:prepend:`/`:append:`, and `:lineno-match:`.

use crate::directives::invocation::{DirectiveInvocation, ParseState, single};
use crate::directives::spec::{Arguments, DirectiveSpec};
use std::num::NonZeroU32;

use rinx_ast::{
    CodeBlock, CodeBlockSource, CodeLanguage, Diagnostic, DiagnosticCode, Directive, InlineNode,
    Span,
};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::conflicting_options::{ConflictingPair, drop_conflicting_options};
use crate::directives::error_node::{malformed_directive, malformed_node};
use crate::directives::option_value::NonEmptyMultilineText;
use crate::directives::options::{
    DirectiveOptions, OptionLine, classify_options, directive_options,
};

use super::dedent::dedent_selected_lines;
use super::diff::unified_diff;
use super::emphasize::resolve_emphasize_lines;
use super::options::{
    CodeBlockOptions, CommonCodeOption, SphinxCodeOption, read_common_option, read_sphinx_option,
};
use super::selection::{LineSelection, check_encoding};
use crate::tab_expansion::{TabWidth, expand_tabs};

/// The directive name, used throughout this module's diagnostics.
const DIRECTIVE: &str = "literalinclude";

/// The options that contradict each other: Sphinx's
/// `LiteralIncludeReader.INVALID_OPTIONS_PAIR`, with which of the two applies.
///
/// **Deliberate deviation from Sphinx:** it shows nothing over such a pair.
/// A `:diff:` shows a patch, in which there is nothing left to select or to
/// number by the file, and `:lineno-match:` gives way to a number the author
/// typed and to added lines, which have no number in the file.
///
/// The `:diff:` rows come first, so an option it rules out is reported for it
/// rather than for an option it rules out as well.
const CONFLICTING_OPTIONS: &[ConflictingPair] = &[
    conflicting("diff", "pyobject"),
    conflicting("diff", "lineno-start"),
    conflicting("diff", "lineno-match"),
    conflicting("diff", "lines"),
    conflicting("diff", "start-after"),
    conflicting("diff", "end-before"),
    conflicting("diff", "start-at"),
    conflicting("diff", "end-at"),
    conflicting("lineno-start", "lineno-match"),
    conflicting("append", "lineno-match"),
    conflicting("prepend", "lineno-match"),
    conflicting("start-after", "start-at"),
    conflicting("end-before", "end-at"),
];

/// The pair of which `kept` applies and `ignored` does not.
const fn conflicting(kept: &'static str, ignored: &'static str) -> ConflictingPair {
    ConflictingPair { kept, ignored }
}

/// The options only this directive has, as written.
#[derive(Default)]
struct LiteralIncludeOptions {
    language: Option<String>,
    encoding: Option<String>,
    tab_width: Option<i32>,
    prepend: Option<String>,
    append: Option<String>,
    diff: Option<String>,
    lineno_match: bool,
    /// A `:caption:` written with no value, which means "use the filename".
    /// Distinct from an absent one, which means no caption at all.
    bare_caption: bool,
    pyobject: Option<String>,
    selection: LineSelection,
}

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const LITERAL_INCLUDE_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["literalinclude"],
    doc: "A code block read from a file.",
    arguments: Arguments::ONE_TEXT,
    takes_content: false,
    content_hint: None,
    options: <LiteralIncludeOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// Interprets `.. literalinclude::`.
pub(in crate::directives) fn interpret_literal_include(
    input: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<rinx_ast::Node> {
    single(parse_literal_include(input, state.diagnostics))
}

/// Parses a `.. literalinclude::` into a [`Directive::CodeBlock`], reading the
/// file it names through `ctx`.
///
/// Degrades to [`Directive::Malformed`] whenever the content cannot be
/// established — an unreadable file, a selection that matches nothing — having
/// reported why. The parser stays resilient, and the `parse` subcommand turns
/// the loader's recorded failure into a failed build.
pub(in crate::directives) fn parse_literal_include(
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) -> Directive {
    let argument = invocation.argument(0);
    let body_lines = invocation.source_body;
    let ctx = &invocation.ctx;
    let span = invocation.span;

    let path = argument.trim();
    if path.is_empty() {
        // The reader has reported the missing argument.
        return malformed_node(
            DIRECTIVE,
            argument,
            body_lines,
            format!("{DIRECTIVE}: needs the path of a file to show"),
        );
    }

    let (shared, own) = parse_options(&invocation.options, diagnostics, ctx);

    if own.pyobject.is_some() {
        return malformed_directive(
            DIRECTIVE,
            argument,
            body_lines,
            DiagnosticCode::LiteralIncludePyObjectUnsupported,
            format!(
                "{DIRECTIVE}: :pyobject: is unsupported; select the object's lines with \
                 :start-after:/:end-before: or :lines: instead"
            ),
            span,
            diagnostics,
        );
    }
    if !check_encoding(own.encoding.as_deref(), DIRECTIVE, diagnostics, span) {
        return showed_nothing(argument, body_lines);
    }

    let Some(read) = read_content(path, &own, diagnostics, ctx, span) else {
        return showed_nothing(argument, body_lines);
    };

    let lineno_start = resolve_lineno_start(&own, &read, shared.lineno_start, diagnostics, span);
    let content = dedent_selected_lines(read.text, shared.dedent);
    let content = splice(&own, content);

    let line_count = if content.is_empty() {
        0
    } else {
        content.split('\n').count()
    };
    let emphasize_lines = resolve_emphasize_lines(
        shared.emphasize_lines_raw.as_ref(),
        line_count,
        DIRECTIVE,
        diagnostics,
        ctx,
    );

    Directive::CodeBlock(CodeBlock {
        source: CodeBlockSource::LiteralInclude,
        // A `:diff:` is a patch whatever the file's own language is, so it
        // names its own rather than inheriting one that would mis-highlight it.
        language: if own.diff.is_some() {
            CodeLanguage::parse("diff")
        } else {
            own.language
                .as_deref()
                .map_or(CodeLanguage::Inherit, CodeLanguage::parse)
        },
        content,
        // **Deliberate deviation from Sphinx:** it parses the path as markup
        // too, which turns `foo_.py` into a reference to `foo`.
        caption: shared.caption.clone().or_else(|| {
            own.bare_caption
                .then(|| vec![InlineNode::Text(path.to_string())])
        }),
        name: shared.name.clone(),
        classes: shared.classes.clone(),
        linenos: shared.linenos || lineno_start.is_some(),
        lineno_start,
        emphasize_lines,
        force: shared.force,
        span,
    })
}

directive_options! {
    /// The options `.. literalinclude::` takes: Sphinx's twenty-one.
    enum LiteralIncludeOption {
        /// `:language:`.
        Language(String) => (["language"], "The language to highlight the file as."),
        /// `:encoding:`.
        Encoding(String) => (["encoding"], "The file's text encoding."),
        /// `:prepend:`.
        Prepend(NonEmptyMultilineText) => (["prepend"], "Lines shown before the file's."),
        /// `:append:`.
        Append(NonEmptyMultilineText) => (["append"], "Lines shown after the file's."),
        /// `:diff:`.
        Diff => (["diff"], Path, "A file to show the difference to, as a patch."),
        /// `:pyobject:`.
        PyObject(String) => (["pyobject"], "A Python object whose source is shown."),
        /// `:lineno-match:`.
        LinenoMatch => (["lineno-match"], Flag, "Numbers the lines as they are numbered in the file."),
        /// `:lines:`.
        Lines(String) => (["lines"], "The lines to show, as numbers and ranges, counted between the markers if any are given."),
        /// `:start-after:`.
        StartAfter(NonEmptyMultilineText) => (["start-after"], "Shows the file from below the first line holding this text."),
        /// `:end-before:`.
        EndBefore(NonEmptyMultilineText) => (["end-before"], "Shows the file up to above the next line holding this text."),
        /// `:start-at:`.
        StartAt(NonEmptyMultilineText) => (["start-at"], "Shows the file from the first line holding this text."),
        /// `:end-at:`.
        EndAt(NonEmptyMultilineText) => (["end-at"], "Shows the file up to the next line holding this text."),
        /// `:tab-width:`.
        TabWidth(i32) => (["tab-width"], IncludeInvalidTabWidth, "How many columns apart the tab stops are; tabs are kept unless written.");
        Common(CommonCodeOption),
        Sphinx(SphinxCodeOption),
    }
}

/// Reads the options of a `.. literalinclude::`: the ones it shares with
/// `.. code-block::` and its own, without those another one rules out.
fn parse_options(
    option_lines: &[OptionLine],
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> (CodeBlockOptions, LiteralIncludeOptions) {
    let mut shared = CodeBlockOptions::empty();
    let mut options = LiteralIncludeOptions::default();
    let written =
        classify_options::<LiteralIncludeOption>(option_lines, DIRECTIVE, diagnostics, ctx);
    for (option, line) in
        drop_conflicting_options(written, CONFLICTING_OPTIONS, DIRECTIVE, diagnostics, ctx)
    {
        match option {
            LiteralIncludeOption::Language(value) => options.language = Some(value),
            LiteralIncludeOption::Encoding(value) => options.encoding = Some(value),
            LiteralIncludeOption::Prepend(value) => options.prepend = Some(value.0),
            LiteralIncludeOption::Append(value) => options.append = Some(value.0),
            LiteralIncludeOption::Diff => options.diff = Some(line.value.clone()),
            LiteralIncludeOption::PyObject(value) => options.pyobject = Some(value),
            LiteralIncludeOption::LinenoMatch => options.lineno_match = true,
            LiteralIncludeOption::Lines(value) => options.selection.lines = Some(value),
            LiteralIncludeOption::StartAfter(text) => options.selection.start_after = Some(text.0),
            LiteralIncludeOption::EndBefore(text) => options.selection.end_before = Some(text.0),
            LiteralIncludeOption::StartAt(value) => options.selection.start_at = Some(value.0),
            LiteralIncludeOption::EndAt(value) => options.selection.end_at = Some(value.0),
            LiteralIncludeOption::TabWidth(width) => options.tab_width = Some(width),
            // A `:caption:` with no value means "the file's path".
            LiteralIncludeOption::Common(CommonCodeOption::Caption) if line.value.is_empty() => {
                options.bare_caption = true;
            }
            LiteralIncludeOption::Common(common) => {
                read_common_option(common, line, &mut shared, DIRECTIVE, diagnostics, ctx);
            }
            LiteralIncludeOption::Sphinx(sphinx) => {
                read_sphinx_option(sphinx, line, &mut shared, DIRECTIVE, diagnostics, ctx);
            }
        }
    }
    (shared, options)
}

/// What this directive read out of the file it named.
struct ReadContent {
    /// The text to show, before dedenting and splicing.
    text: String,
    /// The 1-based line, in the file, that `text` starts at — what
    /// `:lineno-match:` numbers from. `None` when there is no single such
    /// line: a `:diff:`, or a discontinuous `:lines:` selection.
    first_line: Option<NonZeroU32>,
}

/// The text this directive shows: the selected part of the named file, or the
/// patch between it and a `:diff:` file.
fn read_content(
    path: &str,
    options: &LiteralIncludeOptions,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
    span: Option<Span>,
) -> Option<ReadContent> {
    let file = match ctx.load_file(path, ctx.current_file()) {
        Ok(file) => file,
        Err(message) => {
            diagnostics.push(Diagnostic::at(
                DiagnosticCode::IncludeFileUnreadable,
                format!("{DIRECTIVE}: {message}"),
                span,
            ));
            return None;
        }
    };

    if let Some(other_path) = &options.diff {
        let other = match ctx.load_file(other_path, ctx.current_file()) {
            Ok(other) => other,
            Err(message) => {
                diagnostics.push(Diagnostic::at(
                    DiagnosticCode::LiteralIncludeDiffUnreadable,
                    format!("{DIRECTIVE}: :diff: {message}"),
                    span,
                ));
                return None;
            }
        };
        // Sphinx diffs *from* the `:diff:` file *to* the argument, so the
        // argument reads as "what the file looks like now".
        let old = with_tab_width(other.text, options.tab_width);
        let new = with_tab_width(file.text, options.tab_width);
        return Some(ReadContent {
            text: without_final_newline(unified_diff(&other.id, &old, &file.id, &new)),
            first_line: None,
        });
    }

    // Expanded before anything is selected, so a `:start-after:` is compared
    // with the expanded text: Sphinx expands while reading the file, where
    // docutils' `.. include::` expands what it selected.
    let text = with_tab_width(file.text, options.tab_width);
    if options.selection.is_empty() {
        return Some(ReadContent {
            text: without_final_newline(text),
            first_line: NonZeroU32::new(1),
        });
    }
    options
        .selection
        .apply(&text, DIRECTIVE, diagnostics, span)
        .map(|selected| ReadContent {
            text: selected.text,
            first_line: selected.first_line,
        })
}

/// `text` without the newline ending its last line, blank lines before it kept.
fn without_final_newline(mut text: String) -> String {
    if text.ends_with('\n') {
        text.pop();
    }
    text
}

/// A file's text with its tabs expanded to a `:tab-width:`, or as it is when
/// none was written.
fn with_tab_width(text: String, tab_width: Option<i32>) -> String {
    match tab_width {
        Some(width) => expand_tabs(&text, TabWidth::from_option(width))
            .text
            .into_owned(),
        None => text,
    }
}

/// Resolves `:lineno-match:` against the selection, or keeps an explicit
/// `:lineno-start:`; [`CONFLICTING_OPTIONS`] has left at most one of the two.
fn resolve_lineno_start(
    options: &LiteralIncludeOptions,
    read: &ReadContent,
    explicit: Option<NonZeroU32>,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) -> Option<NonZeroU32> {
    if !options.lineno_match {
        return explicit;
    }
    // A selection that is one contiguous run knows the line it began at; a
    // `:lines: 1,5` does not, and there is no honest number to invent for it.
    if read.first_line.is_none() {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::LiteralIncludeLinenoMatchUnusable,
            format!(
                "{DIRECTIVE}: :lineno-match: needs one continuous run of lines to number from, \
                 which a discontinuous :lines: does not give it"
            ),
            span,
        ));
    }
    read.first_line
}

/// Adds `:prepend:` above and `:append:` below the selected text.
fn splice(options: &LiteralIncludeOptions, content: String) -> String {
    let mut parts = Vec::new();
    if let Some(prologue) = &options.prepend {
        parts.push(prologue.clone());
    }
    parts.push(content);
    if let Some(epilogue) = &options.append {
        parts.push(epilogue.clone());
    }
    parts.join("\n")
}

/// The degraded node for a directive whose reason a shared checker
/// (`check_encoding`, `read_content`) has already reported — see
/// [`malformed_node`]'s doc comment for why that means this states the outcome
/// rather than restating the cause.
fn showed_nothing(argument: &str, body_lines: &[&str]) -> Directive {
    malformed_node(
        DIRECTIVE,
        argument,
        body_lines,
        format!("{DIRECTIVE}: '{}' could not be shown", argument.trim()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{LoadedFile, ParseFileLoader};
    use rinx_ast::{Domain, LanguageName};
    use std::collections::HashMap;

    /// An in-memory stand-in for the worker's filesystem loader.
    struct FakeFiles(HashMap<String, String>);

    impl FakeFiles {
        fn with(files: &[(&str, &str)]) -> Self {
            Self(
                files
                    .iter()
                    .map(|(path, text)| ((*path).to_string(), (*text).to_string()))
                    .collect(),
            )
        }
    }

    impl ParseFileLoader for FakeFiles {
        fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedFile, String> {
            self.0
                .get(path)
                .map(|text| LoadedFile {
                    id: path.to_string(),
                    text: text.clone(),
                })
                .ok_or_else(|| format!("cannot read '{path}': no such file"))
        }
    }

    const EXAMPLE: &str = "import os\n\n\ndef main():\n    return os.getcwd()\n";

    /// Parses a `.. literalinclude::` over a one-file fake filesystem.
    fn parse(argument: &str, body_lines: &[&str]) -> (Directive, Diagnostics) {
        parse_over(&[("example.py", EXAMPLE)], argument, body_lines)
    }

    /// The same, over whichever files a test needs.
    fn parse_over(
        files: &[(&str, &str)],
        argument: &str,
        body_lines: &[&str],
    ) -> (Directive, Diagnostics) {
        let loader = FakeFiles::with(files);
        let ctx = ParseCtx::new(Domain::Py, &loader);
        let mut diagnostics = Diagnostics::default();
        let invocation = crate::directives::reader::test_invocation(
            "literalinclude",
            &LITERAL_INCLUDE_SPEC,
            argument,
            body_lines,
            &mut diagnostics,
            &ctx,
        );
        let directive = parse_literal_include(&invocation, &mut diagnostics);
        (directive, diagnostics)
    }

    /// The block a successful parse produced.
    fn block(directive: Directive) -> CodeBlock {
        let Directive::CodeBlock(block) = directive else {
            panic!("Expected a CodeBlock, got {directive:?}");
        };
        block
    }

    fn codes(diagnostics: &Diagnostics) -> Vec<DiagnosticCode> {
        diagnostics.iter().map(|d| d.code).collect()
    }

    #[test]
    fn test_the_whole_file_is_shown_when_nothing_selects_part_of_it() {
        // Given / When
        let (directive, diagnostics) = parse("example.py", &[]);

        // Then
        assert_eq!(block(directive).content, EXAMPLE.trim_end_matches('\n'));
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_the_block_records_which_directive_wrote_it() {
        // Given / When
        let (directive, _) = parse("example.py", &[]);

        // Then
        assert_eq!(block(directive).source, CodeBlockSource::LiteralInclude);
    }

    #[test]
    fn test_a_missing_argument_is_reported() {
        // Given / When
        let (directive, diagnostics) = parse("", &[]);

        // Then
        assert!(matches!(directive, Directive::Malformed { .. }));
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::DirectiveMissingArgument]
        );
    }

    #[test]
    fn test_an_unreadable_file_is_reported_and_degrades_the_directive() {
        // Given a file that is not there — an undeclared `parse_data` entry
        let (directive, diagnostics) = parse("nowhere.py", &[]);

        // Then
        assert!(matches!(directive, Directive::Malformed { .. }));
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::IncludeFileUnreadable]
        );
        assert!(
            diagnostics[0].message.starts_with("literalinclude: "),
            "{}",
            diagnostics[0].message
        );
    }

    #[test]
    fn test_language_is_read_from_an_option_not_the_argument() {
        // Given — unlike `.. code-block::`, the argument is a path
        let (directive, _) = parse("example.py", &["   :language: python"]);

        // Then
        assert_eq!(
            block(directive).language,
            CodeLanguage::Named(LanguageName::new("python").expect("a known language"))
        );
    }

    #[test]
    fn test_no_language_option_inherits_from_the_enclosing_highlight() {
        // Given / When
        let (directive, _) = parse("example.py", &[]);

        // Then — the renderer resolves this against `.. highlight::`
        assert_eq!(block(directive).language, CodeLanguage::Inherit);
    }

    #[test]
    fn test_lines_selects_part_of_the_file() {
        // Given / When
        let (directive, _) = parse("example.py", &["   :lines: 4-5"]);

        // Then
        assert_eq!(
            block(directive).content,
            "def main():\n    return os.getcwd()"
        );
    }

    #[test]
    fn test_start_after_and_end_before_bracket_a_region() {
        // Given / When
        let (directive, _) = parse(
            "example.py",
            &["   :start-after: import os", "   :end-before: return"],
        );

        // Then — the blank lines between the marker and the def
        assert_eq!(block(directive).content, "\n\ndef main():");
    }

    #[test]
    fn test_without_final_newline_keeps_blank_lines() {
        // Given / When / Then
        assert_eq!(without_final_newline("a\n\n".to_string()), "a\n");
        assert_eq!(without_final_newline("a".to_string()), "a");
    }

    #[test]
    fn test_selected_lines_keep_their_indentation() {
        // Given an indented line and no `:dedent:`
        let (directive, _) = parse("example.py", &["   :lines: 5"]);

        // Then as Sphinx, which strips it only when asked to
        assert_eq!(block(directive).content, "    return os.getcwd()");
    }

    #[test]
    fn test_blank_lines_at_the_edges_of_a_selection_are_kept_and_counted() {
        // Given a selection starting and ending with a blank line
        let (directive, diagnostics) = parse_over(
            &[("f.txt", "MARK\n\nWanted.\n\nMARK\n")],
            "f.txt",
            &[
                "   :start-after: MARK",
                "   :end-before: MARK",
                "   :emphasize-lines: 2-3",
                "   :lineno-match:",
            ],
        );

        // Then the text stands at its line of the file
        assert_eq!(codes(&diagnostics), vec![]);
        let block = block(directive);
        assert_eq!(block.content, "\nWanted.\n");
        assert_eq!(block.lineno_start, NonZeroU32::new(2));
        assert_eq!(block.emphasize_lines.len(), 2);
    }

    #[test]
    fn test_lines_count_within_the_marked_region() {
        // Given `:lines:` beside the markers of a region
        let (directive, diagnostics) = parse(
            "example.py",
            &[
                "   :start-after: import",
                "   :end-before: return",
                "   :lines: 3",
                "   :lineno-match:",
            ],
        );

        // Then it is numbered by the file's line
        assert_eq!(codes(&diagnostics), vec![]);
        let block = block(directive);
        assert_eq!(block.content, "def main():");
        assert_eq!(block.lineno_start, NonZeroU32::new(4));
    }

    #[test]
    fn test_lines_past_the_end_are_reported_and_the_others_shown() {
        // Given / When
        let (directive, diagnostics) = parse("example.py", &["   :lines: 4-9"]);

        // Then as Sphinx, which warns and shows what there is
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::IncludeInvalidLineRange]
        );
        assert_eq!(
            block(directive).content,
            "def main():\n    return os.getcwd()"
        );
    }

    #[test]
    fn test_lineno_match_numbers_from_the_files_own_lines() {
        // Given / When
        let (directive, diagnostics) =
            parse("example.py", &["   :lines: 4-5", "   :lineno-match:"]);

        // Then — line 4 of the file is line 4 on the page
        let block = block(directive);
        assert_eq!(block.lineno_start, NonZeroU32::new(4));
        assert!(block.linenos, "a start implies numbering");
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_lineno_match_on_a_discontinuous_selection_is_reported() {
        // Given a selection with a gap, which has no single starting line
        let (directive, diagnostics) =
            parse("example.py", &["   :lines: 1,4", "   :lineno-match:"]);

        // Then — reported rather than silently numbering from one of the runs
        assert_eq!(block(directive).lineno_start, None);
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::LiteralIncludeLinenoMatchUnusable]
        );
    }

    #[test]
    fn test_an_explicit_lineno_start_wins_over_lineno_match() {
        // Given both, which say the same thing two ways
        let (directive, diagnostics) = parse(
            "example.py",
            &[
                "   :lines: 4-5",
                "   :lineno-match:",
                "   :lineno-start: 100",
            ],
        );

        // Then — an author who typed a number meant it
        assert_eq!(block(directive).lineno_start, NonZeroU32::new(100));
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::IncludeConflictingOptions]
        );
    }

    /// An option line writing `name` with a value that reads.
    fn option_line(name: &str) -> String {
        let value = match name {
            "lineno-match" => "",
            "lineno-start" => "7",
            "lines" => "4-5",
            "diff" => "example.py",
            "start-after" | "start-at" => "import",
            _ => "return",
        };
        format!("   :{name}: {value}")
    }

    #[test]
    fn test_every_conflicting_pair_is_reported_and_shown_as_the_kept_option_alone() {
        for ConflictingPair { kept, ignored } in CONFLICTING_OPTIONS {
            // Given
            let (kept_line, ignored_line) = (option_line(kept), option_line(ignored));
            let (alone, quiet) = parse("example.py", &[&kept_line]);
            assert_eq!(codes(&quiet), vec![], "{kept}");

            // When
            for lines in [[&kept_line, &ignored_line], [&ignored_line, &kept_line]] {
                let (directive, diagnostics) = parse("example.py", &lines.map(String::as_str));

                // Then
                assert_eq!(directive, alone, "{kept} and {ignored}");
                assert_eq!(
                    codes(&diagnostics),
                    vec![DiagnosticCode::IncludeConflictingOptions]
                );
                assert!(
                    diagnostics[0]
                        .message
                        .contains(&format!(":{kept}: and :{ignored}:")),
                    "{}",
                    diagnostics[0].message
                );
            }
        }
    }

    #[test]
    fn test_conflicting_options_are_options_of_the_directive() {
        for pair in CONFLICTING_OPTIONS {
            for name in [pair.kept, pair.ignored] {
                // Given / When / Then
                assert!(
                    LITERAL_INCLUDE_SPEC
                        .options
                        .iter()
                        .any(|option| option.is_spelled(name)),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn test_an_option_without_its_value_rules_nothing_out() {
        for name in [
            "start-after",
            "end-before",
            "start-at",
            "end-at",
            "prepend",
            "append",
        ] {
            // Given an option Sphinx requires a value for
            let empty = format!("   :{name}:");

            // When
            let (directive, diagnostics) = parse("example.py", &[&empty, "   :lineno-match:"]);

            // Then
            assert_eq!(
                codes(&diagnostics),
                vec![DiagnosticCode::DirectiveEmptyOptionValue]
            );
            let block = block(directive);
            assert_eq!(block.content, EXAMPLE.trim_end_matches('\n'));
            assert_eq!(block.lineno_start, NonZeroU32::new(1));
        }
    }

    #[test]
    fn test_a_bare_caption_defaults_to_the_filename() {
        // Given / When
        let (directive, _) = parse("example.py", &["   :caption:"]);

        // Then
        assert_eq!(
            block(directive)
                .caption
                .as_deref()
                .map(rinx_ast::inline_plain_text)
                .as_deref(),
            Some("example.py")
        );
    }

    #[test]
    fn test_a_file_name_shown_as_the_caption_is_no_markup() {
        // Given — a name that reads as a reference and holds an en dash
        let path = "foo_/a--b.py";

        // When
        let (directive, _) = parse_over(&[(path, "x = 1\n")], path, &["   :caption:"]);

        // Then
        assert_eq!(
            block(directive).caption,
            Some(vec![InlineNode::Text(path.to_string())])
        );
    }

    #[test]
    fn test_a_caption_with_a_value_keeps_that_value() {
        // Given / When
        let (directive, _) = parse("example.py", &["   :caption: The entry point"]);

        // Then
        assert_eq!(
            block(directive)
                .caption
                .as_deref()
                .map(rinx_ast::inline_plain_text)
                .as_deref(),
            Some("The entry point")
        );
    }

    #[test]
    fn test_prepend_and_append_wrap_the_selected_text() {
        // Given / When
        let (directive, _) = parse(
            "example.py",
            &[
                "   :lines: 4",
                "   :prepend: # before",
                "   :append: # after",
            ],
        );

        // Then
        assert_eq!(block(directive).content, "# before\ndef main():\n# after");
    }

    #[test]
    fn test_prepend_and_append_keep_the_line_breaks_of_their_values() {
        // Given / When
        let (directive, _) = parse(
            "example.py",
            &[
                "   :lines: 4",
                "   :prepend: # one",
                "      # two",
                "   :append:",
                "      if x:",
                "          y()",
            ],
        );

        // Then as Sphinx
        assert_eq!(
            block(directive).content,
            "# one\n# two\ndef main():\nif x:\n    y()"
        );
    }

    #[test]
    fn test_a_marker_over_two_lines_is_found_on_no_line() {
        for option in [":start-after:", ":start-at:", ":end-before:", ":end-at:"] {
            // Given a marker that joined with a space is the text of line 4
            let option = format!("   {option} def");

            // When
            let (_, diagnostics) = parse("example.py", &[&option, "      main"]);

            // Then as Sphinx, which searches line by line
            assert_eq!(
                codes(&diagnostics),
                vec![DiagnosticCode::IncludeTextNotFound]
            );
        }
    }

    #[test]
    fn test_dedent_is_applied_to_the_selected_text() {
        // Given the indented body of a function
        let (directive, _) = parse("example.py", &["   :lines: 5", "   :dedent: 4"]);

        // Then
        assert_eq!(block(directive).content, "return os.getcwd()");
    }

    #[test]
    fn test_with_tab_width_expands_only_when_a_width_was_written() {
        // Given / When / Then
        assert_eq!(with_tab_width("a\tb".to_string(), Some(4)), "a   b");
        assert_eq!(with_tab_width("a\tb".to_string(), None), "a\tb");
    }

    #[test]
    fn test_with_tab_width_of_zero_or_less_drops_the_tabs() {
        // Given / When / Then — as Sphinx, for a negative width too
        assert_eq!(with_tab_width("a\tb".to_string(), Some(0)), "ab");
        assert_eq!(with_tab_width("a\tb".to_string(), Some(-1)), "ab");
    }

    #[test]
    fn test_tab_width_expands_tabs_before_anything_else_sees_them() {
        // Given a file indented with tabs
        let (directive, _) = parse_over(
            &[("tabbed.py", "def f():\n\treturn 1\n")],
            "tabbed.py",
            &["   :tab-width: 4"],
        );

        // Then
        assert_eq!(block(directive).content, "def f():\n    return 1");
    }

    #[test]
    fn test_text_bounds_are_searched_in_the_expanded_text() {
        // Given a marker spelling the spaces the file's tab becomes — Sphinx
        // expands as it reads the file, unlike docutils' `.. include::`
        let (directive, diagnostics) = parse_over(
            &[("tabbed.py", "# BE\tGIN\nx\t= 1\n# E\tND\n")],
            "tabbed.py",
            &[
                "   :tab-width: 4",
                "   :start-after: BE    GIN",
                "   :end-before: E ND",
            ],
        );

        // Then
        assert!(diagnostics.is_empty(), "{:?}", codes(&diagnostics));
        assert_eq!(block(directive).content, "x   = 1");
    }

    #[test]
    fn test_tab_width_expands_the_tabs_of_both_files_of_a_diff() {
        // Given
        let (directive, _) = parse_over(
            &[("old.py", "a\tb\nx\tz\n"), ("new.py", "a\tb\nx\ty\n")],
            "new.py",
            &["   :diff: old.py", "   :tab-width: 4"],
        );

        // Then — as Sphinx, which expands before it compares
        assert_eq!(
            block(directive).content,
            "--- old.py\n+++ new.py\n@@ -1,2 +1,2 @@\n a   b\n-x   z\n+x   y"
        );
    }

    #[test]
    fn test_a_non_numeric_tab_width_is_reported() {
        // Given / When
        let (_, diagnostics) = parse("example.py", &["   :tab-width: wide"]);

        // Then
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::IncludeInvalidTabWidth]
        );
    }

    #[test]
    fn test_emphasize_lines_counts_the_selected_text_not_the_file() {
        // Given a two-line selection with its second line emphasized
        let (directive, diagnostics) =
            parse("example.py", &["   :lines: 4-5", "   :emphasize-lines: 2"]);

        // Then
        assert_eq!(
            block(directive).emphasize_lines,
            vec![NonZeroU32::new(2).unwrap()]
        );
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_a_diff_option_shows_a_patch_in_the_diff_language() {
        // Given two versions of a file
        let (directive, diagnostics) = parse_over(
            &[("old.py", "x = 1\n"), ("new.py", "x = 2\n")],
            "new.py",
            &["   :diff: old.py"],
        );

        // Then
        let block = block(directive);
        assert_eq!(
            block.language,
            CodeLanguage::Named(LanguageName::new("diff").expect("diff is a known language"))
        );
        assert!(block.content.contains("-x = 1"), "{}", block.content);
        assert!(block.content.contains("+x = 2"), "{}", block.content);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn test_an_unreadable_diff_file_is_reported_separately() {
        // Given — its own code, so a document can suppress one and not the other
        let (directive, diagnostics) = parse("example.py", &["   :diff: nowhere.py"]);

        // Then
        assert!(matches!(directive, Directive::Malformed { .. }));
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::LiteralIncludeDiffUnreadable]
        );
    }

    #[test]
    fn test_pyobject_is_refused_with_an_actionable_message() {
        // Given / When
        let (directive, diagnostics) = parse("example.py", &["   :pyobject: main"]);

        // Then — refused rather than ignored, so the page never quietly shows
        // the whole file where one function was meant
        assert!(matches!(directive, Directive::Malformed { .. }));
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::LiteralIncludePyObjectUnsupported]
        );
        assert!(
            diagnostics[0].message.contains(":start-after:"),
            "the message should name what to use instead: {}",
            diagnostics[0].message
        );
    }

    #[test]
    fn test_a_non_utf8_encoding_is_refused() {
        // Given / When
        let (directive, diagnostics) = parse("example.py", &["   :encoding: latin-1"]);

        // Then
        assert!(matches!(directive, Directive::Malformed { .. }));
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::IncludeEncodingUnsupported]
        );
    }

    #[test]
    fn test_an_unknown_option_is_reported_under_the_include_family() {
        // Given / When
        let (_, diagnostics) = parse("example.py", &["   :nonsense: 1"]);

        // Then
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::DirectiveUnknownOption]
        );
    }

    #[test]
    fn test_a_selection_matching_nothing_is_reported() {
        // Given a marker that is not in the file
        let (directive, diagnostics) = parse("example.py", &["   :start-after: nowhere"]);

        // Then
        assert!(matches!(directive, Directive::Malformed { .. }));
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::IncludeTextNotFound]
        );
    }

    #[test]
    fn test_name_and_class_are_read_from_the_shared_vocabulary() {
        // Given / When
        let (directive, _) = parse(
            "example.py",
            &["   :name: entry-point", "   :class: highlight-me"],
        );

        // Then
        let block = block(directive);
        assert!(block.name.is_some());
        assert_eq!(block.classes, vec!["highlight-me".to_string()]);
    }

    #[test]
    fn test_the_block_carries_a_span_for_render_time_diagnostics() {
        // Given / When
        let (directive, _) = parse("example.py", &["   :language: python"]);

        // Then — an unknown language is reported at render time against this
        assert!(block(directive).span.is_some());
    }

    #[test]
    fn test_a_refused_option_is_reported_on_the_marker_line() {
        // Given — no content, so nothing below the directive is its own
        let input = "Intro.\n\n.. literalinclude:: x.py\n   :pyobject: f\n";

        // When / Then — not on the option line
        assert_eq!(
            crate::diagnostics::lines_reported(
                input,
                DiagnosticCode::LiteralIncludePyObjectUnsupported
            ),
            [3]
        );
    }
}
