//! Glossary directive parsing for RST documents.

use std::ops::Range;

use crate::blocks::{PendingNoqa, is_empty_comment, opens_comment, parse_blocks, written_extent};
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::invocation::{DirectiveInvocation, ParseState, single};
use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec};
use crate::indent::{common_indent, unindent_body_lines};
use crate::inline::{SourceMap, has_substitution, parse_named_inline_text};
use crate::section_levels::SectionLevels;
use rinx_ast::{
    BlockKind, Diagnostic, DiagnosticCode, Directive, GlossaryEntry, GlossaryTerm, Node,
    SourceFormat, TermName,
};

use super::options::{DirectiveOptions, classify_options, directive_options};

/// Parses the definition written on `lines[range]`, which may start and end
/// with blank lines, dedented and positioned where it was written.
///
/// Sphinx strips the first line's indentation instead, which cuts characters
/// off a line indented less; the least indentation loses none.
fn parse_definition(
    lines: &[&str],
    range: Range<usize>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<Node> {
    // The only unindented lines in a definition are empty comments.
    let written: Vec<&str> = lines[range.clone()]
        .iter()
        .map(|line| if is_indented(line) { line } else { "" })
        .collect();
    let ctx = ctx.nested(range.start, common_indent(&written));
    parse_blocks(
        &unindent_body_lines(&written),
        section_levels,
        diagnostics,
        &ctx,
    )
}

/// Whether `line` holds text that is indented.
fn is_indented(line: &str) -> bool {
    line.starts_with(char::is_whitespace) && !line.trim().is_empty()
}

/// What a line of a glossary is, by its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineKind {
    /// Unindented text.
    Term,
    /// A comment, a `.. noqa:` included.
    Comment,
    /// Explicit markup that is no comment, which a glossary has no place for.
    OtherMarkup,
    /// Blank, indented, or a `..` with no text directly below it: part of what
    /// the line above belongs to.
    Continuation,
}

/// What `lines[i]` is.
///
/// Sphinx takes a `..` alone on its line for a term. That is a comment
/// everywhere else, and no name anyone gives a term.
fn line_kind(lines: &[&str], i: usize, ctx: &ParseCtx<'_>) -> LineKind {
    let line = lines[i];
    if line.trim().is_empty() || is_indented(line) || is_empty_comment(lines, i) {
        LineKind::Continuation
    } else if opens_comment(line, ctx) {
        LineKind::Comment
    } else if line.starts_with(".. ") {
        LineKind::OtherMarkup
    } else {
        LineKind::Term
    }
}

/// Just past the continuation lines from `lines[start]` on.
fn continuation_end(lines: &[&str], start: usize, ctx: &ParseCtx<'_>) -> usize {
    (start..lines.len())
        .find(|&i| line_kind(lines, i, ctx) != LineKind::Continuation)
        .unwrap_or(lines.len())
}

/// Just past the entry the term on `lines[term]` belongs to: past the first
/// definition from there on.
fn entry_end(lines: &[&str], term: usize, ctx: &ParseCtx<'_>) -> usize {
    let mut start = term;
    while start < lines.len() {
        let end = continuation_end(lines, start + 1, ctx);
        if line_kind(lines, start, ctx) == LineKind::Term
            && lines[start + 1..end].iter().any(|line| is_indented(line))
        {
            return end;
        }
        start = end;
    }
    lines.len()
}

/// Whether a blank line, or nothing, stands above the term on `lines[term]`,
/// not counting the first lines of comments and other markup in between, as
/// in Sphinx.
fn follows_blank_line(lines: &[&str], term: usize) -> bool {
    lines[..term]
        .iter()
        .rev()
        .find(|line| !line.starts_with(".. ") && **line != "..")
        .is_none_or(|line| line.trim().is_empty())
}

/// Where the parts of one entry stand among the lines of a glossary.
#[derive(Debug, Default, PartialEq, Eq)]
struct EntryLines {
    /// The line of each term; none for a definition above the first term.
    terms: Vec<usize>,
    /// The lines of the definition, unless there is none.
    definition: Option<Range<usize>>,
}

