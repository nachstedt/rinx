//! `.. include::` — splicing another file's reStructuredText into this one.
//!
//! The only directive that yields *several* nodes, and that is the whole point
//! of it: an include is a source-level transclusion, not a container. Sections,
//! hyperlink targets, `.. toctree::` entries and index entries inside the
//! included file belong to the *including* document, exactly as if the author
//! had typed them. Wrapping the result in a node of its own would break every
//! one of those — section nesting first.
//!
//! That is also why inclusion happens here, while parsing, rather than being
//! left as a marker for a later phase to resolve. By the time the `.ast` is
//! written there is nothing left to say that the text came from elsewhere,
//! save the [`Span::file`](rinx_ast::Span::file) every node inside it
//! carries — which is what lets a diagnostic name the fragment rather than the
//! document, at parse time and at render time alike.
//!
//! The cost is that there is no cache firewall: an included file's bytes are
//! genuinely part of the including document, so editing it must re-parse and
//! re-render every page that includes it. That is correct rather than a gap.

use crate::directives::invocation::{DirectiveInvocation, ParseState};
use crate::directives::option_value::{Classes, NonEmptyMultilineText};
use crate::directives::spec::{Arguments, DirectiveSpec};
use std::borrow::Cow;

use rinx_ast::{
    CodeBlock, CodeBlockSource, CodeLanguage, DiagnosticCode, Directive, IncludeSite, Named, Node,
    SourceFormat, Span, TargetName,
};

use crate::blocks::parse_blocks;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::conflicting_options::{ConflictingPair, drop_conflicting_options};
use crate::directives::error_node::{malformed_directive, malformed_node};
use crate::directives::options::{
    DirectiveOptions, OptionLine, classify_options, directive_options,
};
use crate::document_head::DocumentHead;
use crate::include_stack::{IncludedPart, find_include_cycle};
use crate::section_levels::SectionLevels;

use super::code_block::{Clip, ClippedText, LineNumbering, check_encoding};
use crate::tab_expansion::{TabExpansion, TabWidth, expand_tabs};
use crate::vertical_whitespace::vertical_whitespace_as_spaces;

/// The directive name, used throughout this module's diagnostics.
const DIRECTIVE: &str = "include";

/// How deep a chain of includes the parser will follow.
///
/// Well past anything a real document nests — shared fragments are two or
/// three deep at most — so hitting it means something is wrong that a cycle
/// check did not catch, such as a directory of files each including the next,
/// or a file including one part of itself after another. A limit rather than
/// unbounded recursion because the parser must not be able to overflow its
/// stack on an input it was handed.
const MAX_DEPTH: usize = 16;

/// The options that contradict each other. docutils shows a file given both
/// as a plain literal block, without a word on the `:code:`.
const CONFLICTING_OPTIONS: &[ConflictingPair] = &[ConflictingPair {
    kept: "literal",
    ignored: "code",
}];

