//! The options `.. include::` takes.

use rinx_ast::{Named, TargetName};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::code_block::{Clip, LineNumbering};
use crate::directives::conflicting_options::{ConflictingPair, drop_conflicting_options};
use crate::directives::option_value::{Classes, NonEmptyMultilineText};
use crate::directives::options::{OptionLine, classify_options, directive_options};

use super::interpret::DIRECTIVE;

/// The options that contradict each other. docutils shows a file given both
/// as a plain literal block, without a word on the `:code:`.
const CONFLICTING_OPTIONS: &[ConflictingPair] = &[ConflictingPair {
    kept: "literal",
    ignored: "code",
}];

/// The options `.. include::` accepts, as written.
#[derive(Default)]
pub(super) struct IncludeOptions {
    pub(super) encoding: Option<String>,
    pub(super) tab_width: Option<i32>,
    pub(super) literal: bool,
    pub(super) code: Option<String>,
    pub(super) number_lines: Option<LineNumbering>,
    pub(super) classes: Vec<String>,
    pub(super) name: Option<Named<TargetName>>,
    pub(super) clip: Clip,
}

directive_options! {
    /// The options `.. include::` takes: docutils' twelve.
    pub(super) enum IncludeOption {
        /// `:encoding:`.
        Encoding(String) => (["encoding"], "The file's text encoding."),
        /// `:literal:`.
        Literal => (["literal"], Flag, "Shows the file as a literal block rather than parsing it."),
        /// `:code:`.
        Code(String) => (["code"], "Shows the file as a code block, in the language given."),
        /// `:number-lines:`.
        NumberLines(LineNumbering) => (["number-lines"], CodeBlockInvalidInteger, "Numbers the lines of a code block, from the number given if any."),
        /// `:class:`.
        Class(Classes) => (["class"], "Classes for a literal or code block."),
        /// `:name:`.
        Name(Named<TargetName>) => (["name"], "A label to reference a literal or code block by."),
        /// `:start-after:`.
        StartAfter(NonEmptyMultilineText) => (["start-after"], "Includes the file from right after the first place holding this text."),
        /// `:end-before:`.
        EndBefore(NonEmptyMultilineText) => (["end-before"], "Includes the file up to the next place holding this text."),
        /// `:start-line:`.
        StartLine(i32) => (["start-line"], IncludeInvalidLineRange, "The first line included, counted from zero, or from the end if negative."),
        /// `:end-line:`.
        EndLine(i32) => (["end-line"], IncludeInvalidLineRange, "The line the inclusion stops before, counted from zero, or from the end if negative."),
        /// `:tab-width:`.
        TabWidth(i32) => (["tab-width"], IncludeInvalidTabWidth, "How many columns apart the tab stops are; 8 unless written."),
        _ => (["parser"], Text, "The parser the file is read with."),
    }
}

/// Consumes the options this directive knows, returning them with the lines it
/// did not recognize.
pub(super) fn parse_options(
    option_lines: &[OptionLine],
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> IncludeOptions {
    let mut options = IncludeOptions::default();
    let written = classify_options::<IncludeOption>(option_lines, DIRECTIVE, diagnostics, ctx);
    for (option, _) in
        drop_conflicting_options(written, CONFLICTING_OPTIONS, DIRECTIVE, diagnostics, ctx)
    {
        match option {
            IncludeOption::Encoding(encoding) => options.encoding = Some(encoding),
            IncludeOption::Literal => options.literal = true,
            IncludeOption::Code(language) => options.code = Some(language),
            IncludeOption::NumberLines(numbering) => options.number_lines = Some(numbering),
            IncludeOption::Class(classes) => options.classes = classes.0,
            IncludeOption::Name(name) => options.name = Some(name),
            IncludeOption::StartAfter(text) => options.clip.start_after = Some(text.0),
            IncludeOption::EndBefore(text) => options.clip.end_before = Some(text.0),
            IncludeOption::StartLine(index) => options.clip.start_line = Some(index),
            IncludeOption::EndLine(index) => options.clip.end_line = Some(index),
            IncludeOption::TabWidth(width) => options.tab_width = Some(width),
        }
    }
    options
}