/// Finds the entries in the `lines` of a glossary, Sphinx's `Glossary.run`:
/// unindented lines are terms, the indented ones below them their definition,
/// and unindented explicit markup is skipped with what is indented below it.
///
/// Reports what Sphinx does about the layout and, unlike it, skipped markup
/// that is no comment. A `.. noqa:` covers the rest of the entry whose term
/// follows it, or the skipped markup that does.
fn find_entries(
    lines: &[&str],
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<EntryLines> {
    let mut entries: Vec<EntryLines> = Vec::new();
    let mut noqa = PendingNoqa::default();
    let report = |diagnostics: &mut Diagnostics, code, message: &str, i: usize| {
        let span = ctx.line_span(i, lines[i].trim_end());
        diagnostics.push(Diagnostic::at(code, message.to_string(), span));
    };

    let mut start = continuation_end(lines, 0, ctx);
    if let Some(first) = lines[..start].iter().position(|line| is_indented(line)) {
        report(
            diagnostics,
            DiagnosticCode::GlossaryDefinitionWithoutTerm,
            "glossary seems to be misformatted, check indentation: text above the first term",
            first,
        );
        entries.push(EntryLines {
            terms: Vec::new(),
            definition: Some(first..start),
        });
    }

    while start < lines.len() {
        let end = continuation_end(lines, start + 1, ctx);
        match line_kind(lines, start, ctx) {
            LineKind::Continuation => {}
            LineKind::Comment => {
                noqa.read(lines[start], start, diagnostics, ctx);
                let extent = written_extent(lines, start, end - start, ctx);
                ctx.record_block(BlockKind::Comment, extent);
            }
            LineKind::OtherMarkup => {
                report(
                    diagnostics,
                    DiagnosticCode::GlossaryDroppedMarkup,
                    "a glossary holds only terms and definitions, so this markup is dropped; \
                     indent it to make it part of a definition",
                    start,
                );
                noqa.resolve(start, end - start, diagnostics, ctx);
            }
            LineKind::Term => {
                let opens_entry = entries.last().is_none_or(|last| last.definition.is_some());
                match (opens_entry, follows_blank_line(lines, start)) {
                    (true, false) => report(
                        diagnostics,
                        DiagnosticCode::GlossaryNoBlankLine,
                        "glossary term must be preceded by empty line",
                        start,
                    ),
                    (false, true) => report(
                        diagnostics,
                        DiagnosticCode::GlossarySeparatedTerms,
                        "glossary terms must not be separated by empty lines",
                        start,
                    ),
                    (true, true) | (false, false) => {}
                }
                // Not before a further term without a comment of its own: one
                // an editor wrote there would separate the terms.
                if opens_entry || !noqa.is_empty() {
                    let entry = entry_end(lines, start, ctx) - start;
                    noqa.resolve(start, entry, diagnostics, ctx);
                }
                if opens_entry {
                    entries.push(EntryLines::default());
                }
                if let Some(entry) = entries.last_mut() {
                    entry.terms.push(start);
                    entry.definition = lines[start + 1..end]
                        .iter()
                        .any(|line| is_indented(line))
                        .then_some(start + 1..end);
                }
            }
        }
        start = end;
    }
    entries
}

/// Parses the term `line`, the line `index` of the glossary's body.
fn parse_term(line: &str, index: usize, ctx: &ParseCtx<'_>) -> GlossaryTerm {
    let (written, index_key) = split_index_key(line);
    let map = SourceMap::single_line(written, index, 0);
    let (text, as_written) = parse_named_inline_text(written, ctx.default_domain, &map, ctx);
    let name = TermName::new(&as_written);
    GlossaryTerm {
        sorted_as_shown: has_substitution(&text) || name.as_str() != as_written,
        name,
        text,
        index_key: index_key.map(str::to_string),
        block: ctx.record_block_lines(ctx.line_span(index, line.trim_end())),
    }
}

/// Splits `line` at the first ` : ` into the term and its index key, as Sphinx
/// does: before markup is read, so one inside a literal counts too. What a
/// second ` : ` separates is dropped, as there.
fn split_index_key(line: &str) -> (&str, Option<&str>) {
    let line = line.trim_end();
    let Some((term, rest)) = line.split_once(" : ") else {
        return (line, None);
    };
    let rest = rest.trim_start();
    let key = rest.split_once(" : ").map_or(rest, |(key, _)| key);
    (term.trim_end(), Some(key.trim_end()))
}

directive_options! {
    /// The options `.. glossary::` takes: Sphinx's one.
    enum GlossaryOption {
        /// `:sorted:`.
        Sorted => (["sorted"], Flag, "Sorts the entries alphabetically."),
    }
}

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const SPEC: DirectiveSpec = DirectiveSpec {
    names: &["glossary"],
    doc: "Terms and their definitions, for `:term:` to link to.",
    arguments: Arguments::NONE,
    content: ContentRule::Optional,
    content_hint: None,
    options: <GlossaryOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// Interprets `.. glossary::`.
pub(in crate::directives) fn interpret_glossary(
    input: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<rinx_ast::Node> {
    single(parse_glossary(
        input,
        state.section_levels,
        state.diagnostics,
    ))
}

/// Parses a `.. glossary::` directive body into a `Directive::Glossary` node.
pub(super) fn parse_glossary(
    invocation: &DirectiveInvocation<'_, '_>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
) -> Directive {
    let mut sorted = false;
    for (option, _) in classify_options::<GlossaryOption>(
        &invocation.options,
        "glossary",
        diagnostics,
        &invocation.ctx,
    ) {
        match option {
            GlossaryOption::Sorted => sorted = true,
        }
    }

    // A line starting with `%` between the entries is a term.
    let content = match invocation.ctx.format() {
        SourceFormat::Rst => invocation.content(),
        SourceFormat::Markdown => invocation.content().without_suppression_sites(),
    };
    let ctx = &content.ctx;
    let lines: Vec<&str> = content.lines.iter().map(String::as_str).collect();
    let entries = find_entries(&lines, diagnostics, ctx)
        .into_iter()
        .map(|entry| GlossaryEntry {
            terms: entry
                .terms
                .into_iter()
                .map(|i| parse_term(lines[i], i, ctx))
                .collect(),
            definition: entry.definition.map_or_else(Vec::new, |range| {
                parse_definition(&lines, range, section_levels, diagnostics, ctx)
            }),
        })
        .collect();

    Directive::Glossary { entries, sorted }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{Domain, InlineNode};

    #[test]
    fn test_parse_glossary_parses_a_single_term_and_definition() {
        // Given a glossary body with one term and an indented definition
        let body_lines = vec!["   term", "      Definition text."];
        let mut section_levels = SectionLevels::default();
        let mut diagnostics = Diagnostics::default();

        // When parsing the glossary directive body
        let ctx = ParseCtx::with_domain(Domain::Py);
        let invocation = crate::directives::rst_block::test_invocation(
            "glossary",
            &SPEC,
            "",
            &body_lines,
            &mut diagnostics,
            &ctx,
        );
        let directive = parse_glossary(&invocation, &mut section_levels, &mut diagnostics);

        // Then a single entry with the parsed term is produced
        if let Directive::Glossary { entries, sorted } = directive {
            assert_eq!(entries.len(), 1);
            let terms: Vec<&str> = entries[0]
                .terms
                .iter()
                .map(|term| term.name.as_str())
                .collect();
            assert_eq!(terms, ["term"]);
            assert!(!sorted);
        } else {
            panic!("Expected Glossary directive");
        }
    }

    #[test]
    fn test_parse_records_each_terms_line_in_the_document() {
        // Given — two terms sharing a definition, and a second entry
        let input = "Intro\n\n.. glossary::\n\n   API\n   interface\n      A contract.\n\n   ABI\n      A binary one.\n";

        // When
        let (doc, map) = crate::parse_placed("test.rst", input);

        // Then — each term at its own line, its column past the body's indent
        let Some(Node::Directive {
            directive: Directive::Glossary { entries, .. },
            ..
        }) = doc.nodes.get(1)
        else {
            panic!("expected a glossary, got {:?}", doc.nodes);
        };
        let spans: Vec<(&str, Option<rinx_ast::Span>)> = entries
            .iter()
            .flat_map(|entry| &entry.terms)
            .map(|term| {
                (
                    term.name.as_str(),
                    term.block.and_then(|id| map.block_lines(id)),
                )
            })
            .collect();
        let at = |line, end| {
            Some(rinx_ast::Span::new(
                rinx_ast::Position::new(line, 4),
                rinx_ast::Position::new(line, end),
            ))
        };
        assert_eq!(
            spans,
            vec![
                ("API", at(5, 7)),
                ("interface", at(6, 13)),
                ("ABI", at(9, 7))
            ]
        );
    }

    #[test]
    fn test_split_index_key_splits_at_colons_between_blanks() {
        // Given / When / Then
        for (line, split) in [
            ("term", ("term", None)),
            ("term : t", ("term", Some("t"))),
            ("term  :  t : u", ("term", Some("t"))),
            ("term : t u:v  ", ("term", Some("t u:v"))),
            ("term :", ("term :", None)),
            ("a: b", ("a: b", None)),
            ("std::x :y", ("std::x :y", None)),
        ] {
            assert_eq!(split_index_key(line), split, "{line:?}");
        }
    }

    #[test]
    fn test_parse_term_sorts_a_term_as_shown_where_its_name_is_not_what_was_written() {
        // Given / When / Then
        for (line, as_shown) in [
            ("*a* -- b…", false),
            ("a |b|", true),
            ("a  b", true),
            ("a\u{a0}b", true),
        ] {
            let term = parse_term(line, 0, &ParseCtx::default());
            assert_eq!(term.sorted_as_shown, as_shown, "{line}");
        }
    }

    #[test]
    fn test_parse_term_keeps_the_markup_and_the_index_key_beside_the_name() {
        // Given / When
        let term = parse_term("*big* a -- b : key", 0, &ParseCtx::default());

        // Then
        assert_eq!(term.name.as_str(), "big a -- b");
        assert_eq!(term.index_key.as_deref(), Some("key"));
        assert_eq!(
            term.text,
            [
                InlineNode::Emphasis(vec![InlineNode::Text("big".to_string())]),
                InlineNode::Text(" a \u{2013} b".to_string()),
            ]
        );
    }

    #[test]
    fn test_parse_glossary_parses_sorted_option() {
        // Given a glossary body starting with the :sorted: option
        let body_lines = vec!["   :sorted:", "", "   term", "      Definition text."];
        let mut section_levels = SectionLevels::default();
        let mut diagnostics = Diagnostics::default();

        // When parsing the glossary directive body
        let ctx = ParseCtx::with_domain(Domain::Py);
        let invocation = crate::directives::rst_block::test_invocation(
            "glossary",
            &SPEC,
            "",
            &body_lines,
            &mut diagnostics,
            &ctx,
        );
        let directive = parse_glossary(&invocation, &mut section_levels, &mut diagnostics);

        // Then the sorted flag is set
        if let Directive::Glossary { sorted, .. } = directive {
            assert!(sorted);
        } else {
            panic!("Expected Glossary directive");
        }
    }

    #[test]
    fn test_parse_glossary_returns_empty_entries_when_body_has_no_non_blank_line() {
        // Given a glossary body containing only blank lines
        let body_lines = vec!["", "   "];
        let mut section_levels = SectionLevels::default();
        let mut diagnostics = Diagnostics::default();

        // When parsing the glossary directive body
        let ctx = ParseCtx::with_domain(Domain::Py);
        let invocation = crate::directives::rst_block::test_invocation(
            "glossary",
            &SPEC,
            "",
            &body_lines,
            &mut diagnostics,
            &ctx,
        );
        let directive = parse_glossary(&invocation, &mut section_levels, &mut diagnostics);

        // Then no entries are produced
        if let Directive::Glossary { entries, sorted } = directive {
            assert!(entries.is_empty());
            assert!(!sorted);
        } else {
            panic!("Expected Glossary directive");
        }
    }

    #[test]
    fn test_parse_glossary_does_not_panic_on_multi_byte_char_in_a_short_line() {
        // Given a body whose first line has a 3-space indent and a second,
        // less-indented line containing a multi-byte character at the byte
        // offset the old byte-index slicing would have panicked on
        let body_lines = vec!["   First line normal indent.", "  éfoo"];
        let mut section_levels = SectionLevels::default();
        let mut diagnostics = Diagnostics::default();

        // When parsing the glossary directive body
        let ctx = ParseCtx::with_domain(Domain::Py);
        let invocation = crate::directives::rst_block::test_invocation(
            "glossary",
            &SPEC,
            "",
            &body_lines,
            &mut diagnostics,
            &ctx,
        );
        let directive = parse_glossary(&invocation, &mut section_levels, &mut diagnostics);

        // Then it does not panic
        assert!(matches!(directive, Directive::Glossary { .. }));
    }

    /// An entry's term names, and how many blocks define them.
    type Entry = (Vec<String>, usize);

    /// What parsing `body`, indented below a `.. glossary::`, gives: its
    /// entries, and the code and line of each diagnostic no `.. noqa:` covers.
    /// The body starts on line 3.
    fn layout(body: &str) -> (Vec<Entry>, Vec<(DiagnosticCode, u32)>) {
        let body: Vec<String> = body.lines().map(|line| format!("   {line}")).collect();
        let input = format!(".. glossary::\n\n{}\n", body.join("\n"));
        let doc = crate::parse_document("test.rst", &input);
        let [
            Node::Directive {
                directive: Directive::Glossary { entries, .. },
                ..
            },
        ] = doc.nodes.as_slice()
        else {
            panic!("expected a glossary, got {:?}", doc.nodes);
        };
        let entries = entries
            .iter()
            .map(|entry| {
                let names = entry
                    .terms
                    .iter()
                    .map(|term| term.name.as_str().to_string());
                (names.collect(), entry.definition.len())
            })
            .collect();
        let reported = rinx_ast::retain_reportable(&doc.diagnostics, &doc.suppressions)
            .map(|found| (found.code, found.span.map_or(0, |span| span.start.line)))
            .collect();
        (entries, reported)
    }

    /// The entries of one definition block each that `terms` name.
    fn entries(terms: &[&[&str]]) -> Vec<Entry> {
        terms
            .iter()
            .map(|names| (names.iter().map(ToString::to_string).collect(), 1))
            .collect()
    }

    #[test]
    fn test_a_comment_in_a_glossary_is_skipped_with_its_text() {
        // Given / When / Then — wherever it stands
        for (body, expected) in [
            (".. c\n\nfoo\n   Def.", entries(&[&["foo"]])),
            (
                ".. c\n   more\n\n   more\n\nfoo\n   Def.",
                entries(&[&["foo"]]),
            ),
            ("..\n   c\n\nfoo\n   Def.", entries(&[&["foo"]])),
            ("a\n.. c\nb\n   Def.", entries(&[&["a", "b"]])),
            (
                "a\n   Def.\n\n.. c\n\nb\n   Def.",
                entries(&[&["a"], &["b"]]),
            ),
            ("a\n   Def.\n\n.. c\nb\n   Def.", entries(&[&["a"], &["b"]])),
            ("a\n   Def.\n\n.. b\n      Def.", entries(&[&["a"]])),
            ("a\n   Def.\n\n.. [1] c", entries(&[&["a"]])),
        ] {
            assert_eq!(layout(body), (expected, vec![]), "{body}");
        }
    }

    #[test]
    fn test_an_empty_comment_in_a_glossary_takes_no_text() {
        // Given / When / Then
        assert_eq!(
            layout("a\n   One.\n\n..\n\n   Two.\n\nb\n   Def."),
            (
                vec![(vec!["a".to_string()], 2), (vec!["b".to_string()], 1)],
                vec![]
            )
        );
    }

    #[test]
    fn test_dots_that_open_no_markup_are_a_term() {
        // Given / When / Then
        assert_eq!(
            layout("...\n   Def.\n\n..a\n   Def."),
            (entries(&[&["..."], &["..a"]]), vec![])
        );
    }

    #[test]
    fn test_other_markup_between_entries_is_dropped_and_reported() {
        // Given / When / Then
        for markup in [
            ".. index:: a",
            ".. bogus::",
            ".. code block:: python",
            ".. _label:",
            ".. _broken",
            ".. |a| replace:: b",
        ] {
            let body = format!("a\n   Def.\n\n{markup}\n   more\n\nb\n   Def.");
            assert_eq!(
                layout(&body),
                (
                    entries(&[&["a"], &["b"]]),
                    vec![(DiagnosticCode::GlossaryDroppedMarkup, 6)]
                ),
                "{markup}"
            );
        }
    }

    #[test]
    fn test_markup_inside_a_definition_is_read() {
        // Given / When / Then
        assert_eq!(
            layout("a\n   .. note::\n\n      Text.\n"),
            (entries(&[&["a"]]), vec![])
        );
    }

    #[test]
    fn test_a_misformatted_glossary_is_reported_where_sphinx_does() {
        // Given / When / Then
        for (body, expected, code, line) in [
            (
                "a\n   Def.\nb\n   Def.",
                entries(&[&["a"], &["b"]]),
                DiagnosticCode::GlossaryNoBlankLine,
                5,
            ),
            (
                "a\n   Def.\n.. c\nb\n   Def.",
                entries(&[&["a"], &["b"]]),
                DiagnosticCode::GlossaryNoBlankLine,
                6,
            ),
            (
                ".. c\n   more\nb\n   Def.",
                entries(&[&["b"]]),
                DiagnosticCode::GlossaryNoBlankLine,
                5,
            ),
            (
                "a\n\nb\n   Def.",
                entries(&[&["a", "b"]]),
                DiagnosticCode::GlossarySeparatedTerms,
                5,
            ),
            (
                "a\n\n.. c\nb\n   Def.",
                entries(&[&["a", "b"]]),
                DiagnosticCode::GlossarySeparatedTerms,
                6,
            ),
            (
                "   Text.\n\na\n   Def.",
                entries(&[&[], &["a"]]),
                DiagnosticCode::GlossaryDefinitionWithoutTerm,
                3,
            ),
        ] {
            assert_eq!(layout(body), (expected, vec![(code, line)]), "{body}");
        }
    }

    #[test]
    fn test_a_noqa_in_a_glossary_covers_the_entry_or_markup_below_it() {
        // Given / When / Then
        let separated = DiagnosticCode::GlossarySeparatedTerms;
        let dropped = DiagnosticCode::GlossaryDroppedMarkup;
        for (body, reported) in [
            ("a\n\n.. noqa: glossary.separated-terms\nb\n   Def.", vec![]),
            (
                ".. noqa: glossary.separated-terms\n.. c\n\na\n\nb\n   Def.\n\nc\n\nd\n   Def.",
                vec![(separated, 13)],
            ),
            (
                ".. noqa: glossary.dropped-markup\n\n.. _a:\n\n.. _b:",
                vec![(dropped, 7)],
            ),
            (
                ".. noqa: directive.unknown\n\na\n   .. bogus::\n\nb\n   .. bogus::",
                vec![(DiagnosticCode::DirectiveUnknown, 9)],
            ),
            (".. noqa: nope", vec![(DiagnosticCode::NoqaUnknownCode, 3)]),
        ] {
            assert_eq!(layout(body).1, reported, "{body}");
        }
    }

    #[test]
    fn test_an_entry_is_one_block_an_editor_writes_a_noqa_before() {
        // Given
        let input = ".. glossary::\n\n   a\n   b\n      Def.\n\n   c\n      Def.\n";

        // When
        let map = crate::blocks::parse_source_map("test.rst", input);

        // Then — not the second term, nor less than the whole entry
        let sites: Vec<(u32, u32)> = map
            .suppression_sites()
            .iter()
            .filter(|site| site.block.start.column == 4)
            .map(|site| (site.block.start.line, site.block.end.line))
            .collect();
        assert_eq!(sites, [(3, 6), (7, 8)]);
    }

    #[test]
    fn test_line_kind_tells_terms_from_markup() {
        // Given / When / Then
        let ctx = ParseCtx::default();
        for (lines, kind) in [
            (["a", ""], LineKind::Term),
            (["__ a", ""], LineKind::Term),
            ([".. a", ""], LineKind::Comment),
            (["..", " a"], LineKind::Comment),
            (["..", ""], LineKind::Continuation),
            ([".. a::", ""], LineKind::OtherMarkup),
            ([" .. a::", ""], LineKind::Continuation),
            (["", ""], LineKind::Continuation),
        ] {
            assert_eq!(line_kind(&lines, 0, &ctx), kind, "{lines:?}");
        }
    }

    #[test]
    fn test_entry_end_is_past_the_first_definition() {
        // Given
        let lines = ["a", ".. c", "   more", "b", "   Def.", "", "c"];
        let ctx = ParseCtx::default();

        // When / Then
        assert_eq!(entry_end(&lines, 0, &ctx), 6);
        assert_eq!(entry_end(&lines, 6, &ctx), 7);
        assert_eq!(continuation_end(&lines, 1, &ctx), 1);
        assert_eq!(continuation_end(&lines, 2, &ctx), 3);
    }

    #[test]
    fn test_follows_blank_line_looks_past_the_start_of_markup() {
        // Given / When / Then
        assert!(follows_blank_line(&["a"], 0));
        assert!(follows_blank_line(&["", ".. c", "a"], 2));
        assert!(!follows_blank_line(&["b", ".. c", "a"], 2));
        assert!(!follows_blank_line(&[".. c", "  d", "a"], 2));
    }
}
