//! Glossary directive parsing for RST documents.

use crate::blocks::parse_blocks;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::invocation::{DirectiveInvocation, ParseState, single};
use crate::directives::spec::{Arguments, DirectiveSpec};
use crate::headings::Adornment;
use crate::indent::{common_indent, unindent_body_lines};
use crate::inline::{SourceMap, parse_named_inline_text};
use rinx_ast::{Directive, GlossaryTerm, Node};

use super::options::{DirectiveOptions, classify_options, directive_options};

/// Dedents one accumulated definition body and parses it, rebasing `ctx` by
/// both the lines skipped to reach it and its own indentation.
///
/// The lines in `definition_lines` still carry their original leading
/// whitespace — the loop above only checks *that* a line is indented, not by
/// how much — so parsing them as-is would hand `parse_blocks` a body that
/// still looks indented relative to its own baseline, which a block quote
/// would now (correctly) wrap around the whole definition. Stripping that
/// indentation here, the same way every other multi-line body in this crate
/// dedents before recursing, keeps a definition's ordinary indentation from
/// reading as a quote.
///
/// Sphinx strips the first line's indentation instead, which cuts characters
/// off a line indented less; the least indentation loses none.
fn parse_definition_body(
    definition_lines: &[String],
    body_start: usize,
    definition_start: usize,
    adornment_order: &mut Vec<Adornment>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<Node> {
    let def_refs: Vec<&str> = definition_lines.iter().map(String::as_str).collect();
    let dedented = unindent_body_lines(&def_refs);
    let def_ctx = ctx.nested(body_start + definition_start, common_indent(&def_refs));
    parse_blocks(&dedented, adornment_order, diagnostics, &def_ctx)
}

/// Parses the term `line`, the line `index` of the glossary's body.
fn parse_term(line: &str, index: usize, ctx: &ParseCtx<'_>) -> GlossaryTerm {
    let written = without_index_key(line);
    let map = SourceMap::single_line(written, index, 0);
    let (text, name) = parse_named_inline_text(written, ctx.default_domain, &map, ctx);
    GlossaryTerm {
        name,
        text,
        block: ctx.record_block_lines(ctx.line_span(index, line.trim_end())),
    }
}

/// `line` up to the ` : ` its index key follows, as Sphinx splits it: before
/// markup is read, so one inside a literal counts too. The key only says
/// which letter of the general index a term is filed under, where this build
/// lists no terms.
fn without_index_key(line: &str) -> &str {
    let line = line.trim_end();
    line.split_once(" : ")
        .map_or(line, |(term, _)| term.trim_end())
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
    takes_content: true,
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
        state.adornment_order,
        state.diagnostics,
    ))
}