/// The options `.. include::` accepts, as written.
#[derive(Default)]
struct IncludeOptions {
    encoding: Option<String>,
    tab_width: Option<i32>,
    literal: bool,
    code: Option<String>,
    number_lines: Option<LineNumbering>,
    classes: Vec<String>,
    name: Option<Named<TargetName>>,
    clip: Clip,
}

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const SPEC: DirectiveSpec = DirectiveSpec {
    names: &["include"],
    doc: "Splices another file's reStructuredText in where it stands.",
    arguments: Arguments::ONE_TEXT,
    takes_content: false,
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
pub(in crate::directives) fn parse_include(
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

    if !check_encoding(options.encoding.as_deref(), DIRECTIVE, diagnostics, span) {
        return vec![contributed_nothing(invocation)];
    }
    // Nothing in a file that is only shown is parsed, so it neither nests nor
    // repeats, and a file may show itself.
    let shown = options.literal || options.code.is_some();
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
    let expansion = if shown || ctx.format() == SourceFormat::Rst {
        expand_tabs(selected, width)
    } else {
        TabExpansion::unchanged(selected)
    };
    let expansion = expansion.moved_to(lines_above, characters_before);
    if shown {
        let block = as_code_block(&options, &expansion.text, span);
        return vec![Node::directive(block)];
    }

    let part = IncludedPart {
        file: file.id,
        clip: options.clip,
    };
    if let Some((code, problem)) = refuse_repetition(&part, path, selected.len(), ctx, diagnostics)
    {
        return vec![malformed(
            invocation,
            code,
            format!("{DIRECTIVE}: {problem}"),
            diagnostics,
        )];
    }

    // The included text is parsed under a context that starts again at line 1
    // and stamps this file onto every span it builds, so a diagnostic from
    // inside the fragment names the fragment. `section_levels` is *not*
    // reset: an included section heading takes its level from the document's
    // own adornment sequence, which is what makes transclusion transparent.
    // A selection is rebased on the line it starts at, so a position inside it
    // is still a line of the file rather than of the selected part.
    let file_id = diagnostics.intern_source_file(&part.file);
    diagnostics.record_include_site(IncludeSite {
        directive: span,
        file: file_id,
    });
    let mut stack = ctx.include_stack().to_vec();
    stack.push(part.clone());
    let file_ctx = ctx
        .included(file_id, &part.file, &stack)
        .nested(lines_above, 0);
    let included_ctx = file_ctx.with_tab_columns(&expansion.columns);
    let discarding = DocumentHead::discarding();
    let (included_ctx, text) = match included_ctx.format() {
        SourceFormat::Rst => (included_ctx, vertical_whitespace_as_spaces(&expansion.text)),
        // As MyST-Parser does, which has front matter for whole documents only.
        SourceFormat::Markdown => (
            included_ctx.with_document_head(Some(&discarding)),
            Cow::Borrowed(expansion.text.as_ref()),
        ),
    };
    let lines: Vec<&str> = text.lines().collect();
    parse_blocks(&lines, section_levels, diagnostics, &included_ctx)
}

/// Why `part`, whose `length` bytes would be parsed, must not be included:
/// it repeats an include it is written in, or files are repeated without
/// end in sight. `None` when it may be, having counted it.
fn refuse_repetition(
    part: &IncludedPart,
    path: &str,
    length: usize,
    ctx: &ParseCtx<'_>,
    diagnostics: &mut Diagnostics,
) -> Option<(DiagnosticCode, String)> {
    let document = ctx.document_id();
    if let Some(chain) = find_include_cycle(document.as_deref(), ctx.include_stack(), part) {
        return Some((
            DiagnosticCode::IncludeCycle,
            format!("'{path}' includes itself: {chain}"),
        ));
    }
    if diagnostics.spend_include_budget(&part.file, length) {
        return None;
    }
    Some((
        DiagnosticCode::IncludeTotalExceeded,
        format!("files included repeatedly add up to too much text; '{path}' was not included"),
    ))
}

/// The node a `:literal:` or `:code:` include produces: the file's text shown
/// verbatim rather than parsed as reStructuredText.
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

directive_options! {
    /// The options `.. include::` takes: docutils' twelve.
    enum IncludeOption {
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
fn parse_options(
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{LoadedFile, ParseFileLoader};
    use rinx_ast::{Domain, FileId, InlineNode};
    use std::collections::HashMap;
    use std::num::NonZeroU32;

    /// An in-memory stand-in for the worker's filesystem loader.
    ///
    /// Resolution is deliberately trivial — the written path *is* the id — so
    /// these tests exercise this module's logic rather than the loader's path
    /// arithmetic, which `parse_files.rs` covers on its own.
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

        fn document_id(&self) -> Option<String> {
            Some("guide.rst".to_string())
        }
    }

    /// Parses a whole document through the public entry point, so the
    /// multi-node splice is exercised the way the block loop drives it.
    fn parse_document(files: &[(&str, &str)], rst: &str) -> rinx_ast::Document {
        let loader = FakeFiles::with(files);
        let ctx = ParseCtx::new(Domain::Py, &loader);
        crate::parse("guide.rst", rst, &ctx).document
    }

    /// Where the markup of [`parse_document`]'s document was written.
    fn parse_source_map(files: &[(&str, &str)], rst: &str) -> rinx_ast::SourceMap {
        let loader = FakeFiles::with(files);
        let ctx = ParseCtx::new(Domain::Py, &loader);
        crate::parse("guide.rst", rst, &ctx).source_map
    }

    fn codes(document: &rinx_ast::Document) -> Vec<DiagnosticCode> {
        document.diagnostics.iter().map(|d| d.code).collect()
    }

    /// The text of every paragraph in `nodes`, for asserting on spliced prose.
    fn paragraphs(nodes: &[Node]) -> Vec<String> {
        nodes
            .iter()
            .filter_map(|node| match node {
                Node::Paragraph {
                    content: inline, ..
                } => Some(
                    inline
                        .iter()
                        .map(|part| match part {
                            InlineNode::Text(text) => text.clone(),
                            other => format!("{other:?}"),
                        })
                        .collect::<String>(),
                ),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn test_an_included_paragraph_becomes_a_node_of_the_including_document() {
        // Given
        let document = parse_document(
            &[("shared.rst", "From the fragment.\n")],
            "Before.\n\n.. include:: shared.rst\n\nAfter.\n",
        );

        // Then — spliced in place, not wrapped in a container
        assert_eq!(
            paragraphs(&document.nodes),
            vec![
                "Before.".to_string(),
                "From the fragment.".to_string(),
                "After.".to_string()
            ]
        );
        assert!(document.diagnostics.is_empty());
    }

    #[test]
    fn test_an_included_block_keeps_the_lines_it_was_written_on_in_its_file() {
        // Given
        let loader = FakeFiles::with(&[("shared.rst", "\n\nFrom the fragment.\n")]);
        let ctx = ParseCtx::new(Domain::Py, &loader);

        // When
        let parsed = crate::parse("guide.rst", "Before.\n\n.. include:: shared.rst\n", &ctx);

        // Then — its own line of its own file, not the include's marker
        let spliced = &parsed.document.nodes[1];
        let lines = spliced
            .block()
            .and_then(|id| parsed.source_map.block_lines(id))
            .expect("the spliced paragraph is placed");
        assert_eq!(lines.start.line, 3);
        assert!(lines.file.is_some(), "{lines:?}");
    }

    #[test]
    fn test_an_included_block_is_a_suppression_site_in_its_file() {
        // Given / When
        let map = parse_source_map(
            &[("shared.rst", "\n\nFrom the fragment.\n")],
            "Before.\n\n.. include:: shared.rst\n",
        );

        // Then — a `.. noqa:` covering it is written in the fragment
        let in_fragment: Vec<u32> = map
            .suppression_sites()
            .iter()
            .filter(|site| site.block.file.is_some())
            .map(|site| site.block.start.line)
            .collect();
        assert_eq!(in_fragment, [3]);
    }

    #[test]
    fn test_a_role_defined_in_a_fragment_applies_after_the_include() {
        // Given a fragment defining a role, as docutils would apply it
        let document = parse_document(
            &[("roles.rst", ".. role:: py(code)\n   :language: python\n")],
            ".. include:: roles.rst\n\nCall :py:`f()`.\n",
        );

        // Then — the including document sees the role
        assert!(
            document.diagnostics.is_empty(),
            "{:?}",
            document.diagnostics
        );
        let Node::Paragraph {
            content: inline, ..
        } = &document.nodes[0]
        else {
            panic!("expected a paragraph, got {:?}", document.nodes);
        };
        assert!(
            matches!(&inline[1], InlineNode::Code { text, .. } if text == "f()"),
            "{inline:?}"
        );
    }

    #[test]
    fn test_a_title_in_a_fragment_included_at_top_level_is_allowed() {
        // Given — the splice is transparent, so the fragment's title is the
        // document's own
        let document = parse_document(
            &[("part.rst", "Part Title\n==========\n\nText.\n")],
            ".. include:: part.rst\n",
        );

        // Then
        assert_eq!(codes(&document), Vec::new());
        assert!(matches!(document.nodes[0], Node::Heading { level: 1, .. }));
    }

    #[test]
    fn test_a_title_in_a_fragment_included_inside_a_note_is_unexpected() {
        // Given — a fragment takes the permission of where it is included
        let document = parse_document(
            &[("part.rst", "Part Title\n==========\n")],
            ".. note::\n\n   .. include:: part.rst\n",
        );

        // Then
        assert_eq!(codes(&document), vec![DiagnosticCode::HeadingUnexpected]);
    }

    #[test]
    fn test_a_default_role_chosen_in_a_fragment_applies_after_the_include() {
        // Given a fragment choosing a default role, as docutils would apply it
        let document = parse_document(
            &[("roles.rst", ".. default-role:: sub\n")],
            ".. include:: roles.rst\n\nH\\ `2`\\ O\n",
        );

        // Then — the including document reads bare text with it
        assert!(
            document.diagnostics.is_empty(),
            "{:?}",
            document.diagnostics
        );
        let Node::Paragraph {
            content: inline, ..
        } = &document.nodes[0]
        else {
            panic!("expected a paragraph, got {:?}", document.nodes);
        };
        assert!(
            matches!(&inline[1], InlineNode::Script { text, .. } if text == "2"),
            "{inline:?}"
        );
    }

    #[test]
    fn test_an_included_file_contributes_several_nodes() {
        // Given a fragment with two paragraphs
        let document = parse_document(
            &[("shared.rst", "One.\n\nTwo.\n")],
            ".. include:: shared.rst\n",
        );

        // Then — both, side by side at the top level
        assert_eq!(
            paragraphs(&document.nodes),
            vec!["One.".to_string(), "Two.".to_string()]
        );
    }

    #[test]
    fn test_an_included_heading_joins_the_documents_own_section_structure() {
        // Given a fragment holding a section
        let document = parse_document(
            &[("shared.rst", "Section\n=======\n\nBody.\n")],
            "Title\n=====\n\n.. include:: shared.rst\n",
        );

        // Then — the fragment's heading takes its level from the document's
        // own section levels, which is what makes transclusion transparent
        let levels: Vec<u8> = document
            .nodes
            .iter()
            .filter_map(|node| match node {
                Node::Heading { level, .. } => Some(*level),
                _ => None,
            })
            .collect();
        assert_eq!(levels, vec![1, 1]);
    }

    #[test]
    fn test_the_included_file_is_recorded_on_the_document() {
        // Given
        let document = parse_document(&[("shared.rst", "Text.\n")], ".. include:: shared.rst\n");

        // Then — the table a span's `FileId` indexes
        assert_eq!(document.source_files, vec!["shared.rst".to_string()]);
    }

    #[test]
    fn test_a_file_included_twice_is_recorded_once() {
        // Given
        let document = parse_document(
            &[("shared.rst", "Text.\n")],
            ".. include:: shared.rst\n\n.. include:: shared.rst\n",
        );

        // Then — one entry, so spans in the two copies agree on their file
        assert_eq!(document.source_files, vec!["shared.rst".to_string()]);
    }

    #[test]
    fn test_a_diagnostic_from_inside_a_fragment_names_that_fragment() {
        // Given a fragment whose second line is a broken grid table
        let document = parse_document(
            &[("shared.rst", "Text.\n\n+---+\n")],
            "Before.\n\n.. include:: shared.rst\n",
        );

        // Then — the span points into the fragment, not into `guide.rst`
        let diagnostic = document
            .diagnostics
            .first()
            .expect("the malformed table should be reported");
        let span = diagnostic.span.expect("a positioned diagnostic");
        assert_eq!(span.file, Some(FileId::new(0)));
        assert_eq!(document.span_path(Some(span)), Some("shared.rst"));
    }

    #[test]
    fn test_an_unreadable_file_is_reported_on_the_directives_line() {
        // Given / When
        let document = parse_document(&[], "Text.\n\n.. include:: nope.rst\n\nAfter.\n");

        // Then — the marker line, not the blank line below it
        let span = document.diagnostics[0]
            .span
            .expect("a positioned diagnostic");
        assert_eq!(span.start.line, 3);
    }

    #[test]
    fn test_syntax_inside_a_fragment_is_recorded_in_the_fragments_file() {
        // Given a fragment holding a directive
        let map = parse_source_map(
            &[("shared.rst", ".. note::\n\n   Text.\n")],
            "Intro.\n\n.. include:: shared.rst\n",
        );

        // Then — the include's own block in the document, the note's in the
        // fragment
        let files: Vec<(Option<FileId>, u32)> = map
            .syntax
            .blocks
            .iter()
            .map(|block| (block.lines.file, block.lines.start.line))
            .collect();
        assert_eq!(files, vec![(None, 3), (Some(FileId::new(0)), 1)]);
    }

    #[test]
    fn test_each_include_of_a_file_records_its_own_site() {
        // Given the same fragment included on lines 1 and 3
        let map = parse_source_map(
            &[("shared.rst", "Text.\n")],
            ".. include:: shared.rst\n\n.. include:: shared.rst\n",
        );

        // Then — two sites, one file
        let lines: Vec<(Option<u32>, FileId)> = map
            .include_sites
            .iter()
            .map(|site| (site.directive.map(|span| span.start.line), site.file))
            .collect();
        assert_eq!(
            lines,
            vec![(Some(1), FileId::new(0)), (Some(3), FileId::new(0))]
        );
    }

    #[test]
    fn test_a_nested_include_site_is_written_in_its_fragment() {
        // Given
        let map = parse_source_map(
            &[
                ("outer.rst", "Text.\n\n.. include:: inner.rst\n"),
                ("inner.rst", "Inner.\n"),
            ],
            ".. include:: outer.rst\n",
        );

        // Then — the inner directive is on line 3 of `outer.rst`
        let inner = map.include_sites[1];
        let span = inner.directive.expect("a positioned directive");
        assert_eq!((span.file, span.start.line), (Some(FileId::new(0)), 3));
        assert_eq!(inner.file, FileId::new(1));
    }

    #[test]
    fn test_a_literal_include_records_no_site() {
        // Given / When — nothing in a verbatim include is parsed
        let map = parse_source_map(
            &[("shared.rst", ".. foo::\n")],
            ".. include:: shared.rst\n   :literal:\n",
        );

        // Then
        assert_eq!(map.include_sites, Vec::new());
    }

    #[test]
    fn test_a_diagnostic_from_the_document_itself_carries_no_file() {
        // Given a document that includes something and also has its own fault
        let document = parse_document(
            &[("shared.rst", "Fine.\n")],
            ".. include:: shared.rst\n\n+---+\n",
        );

        // Then — `None` still means "this document"
        let diagnostic = document
            .diagnostics
            .first()
            .expect("the malformed table should be reported");
        assert_eq!(diagnostic.span.expect("a positioned diagnostic").file, None);
        assert_eq!(document.span_path(diagnostic.span), Some("guide.rst"));
    }

    #[test]
    fn test_a_missing_argument_is_reported() {
        // Given / When
        let document = parse_document(&[], ".. include::\n");

        // Then
        assert_eq!(
            codes(&document),
            vec![DiagnosticCode::DirectiveMissingArgument]
        );
    }

    #[test]
    fn test_an_unreadable_file_is_reported_and_degrades_the_directive() {
        // Given — what an undeclared `parse_data` entry looks like
        let document = parse_document(&[], ".. include:: nowhere.rst\n");

        // Then
        assert_eq!(
            codes(&document),
            vec![DiagnosticCode::IncludeFileUnreadable]
        );
        assert!(matches!(
            document.nodes.first(),
            Some(Node::Directive {
                directive: Directive::Malformed { .. },
                ..
            })
        ));
    }

    #[test]
    fn test_a_file_that_includes_itself_is_reported_as_a_cycle() {
        // Given
        let document = parse_document(
            &[("loop.rst", "Text.\n\n.. include:: loop.rst\n")],
            ".. include:: loop.rst\n",
        );

        // Then — reported once, at the point the chain closes
        assert_eq!(codes(&document), vec![DiagnosticCode::IncludeCycle]);
    }

    #[test]
    fn test_a_file_may_include_another_part_of_itself() {
        // Given a file whose first part includes its second
        let file =
            "P1\n\n.. include:: part.txt\n   :start-after: TWO\n\n.. ENDONE\n\n.. TWO\n\nP2\n";

        // When
        let document = parse_document(
            &[("part.txt", file)],
            ".. include:: part.txt\n   :end-before: ENDONE\n",
        );

        // Then
        assert_eq!(codes(&document), vec![]);
        assert_eq!(paragraphs(&document.nodes), ["P1", "P2"]);
    }

    #[test]
    fn test_a_part_that_includes_itself_is_reported_as_a_cycle() {
        // Given a part included whole, then by its start line again and again
        let document = parse_document(
            &[(
                "loop.rst",
                "Text.\n\n.. include:: loop.rst\n   :start-line: 0\n",
            )],
            ".. include:: loop.rst\n",
        );

        // Then — as docutils, which compares the options as written
        assert_eq!(codes(&document), vec![DiagnosticCode::IncludeCycle]);
        assert_eq!(paragraphs(&document.nodes), ["Text.", "Text."]);
    }

    #[test]
    fn test_a_file_may_show_itself() {
        for option in [":literal:", ":code: rst"] {
            // Given
            let file = format!("Example:\n\n.. include:: lit.txt\n   {option}\n");

            // When
            let document = parse_document(&[("lit.txt", &file)], ".. include:: lit.txt\n");

            // Then
            assert_eq!(codes(&document), vec![]);
            assert_eq!(code_block_content_at(&document, 1), file.trim_end());
        }
    }

    #[test]
    fn test_a_file_including_one_part_after_another_stops_at_the_depth_limit() {
        // Given a file whose every part is an include of the part below it
        let file = (1..=40)
            .map(|part| {
                let start = part * 4;
                let end = start + 3;
                format!(".. include:: deep.txt\n   :start-line: {start}\n   :end-line: {end}\n\n")
            })
            .collect::<Vec<_>>()
            .concat();

        // When
        let document = parse_document(
            &[("deep.txt", &file)],
            ".. include:: deep.txt\n   :end-line: 3\n",
        );

        // Then
        assert_eq!(codes(&document), vec![DiagnosticCode::IncludeDepthExceeded]);
    }

    #[test]
    fn test_a_file_shown_below_the_depth_limit_is_still_shown() {
        // Given a chain of the greatest depth, whose last file shows another
        let mut files: Vec<(String, String)> = (0..MAX_DEPTH - 1)
            .map(|index| {
                (
                    format!("f{index}.rst"),
                    format!(".. include:: f{}.rst\n", index + 1),
                )
            })
            .collect();
        files.push((
            format!("f{}.rst", MAX_DEPTH - 1),
            ".. include:: end.txt\n   :literal:\n".to_string(),
        ));
        files.push(("end.txt".to_string(), "Shown.\n".to_string()));
        let files: Vec<(&str, &str)> = files
            .iter()
            .map(|(name, text)| (name.as_str(), text.as_str()))
            .collect();

        // When
        let document = parse_document(&files, ".. include:: f0.rst\n");

        // Then
        assert_eq!(codes(&document), vec![]);
        assert_eq!(code_block_content(&document), "Shown.");
    }

    #[test]
    fn test_a_marker_over_two_lines_is_searched_with_its_line_break() {
        // Given
        let files = [("m.txt", "one\ntwo\nKept.\nthree\nfour\n")];

        // When
        let document = parse_document(
            &files,
            ".. include:: m.txt\n   :start-after: one\n     two\n   :end-before:\n     three\n     four\n",
        );

        // Then
        assert_eq!(codes(&document), vec![]);
        assert_eq!(paragraphs(&document.nodes), ["Kept."]);
    }

    #[test]
    fn test_a_document_including_all_of_itself_is_refused_at_once() {
        // Given
        let text = "Text.\n\n.. include:: guide.rst\n";

        // When
        let document = parse_document(&[("guide.rst", text)], text);

        // Then — its text is not repeated, and the problem is in the document
        assert_eq!(codes(&document), vec![DiagnosticCode::IncludeCycle]);
        assert_eq!(paragraphs(&document.nodes), ["Text."]);
        let span = document.diagnostics[0].span.expect("positioned");
        assert_eq!(span.file, None);
    }

    #[test]
    fn test_a_cycle_message_names_the_whole_chain() {
        // Given two files including each other
        let document = parse_document(
            &[
                ("a.rst", ".. include:: b.rst\n"),
                ("b.rst", ".. include:: a.rst\n"),
            ],
            ".. include:: a.rst\n",
        );

        // Then — the offending edit may be in either link, so both are named
        let message = &document.diagnostics[0].message;
        assert!(message.contains("a.rst -> b.rst -> a.rst"), "{message}");
    }

    #[test]
    fn test_including_the_same_file_twice_side_by_side_is_not_a_cycle() {
        // Given — a fragment used twice is ordinary, and only *nesting* loops
        let document = parse_document(
            &[("shared.rst", "Text.\n")],
            ".. include:: shared.rst\n\n.. include:: shared.rst\n",
        );

        // Then
        assert!(
            document.diagnostics.is_empty(),
            "{:?}",
            document.diagnostics
        );
        assert_eq!(paragraphs(&document.nodes).len(), 2);
    }

    #[test]
    fn test_a_nested_include_is_spliced_too() {
        // Given a fragment that includes a fragment
        let document = parse_document(
            &[
                ("outer.rst", "Outer.\n\n.. include:: inner.rst\n"),
                ("inner.rst", "Inner.\n"),
            ],
            ".. include:: outer.rst\n",
        );

        // Then
        assert_eq!(
            paragraphs(&document.nodes),
            vec!["Outer.".to_string(), "Inner.".to_string()]
        );
    }

    #[test]
    fn test_a_nested_fragments_diagnostics_name_the_inner_file() {
        // Given a fault two levels down
        let document = parse_document(
            &[
                ("outer.rst", ".. include:: inner.rst\n"),
                ("inner.rst", "+---+\n"),
            ],
            ".. include:: outer.rst\n",
        );

        // Then — the innermost file is the one to open
        let span = document.diagnostics[0]
            .span
            .expect("a positioned diagnostic");
        assert_eq!(document.span_path(Some(span)), Some("inner.rst"));
    }

    #[test]
    fn test_start_after_and_end_before_select_part_of_a_fragment() {
        // Given a fragment with markers around the part worth reusing
        let document = parse_document(
            &[("shared.rst", "skip\n\nBEGIN\n\nKeep me.\n\nEND\n")],
            ".. include:: shared.rst\n   :start-after: BEGIN\n   :end-before: END\n",
        );

        // Then
        assert_eq!(paragraphs(&document.nodes), vec!["Keep me.".to_string()]);
    }

    /// The first node of `document`, which must be a code block.
    fn first_code_block(document: &rinx_ast::Document) -> &CodeBlock {
        let Some(Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        }) = document.nodes.first()
        else {
            panic!("expected a code block, got {:?}", document.nodes);
        };
        block
    }

    #[test]
    fn test_the_end_marker_is_searched_below_the_start_marker() {
        // Given a file holding the same marker twice
        let document = parse_document(
            &[(
                "twice.rst",
                "intro\n.. MARK\n\nWanted.\n\n.. MARK\n\nrest\n",
            )],
            ".. include:: twice.rst\n   :start-after: MARK\n   :end-before: .. MARK\n",
        );

        // Then
        assert_eq!(codes(&document), vec![]);
        assert_eq!(paragraphs(&document.nodes), vec!["Wanted.".to_string()]);
    }

    #[test]
    fn test_markers_inside_a_line_keep_the_text_beside_them() {
        // Given markers with text on both sides
        let document = parse_document(
            &[("inline.rst", "skip (BEGIN)keep this(END) skip\n")],
            ".. include:: inline.rst\n   :start-after: (BEGIN)\n   :end-before: (END)\n",
        );

        // Then
        assert_eq!(codes(&document), vec![]);
        assert_eq!(paragraphs(&document.nodes), vec!["keep this".to_string()]);
    }

    #[test]
    fn test_a_diagnostic_beside_a_start_marker_reports_its_file_column() {
        // Given a warning on the marker's own line, behind a tab, and one below
        let document = parse_document(
            &[("inline.rst", "skip\n(BEGIN)a\t|no|\n|no|\n")],
            ".. include:: inline.rst\n   :start-after: (BEGIN)\n",
        );

        // When
        let positions: Vec<_> = document
            .diagnostics
            .iter()
            .filter_map(|diagnostic| diagnostic.span)
            .map(|span| (span.start.line, span.start.column))
            .collect();

        // Then
        assert_eq!(positions, vec![(2, 10), (3, 1)]);
    }

    #[test]
    fn test_a_negative_line_counts_from_the_end() {
        // Given / When
        let document = parse_document(
            &[("shared.rst", "one\n\ntwo\n\nthree\n")],
            ".. include:: shared.rst\n   :start-line: -3\n   :end-line: -1\n",
        );

        // Then
        assert_eq!(codes(&document), vec![]);
        assert_eq!(paragraphs(&document.nodes), vec!["two".to_string()]);
    }

    #[test]
    fn test_a_literal_include_shows_the_rest_of_the_marker_lines() {
        // Given
        let files = [("f.rst", ".. BEGIN\n\nText.\n\n.. END\n")];

        // When
        let literal = parse_document(
            &files,
            ".. include:: f.rst\n   :literal:\n   :start-after: BEGIN\n   :end-before: END\n",
        );
        let code = parse_document(
            &files,
            ".. include:: f.rst\n   :code: rst\n   :start-after: BEGIN\n   :end-before: END\n",
        );

        // Then as docutils, whose highlighter drops leading blank lines
        assert_eq!(first_code_block(&literal).content, "\n\nText.\n\n.. ");
        assert_eq!(first_code_block(&code).content, "Text.\n\n.. ");
    }

    #[test]
    fn test_start_line_and_end_line_are_zero_based() {
        // Given docutils' 0-based, end-exclusive pair
        let document = parse_document(
            &[("shared.rst", "one\n\ntwo\n\nthree\n")],
            ".. include:: shared.rst\n   :start-line: 2\n   :end-line: 3\n",
        );

        // Then — index 2 is the third line, which holds `two`
        assert_eq!(paragraphs(&document.nodes), vec!["two".to_string()]);
    }

    #[test]
    fn test_a_diagnostic_after_start_after_reports_its_line_in_the_file() {
        // Given a fragment whose unknown directive is on line 5 of the file
        let document = parse_document(
            &[("shared.rst", "skip\n\nBEGIN\n\n.. foo::\n")],
            ".. include:: shared.rst\n   :start-after: BEGIN\n",
        );

        // When
        let span = document.diagnostics[0]
            .span
            .expect("a positioned diagnostic");

        // Then — counted from the file's first line, not the selection's
        assert_eq!(span.start.line, 5);
    }

    #[test]
    fn test_a_diagnostic_after_start_line_reports_its_line_in_the_file() {
        // Given a fragment whose unknown directive is on line 3 of the file
        let document = parse_document(
            &[("shared.rst", "skip\n\n.. foo::\n")],
            ".. include:: shared.rst\n   :start-line: 2\n",
        );

        // When
        let span = document.diagnostics[0]
            .span
            .expect("a positioned diagnostic");

        // Then
        assert_eq!(span.start.line, 3);
    }

    #[test]
    fn test_an_unmatched_start_after_is_reported() {
        // Given / When
        let document = parse_document(
            &[("shared.rst", "Text.\n")],
            ".. include:: shared.rst\n   :start-after: nowhere\n",
        );

        // Then
        assert_eq!(codes(&document), vec![DiagnosticCode::IncludeTextNotFound]);
    }

    #[test]
    fn test_a_literal_include_shows_the_text_verbatim() {
        // Given a fragment whose markup should not be interpreted
        let document = parse_document(
            &[("shared.rst", "*not emphasis*\n")],
            ".. include:: shared.rst\n   :literal:\n",
        );

        // Then — one code block, not a parsed paragraph
        let Some(Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        }) = document.nodes.first()
        else {
            panic!("expected a code block, got {:?}", document.nodes);
        };
        assert_eq!(block.content, "*not emphasis*");
    }

    #[test]
    fn test_a_code_include_names_the_language_it_was_given() {
        // Given / When
        let document = parse_document(
            &[("example.py", "x = 1\n")],
            ".. include:: example.py\n   :code: python\n",
        );

        // Then
        let Some(Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        }) = document.nodes.first()
        else {
            panic!("expected a code block, got {:?}", document.nodes);
        };
        assert_eq!(block.language, CodeLanguage::parse("python"));
    }

    #[test]
    fn test_number_lines_on_a_literal_include_asks_for_line_numbers() {
        // Given / When
        let document = parse_document(
            &[("shared.rst", "text\n")],
            ".. include:: shared.rst\n   :literal:\n   :number-lines:\n",
        );

        // Then
        let Some(Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        }) = document.nodes.first()
        else {
            panic!("expected a code block, got {:?}", document.nodes);
        };
        assert!(block.linenos);
    }

    /// The code block a file shown under `options` becomes, with the codes
    /// reported for it.
    fn shown_with(options: &str) -> (CodeBlock, Vec<DiagnosticCode>) {
        let document = parse_document(
            &[("shared.txt", "one\ntwo\nthree\n")],
            &format!(".. include:: shared.txt\n{options}"),
        );
        let Some(Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        }) = document.nodes.first()
        else {
            panic!("expected a code block, got {:?}", document.nodes);
        };
        (block.clone(), codes(&document))
    }

    #[test]
    fn test_number_lines_gives_the_first_line_shown_its_number() {
        // Given a file shown either way, whole or in part
        for shown in [
            "   :literal:\n",
            "   :code:\n",
            "   :code: python\n",
            "   :literal:\n   :start-line: 1\n",
            "   :literal:\n   :start-after: one\n",
        ] {
            // When
            let (block, codes) = shown_with(&format!("{shown}   :number-lines: 5\n"));

            // Then — counted from the number written, not from the file's lines
            assert_eq!(codes, vec![], "{shown}");
            assert!(block.linenos, "{shown}");
            assert_eq!(block.lineno_start, NonZeroU32::new(5), "{shown}");
        }
    }

    #[test]
    fn test_number_lines_without_a_value_names_no_first_number() {
        // Given / When
        let (block, codes) = shown_with("   :code: python\n   :number-lines:\n");

        // Then
        assert_eq!(codes, vec![]);
        assert!(block.linenos);
        assert_eq!(block.lineno_start, None);
    }

    #[test]
    fn test_number_lines_that_is_no_positive_integer_is_reported() {
        for value in ["five", "0", "-3", "1.5"] {
            // Given / When
            let (block, codes) = shown_with(&format!("   :literal:\n   :number-lines: {value}\n"));

            // Then — as on a `.. code::`, and the file is still shown
            assert_eq!(
                codes,
                vec![DiagnosticCode::CodeBlockInvalidInteger],
                "{value}"
            );
            assert!(!block.linenos, "{value}");
            assert_eq!(block.content, "one\ntwo\nthree", "{value}");
        }
    }

    #[test]
    fn test_number_lines_on_a_parsed_include_is_checked_but_changes_nothing() {
        // Given / When
        let parse = |value: &str| {
            parse_document(
                &[("shared.rst", "Text.\n")],
                &format!(".. include:: shared.rst\n   :number-lines: {value}\n"),
            )
        };
        let (valid, invalid) = (parse("5"), parse("five"));

        // Then
        assert_eq!(codes(&valid), vec![]);
        assert_eq!(
            codes(&invalid),
            vec![DiagnosticCode::CodeBlockInvalidInteger]
        );
        for document in [valid, invalid] {
            assert_eq!(paragraphs(&document.nodes), vec!["Text.".to_string()]);
        }
    }

    #[test]
    fn test_a_non_utf8_encoding_is_refused() {
        // Given / When
        let document = parse_document(
            &[("shared.rst", "Text.\n")],
            ".. include:: shared.rst\n   :encoding: latin-1\n",
        );

        // Then
        assert_eq!(
            codes(&document),
            vec![DiagnosticCode::IncludeEncodingUnsupported]
        );
    }

    #[test]
    fn test_tab_width_expands_tabs_before_the_text_is_parsed() {
        // Given a fragment indented with a tab, which would otherwise make a
        // block quote of an unpredictable depth
        let document = parse_document(
            &[("shared.rst", "Text.\n")],
            ".. include:: shared.rst\n   :tab-width: 4\n",
        );

        // Then
        assert_eq!(paragraphs(&document.nodes), vec!["Text.".to_string()]);
    }

    #[test]
    fn test_a_diagnostic_after_an_expanded_tab_reports_its_column_in_the_file() {
        // Given a fragment whose undefined substitution follows a tab, which
        // `:tab-width: 8` widens to eight spaces before parsing
        let document = parse_document(
            &[("tab.rst", "\t|nosub|\n")],
            ".. include:: tab.rst\n   :tab-width: 8\n",
        );

        // When
        let span = document.diagnostics[0]
            .span
            .expect("a positioned diagnostic");

        // Then — characters 2 to 8 of the file, not of the expanded text
        assert_eq!(
            (span.start.line, span.start.column, span.end.column),
            (1, 2, 9)
        );
    }

    #[test]
    fn test_a_diagnostic_after_an_expanded_tab_in_a_selection_reports_its_file_column() {
        // Given a selection starting below a line that has a tab of its own
        let document = parse_document(
            &[("tab.rst", "skip\tthis\n\n\t|nosub|\n")],
            ".. include:: tab.rst\n   :tab-width: 4\n   :start-line: 2\n",
        );

        // When
        let span = document.diagnostics[0]
            .span
            .expect("a positioned diagnostic");

        // Then — the map is keyed by the file's own lines
        assert_eq!((span.start.line, span.start.column), (3, 2));
    }

    /// A fragment whose markers hold a tab, with a tabbed line on either side
    /// of the warning `|nosub|` raises.
    const TABBED_MARKERS: &str = "skip\tthis\nBE\tGIN\n\n\t|nosub|\n\nE\tND\nrest\n";

    #[test]
    fn test_a_marker_written_with_a_tab_is_not_found_in_a_tabbed_file() {
        // Given a marker whose tab is expanded with the document's others
        let document = parse_document(
            &[("tab.rst", TABBED_MARKERS)],
            ".. include:: tab.rst\n   :tab-width: 4\n   :start-after: BE\tGIN\n",
        );

        // Then — the file is searched as it is written, as in docutils
        assert_eq!(codes(&document), vec![DiagnosticCode::IncludeTextNotFound]);
    }

    #[test]
    fn test_a_marker_spelling_the_expanded_tab_is_not_found() {
        // Given a marker with the spaces `:tab-width: 4` would leave
        let document = parse_document(
            &[("tab.rst", TABBED_MARKERS)],
            ".. include:: tab.rst\n   :tab-width: 4\n   :start-after: BE  GIN\n",
        );

        // Then — the file does not hold it, as in docutils
        assert_eq!(codes(&document), vec![DiagnosticCode::IncludeTextNotFound]);
    }

    #[test]
    fn test_a_diagnostic_below_a_tabbed_marker_reports_its_file_position() {
        // Given a selection found by text, starting below two tabbed lines
        let document = parse_document(
            &[("tab.rst", TABBED_MARKERS)],
            ".. include:: tab.rst\n   :tab-width: 4\n   :start-after: GIN\n   \
             :end-before: ND\n",
        );

        // When
        let span = document.diagnostics[0]
            .span
            .expect("a positioned diagnostic");

        // Then — line 4 of the file, characters 2 to 8
        assert_eq!(
            (span.start.line, span.start.column, span.end.column),
            (4, 2, 9)
        );
    }

    #[test]
    fn test_a_literal_include_expands_the_tabs_of_its_selection() {
        // Given / When
        let document = parse_document(
            &[("tab.rst", "BE\tGIN\na\tb\nE\tND\n")],
            ".. include:: tab.rst\n   :literal:\n   :tab-width: 4\n   \
             :start-after: GIN\n   :end-before: ND\n",
        );

        // Then
        let Some(Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        }) = document.nodes.first()
        else {
            panic!("expected a code block, got {:?}", document.nodes);
        };
        assert_eq!(block.content, "\na   b\nE   ");
    }

    /// The content of the code block `document` starts with.
    fn code_block_content(document: &rinx_ast::Document) -> &str {
        code_block_content_at(document, 0)
    }

    /// The content of the code block that is node `index` of `document`.
    fn code_block_content_at(document: &rinx_ast::Document, index: usize) -> &str {
        let Some(Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        }) = document.nodes.get(index)
        else {
            panic!("expected a code block, got {:?}", document.nodes);
        };
        &block.content
    }

    #[test]
    fn test_a_fragments_tabs_reach_stops_of_eight_columns_without_a_tab_width() {
        // Given
        let document = parse_document(&[("tab.rst", "1.\t|nosub|\n")], ".. include:: tab.rst\n");

        // Then — a list, and the warning at characters 4 to 10 of the file
        assert!(matches!(document.nodes[0], Node::EnumeratedList { .. }));
        let span = document.diagnostics[0].span.expect("positioned");
        assert_eq!((span.start.column, span.end.column), (4, 11));
    }

    #[test]
    fn test_a_parsed_fragment_loses_its_tabs_under_a_width_of_zero_or_less() {
        for width in ["0", "-1"] {
            // Given / When
            let document = parse_document(
                &[("tab.rst", "a\tb |nosub|\n")],
                &format!(".. include:: tab.rst\n   :tab-width: {width}\n"),
            );

            // Then — as in docutils, and columns are still the file's
            assert!(paragraphs(&document.nodes)[0].starts_with("ab "));
            let span = document.diagnostics[0].span.expect("positioned");
            assert_eq!((span.start.column, span.end.column), (5, 12));
        }
    }

    #[test]
    fn test_a_shown_file_keeps_its_tabs_only_under_a_negative_width() {
        for option in [":literal:", ":code: text"] {
            for (width, expected) in [
                ("", "a       b"),
                ("   :tab-width: 0\n", "ab"),
                ("   :tab-width: -1\n", "a\tb"),
            ] {
                // Given / When
                let document = parse_document(
                    &[("tab.txt", "a\tb\n")],
                    &format!(".. include:: tab.txt\n   {option}\n{width}"),
                );

                // Then
                assert_eq!(code_block_content(&document), expected);
            }
        }
    }

    #[test]
    fn test_literal_wins_over_code_which_is_reported() {
        // Given / When
        let document = parse_document(
            &[("f.py", "\nx = 1\n")],
            ".. include:: f.py\n   :code: python\n   :literal:\n",
        );

        // Then as in docutils, which keeps the blank line and highlights nothing
        let block = first_code_block(&document);
        assert_eq!(block.language, CodeLanguage::Inherit);
        assert_eq!(block.content, "\nx = 1");
        assert_eq!(
            codes(&document),
            vec![DiagnosticCode::IncludeConflictingOptions]
        );
    }

    #[test]
    fn test_a_marker_without_its_text_is_reported_and_ignored() {
        for option in ["start-after", "end-before"] {
            // Given / When
            let document = parse_document(
                &[("f.txt", "Text.\n")],
                &format!(".. include:: f.txt\n   :literal:\n   :{option}:\n"),
            );

            // Then
            assert_eq!(first_code_block(&document).content, "Text.");
            assert_eq!(
                codes(&document),
                vec![DiagnosticCode::DirectiveEmptyOptionValue]
            );
        }
    }

    #[test]
    fn test_a_form_feed_in_a_fragment_is_parsed_as_a_space() {
        // Given / When
        let document = parse_document(
            &[("page.rst", "One\u{c}page.\n\n-\u{b}item\n")],
            ".. include:: page.rst\n",
        );

        // Then
        assert_eq!(paragraphs(&document.nodes[..1]), ["One page."]);
        assert!(matches!(document.nodes[1], Node::BulletList { .. }));
    }

    #[test]
    fn test_a_marker_is_compared_with_the_files_own_form_feed() {
        // Given a marker spelling the space the form feed is parsed as
        let document = parse_document(
            &[("page.rst", "BE\u{c}GIN\n\nText.\n")],
            ".. include:: page.rst\n   :start-after: BE GIN\n",
        );

        // Then the file does not hold it, as in docutils
        assert_eq!(codes(&document), vec![DiagnosticCode::IncludeTextNotFound]);
    }

    #[test]
    fn test_a_literal_include_keeps_a_form_feed() {
        // Given / When
        let document = parse_document(
            &[("page.txt", "One\u{c}page.\n")],
            ".. include:: page.txt\n   :literal:\n",
        );

        // Then docutils converts it only in text it parses
        let Some(Node::Directive {
            directive: Directive::CodeBlock(block),
            ..
        }) = document.nodes.first()
        else {
            panic!("expected a code block, got {:?}", document.nodes);
        };
        assert_eq!(block.content, "One\u{c}page.");
    }

    #[test]
    fn test_a_non_numeric_tab_width_is_reported() {
        // Given / When
        let document = parse_document(
            &[("shared.rst", "Text.\n")],
            ".. include:: shared.rst\n   :tab-width: wide\n",
        );

        // Then
        assert_eq!(
            codes(&document),
            vec![DiagnosticCode::IncludeInvalidTabWidth]
        );
    }

    #[test]
    fn test_a_non_numeric_start_line_is_reported() {
        // Given / When
        let document = parse_document(
            &[("shared.rst", "Text.\n")],
            ".. include:: shared.rst\n   :start-line: top\n",
        );

        // Then
        assert_eq!(
            codes(&document),
            vec![DiagnosticCode::IncludeInvalidLineRange]
        );
    }

    #[test]
    fn test_an_unknown_option_is_reported() {
        // Given / When
        let document = parse_document(
            &[("shared.rst", "Text.\n")],
            ".. include:: shared.rst\n   :nonsense: 1\n",
        );

        // Then
        assert_eq!(
            codes(&document),
            vec![DiagnosticCode::DirectiveUnknownOption]
        );
    }

    #[test]
    fn test_refuse_repetition_refuses_an_open_part_and_too_much_repeated_text() {
        // Given a context with one part open
        let loader = FakeFiles::with(&[]);
        let base = ParseCtx::new(Domain::Py, &loader);
        let open = IncludedPart {
            file: "a.rst".to_string(),
            clip: Clip::default(),
        };
        let other = IncludedPart {
            file: "b.rst".to_string(),
            clip: Clip::default(),
        };
        let stack = [open.clone()];
        let ctx = base.included(FileId::new(0), "a.rst", &stack);
        let mut diagnostics = Diagnostics::default();
        let mut refusal = |part, length| {
            refuse_repetition(part, "x", length, &ctx, &mut diagnostics).map(|(code, _)| code)
        };

        // When / Then
        assert_eq!(refusal(&other, 1), None);
        assert_eq!(refusal(&open, 1), Some(DiagnosticCode::IncludeCycle));

        // Given the other file was included before
        diagnostics.intern_source_file("b.rst");
        let too_much = refuse_repetition(&other, "x", usize::MAX, &ctx, &mut diagnostics);

        // Then
        assert_eq!(
            too_much.map(|(code, _)| code),
            Some(DiagnosticCode::IncludeTotalExceeded)
        );
    }
}
