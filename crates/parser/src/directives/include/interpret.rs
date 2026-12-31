//! Reading the file an include names, and parsing it or showing it.

use rinx_ast::{
    CodeBlock, CodeBlockSource, CodeLanguage, DiagnosticCode, Directive, Node, SourceFormat, Span,
};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::code_block::{ClippedText, check_encoding};
use crate::directives::error_node::{malformed_directive, malformed_node};
use crate::directives::invocation::{DirectiveInvocation, ParseState};
use crate::directives::options::DirectiveOptions;
use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec};
use crate::include_stack::{IncludedPart, find_include_cycle};
use crate::section_levels::SectionLevels;
use crate::tab_expansion::{TabExpansion, TabWidth, expand_tabs};

use super::fragment::{Fragment, parse_fragment};
use super::options::{IncludeOption, IncludeOptions, parse_options};

/// The directive name, used throughout this module's diagnostics.
pub(super) const DIRECTIVE: &str = "include";

/// How deep a chain of includes the parser will follow.
///
/// Well past anything a real document nests — shared fragments are two or
/// three deep at most — so hitting it means something is wrong that a cycle
/// check did not catch, such as a directory of files each including the next,
/// or a file including one part of itself after another. A limit rather than
/// unbounded recursion because the parser must not be able to overflow its
/// stack on an input it was handed.
pub(super) const MAX_DEPTH: usize = 16;

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const SPEC: DirectiveSpec = DirectiveSpec {
    names: &["include"],
    doc: "Splices the text of another file in where it stands.",
    arguments: Arguments::ONE_TEXT,
    content: ContentRule::Refused,
    content_hint: None,
    options: <IncludeOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// Interprets `.. include::`, splicing the file's nodes in where it stands.
pub(in crate::directives) fn interpret_include(
    input: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<rinx_ast::Node> {
    parse_include(input, state.section_levels, state.diagnostics)
}

/// Parses a `.. include::`, returning the nodes its file contributed.
///
/// Returns a single degraded [`Node::Directive`] holding
/// [`rinx_ast::Directive::Malformed`] when the file could not be read
/// or the selection matched nothing, having reported why — the parser stays
/// resilient, and the `parse` subcommand turns the loader's recorded failure
/// into a failed build.
fn parse_include(
    invocation: &DirectiveInvocation<'_, '_>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
) -> Vec<Node> {
    let argument = invocation.argument(0);
    // A splice: its titles are allowed where the directive stands.
    let content = invocation.spliced_content();
    let ctx = &content.ctx;
    // The marker line: every problem with the directive as a whole is
    // reported there, and it is the line an editor points at when the
    // included file holds a problem.
    let span = invocation.span;

    let path = argument.trim();
    if path.is_empty() {
        // The reader has reported the missing argument.
        return vec![Node::directive(malformed_node(
            invocation,
            format!("{DIRECTIVE}: needs the path of a file to include"),
        ))];
    }

    let options = parse_options(&invocation.options, diagnostics, &invocation.ctx);

    // Nothing in a file that is only shown is parsed, so it neither nests nor
    // repeats, and a file may show itself.
    let shown = options.literal || options.code.is_some();
    if !shown {
        ctx.note_included(path, ctx.current_file());
    }
    if !check_encoding(options.encoding.as_deref(), DIRECTIVE, diagnostics, span) {
        return vec![contributed_nothing(invocation)];
    }
    if !shown && ctx.include_stack().len() >= MAX_DEPTH {
        return vec![malformed(
            invocation,
            DiagnosticCode::IncludeDepthExceeded,
            format!(
                "{DIRECTIVE}: includes nested more than {MAX_DEPTH} deep; \
                 '{path}' was not read"
            ),
            diagnostics,
        )];
    }

    let file = match ctx.load_file(path, ctx.current_file()) {
        Ok(file) => file,
        Err(message) => {
            return vec![malformed(
                invocation,
                DiagnosticCode::IncludeFileUnreadable,
                format!("{DIRECTIVE}: {message}"),
                diagnostics,
            )];
        }
    };

    // Asked before anything looks at the file's text, which may be as long as
    // the include is repeated in it.
    let part = IncludedPart {
        file: file.id.clone(),
        clip: options.clip.clone(),
    };
    if !shown && let Some(problem) = refuse_open_part(&part, path, ctx) {
        return vec![malformed(
            invocation,
            DiagnosticCode::IncludeCycle,
            format!("{DIRECTIVE}: {problem}"),
            diagnostics,
        )];
    }

    // The file is searched as it was written and only the selected part's tabs
    // are expanded, in docutils' order: a marker is compared with the file's
    // own tabs. Sphinx's `.. literalinclude::` does it the other way round.
    let Some(ClippedText {
        text: selected,
        lines_above,
        characters_before,
    }) = options.clip.apply(&file.text, DIRECTIVE, diagnostics, span)
    else {
        return vec![contributed_nothing(invocation)];
    };
    // docutils keeps the tabs of a file shown under a negative width; one it
    // parses has them expanded whatever the width.
    if shown && options.tab_width.is_some_and(i32::is_negative) {
        return vec![Node::directive(as_code_block(&options, selected, span))];
    }
    let width = options
        .tab_width
        .map_or(TabWidth::DEFAULT, TabWidth::from_option);
    // The tabs' places are kept, so a position inside the fragment is still
    // told in the file's own characters. A tab in Markdown stays one.
    let expansion = if shown || options.format_in(ctx) == SourceFormat::Rst {
        expand_tabs(selected, width)
    } else {
        TabExpansion::unchanged(selected)
    };
    let expansion = expansion.moved_to(lines_above, characters_before);
    if shown {
        let block = as_code_block(&options, &expansion.text, span);
        return vec![Node::directive(block)];
    }

    if !diagnostics.spend_include_budget(&part.file, selected.len()) {
        return vec![malformed(
            invocation,
            DiagnosticCode::IncludeTotalExceeded,
            format!(
                "{DIRECTIVE}: files included repeatedly add up to too much text; \
                 '{path}' was not included"
            ),
            diagnostics,
        )];
    }

    let fragment = Fragment {
        part,
        text: expansion,
        lines_above,
        directive: span,
    };
    parse_fragment(&fragment, &options, section_levels, diagnostics, ctx)
}

/// Why `part`, which the include of `path` names, must not be parsed: the
/// include is written in that very part. `None` when it is not.
pub(super) fn refuse_open_part(
    part: &IncludedPart,
    path: &str,
    ctx: &ParseCtx<'_>,
) -> Option<String> {
    let document = ctx.document_id();
    let chain = find_include_cycle(document.as_deref(), ctx.include_stack(), part)?;
    Some(format!("'{path}' includes itself: {chain}"))
}

/// The node a `:literal:` or `:code:` include produces: the file's text shown
/// verbatim rather than parsed.
///
/// Both lower to the same [`Directive::CodeBlock`] `.. literalinclude::` does,
/// which is what they are — docutils simply spells the same intent as an
/// option on `.. include::` rather than as a directive of its own.
///
/// Leading blank lines, such as the rest of a `.. BEGIN` marker's line, are
/// dropped only from code in a named language, where docutils' highlighter
/// does so.
fn as_code_block(options: &IncludeOptions, content: &str, span: Option<Span>) -> Directive {
    let language = options.code.as_deref().filter(|name| !name.is_empty());
    let content = if language.is_some() {
        content.trim_start_matches('\n')
    } else {
        content
    };
    Directive::CodeBlock(CodeBlock {
        source: CodeBlockSource::LiteralInclude,
        language: language.map_or(CodeLanguage::Inherit, CodeLanguage::parse),
        content: content.trim_end_matches('\n').to_string(),
        caption: None,
        name: options.name.clone(),
        classes: options.classes.clone(),
        linenos: options.number_lines.is_some(),
        lineno_start: options.number_lines.and_then(|numbering| numbering.0),
        emphasize_lines: Vec::new(),
        force: false,
        span,
    })
}

/// The degraded node for an include that produced nothing, reporting `code`
/// and `message` as the reason.
fn malformed(
    invocation: &DirectiveInvocation<'_, '_>,
    code: DiagnosticCode,
    message: String,
    diagnostics: &mut Diagnostics,
) -> Node {
    Node::directive(malformed_directive(invocation, code, message, diagnostics))
}

/// The degraded node for an include whose reason a shared checker
/// (`check_encoding`, [`Clip::apply`]) has already reported — see
/// [`malformed_node`]'s own doc comment for why this second spelling exists.
fn contributed_nothing(invocation: &DirectiveInvocation<'_, '_>) -> Node {
    Node::directive(malformed_node(
        invocation,
        format!(
            "{DIRECTIVE}: '{}' contributed no content",
            invocation.argument(0).trim()
        ),
    ))
}