/// Parses a `.. glossary::` directive body into a `Directive::Glossary` node.
pub(super) fn parse_glossary(
    invocation: &DirectiveInvocation<'_, '_>,
    adornment_order: &mut Vec<Adornment>,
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

    let content = invocation.content();
    let ctx = &content.ctx;
    let unindented = content.lines;
    let body_start = 0;

    // Parse definition-list entries from the remaining lines.
    // A line with NO leading whitespace (after base-indent stripping) is a term.
    // A line WITH leading whitespace is part of the definition.
    let mut entries: Vec<rinx_ast::GlossaryEntry> = Vec::new();
    let mut current_terms: Vec<GlossaryTerm> = Vec::new();
    let mut definition_lines: Vec<String> = Vec::new();
    let mut in_definition = false;

    let body_slice = &unindented[body_start..];

    // Where the definition being accumulated started, as an index into
    // `body_slice`, so its nested parse can be positioned in the document.
    let mut definition_start = 0;

    for (offset, line) in body_slice.iter().enumerate() {
        let is_blank = line.trim().is_empty();
        let is_indented = line.starts_with(' ') || line.starts_with('\t');

        if is_blank {
            if in_definition {
                // Blank line may end the current definition or be part of it.
                // We flush on the next term; accumulate for now.
                definition_lines.push(String::new());
            }
            // Between entries: do nothing
            continue;
        }

        if is_indented {
            // Part of the current definition body.
            if !in_definition {
                definition_start = offset;
            }
            in_definition = true;
            definition_lines.push(line.clone());
        } else {
            // Non-indented: this is a term.
            if in_definition {
                // Flush the completed entry.
                let mut dummy_adorn = adornment_order.clone();
                let def_nodes = parse_definition_body(
                    &definition_lines,
                    body_start,
                    definition_start,
                    &mut dummy_adorn,
                    diagnostics,
                    ctx,
                );
                entries.push(rinx_ast::GlossaryEntry {
                    terms: std::mem::take(&mut current_terms),
                    definition: def_nodes,
                });
                definition_lines.clear();
                in_definition = false;
            }
            current_terms.push(parse_term(line, body_start + offset, ctx));
        }
    }

    // Flush any remaining entry.
    if !current_terms.is_empty() {
        let def_nodes = parse_definition_body(
            &definition_lines,
            body_start,
            definition_start,
            adornment_order,
            diagnostics,
            ctx,
        );
        entries.push(rinx_ast::GlossaryEntry {
            terms: current_terms,
            definition: def_nodes,
        });
    }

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
        let mut adornment_order = Vec::new();
        let mut diagnostics = Diagnostics::default();

        // When parsing the glossary directive body
        let ctx = ParseCtx::with_domain(Domain::Py);
        let invocation = crate::directives::reader::test_invocation(
            "glossary",
            &SPEC,
            "",
            &body_lines,
            &mut diagnostics,
            &ctx,
        );
        let directive = parse_glossary(&invocation, &mut adornment_order, &mut diagnostics);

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
    fn test_without_index_key_ends_the_term_at_a_colon_between_blanks() {
        // Given / When / Then
        for (line, term) in [
            ("term", "term"),
            ("term : t", "term"),
            ("term  :  t : u", "term"),
            ("term :", "term :"),
            ("a: b", "a: b"),
            ("std::x :y", "std::x :y"),
        ] {
            assert_eq!(without_index_key(line), term, "{line:?}");
        }
    }

    #[test]
    fn test_parse_term_keeps_the_markup_beside_the_name() {
        // Given / When
        let term = parse_term("*big* a -- b : key", 0, &ParseCtx::default());

        // Then
        assert_eq!(term.name, "big a -- b");
        assert_eq!(
            term.text,
            [
                InlineNode::Emphasis("big".to_string()),
                InlineNode::Text(" a \u{2013} b".to_string()),
            ]
        );
    }

    #[test]
    fn test_parse_glossary_parses_sorted_option() {
        // Given a glossary body starting with the :sorted: option
        let body_lines = vec!["   :sorted:", "", "   term", "      Definition text."];
        let mut adornment_order = Vec::new();
        let mut diagnostics = Diagnostics::default();

        // When parsing the glossary directive body
        let ctx = ParseCtx::with_domain(Domain::Py);
        let invocation = crate::directives::reader::test_invocation(
            "glossary",
            &SPEC,
            "",
            &body_lines,
            &mut diagnostics,
            &ctx,
        );
        let directive = parse_glossary(&invocation, &mut adornment_order, &mut diagnostics);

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
        let mut adornment_order = Vec::new();
        let mut diagnostics = Diagnostics::default();

        // When parsing the glossary directive body
        let ctx = ParseCtx::with_domain(Domain::Py);
        let invocation = crate::directives::reader::test_invocation(
            "glossary",
            &SPEC,
            "",
            &body_lines,
            &mut diagnostics,
            &ctx,
        );
        let directive = parse_glossary(&invocation, &mut adornment_order, &mut diagnostics);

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
        let mut adornment_order = Vec::new();
        let mut diagnostics = Diagnostics::default();

        // When parsing the glossary directive body
        let ctx = ParseCtx::with_domain(Domain::Py);
        let invocation = crate::directives::reader::test_invocation(
            "glossary",
            &SPEC,
            "",
            &body_lines,
            &mut diagnostics,
            &ctx,
        );
        let directive = parse_glossary(&invocation, &mut adornment_order, &mut diagnostics);

        // Then it does not panic
        assert!(matches!(directive, Directive::Glossary { .. }));
    }
}
