//! End-to-end `parse()` pipeline tests for where inline markup may start:
//! only at the start of the text or after whitespace, an opener or a
//! delimiter — docutils' `start_string_prefix` — and what a start-string that
//! opens nothing, or is never closed, leaves behind.
//!
//! What only the whole pipeline can show lives here: a role glued to the word
//! before it is no role, and its backquoted text, now preceded by a colon, is
//! read as the default role, exactly as docutils reads it; and the scan
//! resumes after a start-string it refused as if the text started there.

use super::test_support::{paragraph, text, title};
use crate::parse_document;
use rinx_ast::{DiagnosticCode, InlineNode, Node, inline_plain_text};

#[test]
fn test_parse_reads_a_role_glued_to_a_word_as_text_and_the_default_role() {
    // Given — a built-in role, a qualified one, an external one, an
    // unsupported one and an unknown one, each written right after a word
    for (input, prefix) in [
        ("Word:func:`spam` here.", "Word:func:"),
        ("x:py:func:`spam` here.", "x:py:func:"),
        ("word:external:ref:`spam` here.", "word:external:ref:"),
        ("Word:kbd:`spam` here.", "Word:kbd:"),
        ("Word:unknownrole:`spam` here.", "Word:unknownrole:"),
        ("a:cpp:func:`spam` here.", "a:cpp:func:"),
    ] {
        // When
        let inlines = paragraph(input);

        // Then
        assert_eq!(
            inlines,
            vec![text(prefix), title("spam"), text(" here.")],
            "{input}"
        );
    }
}

#[test]
fn test_parse_reads_a_role_after_any_word_character_as_no_role() {
    // Given — an underscore, a digit, and non-ASCII letters before the role
    for prefix in ["_", "1", "\u{e9}", "\u{6587}"] {
        let input = format!("{prefix}:func:`spam`");

        // When
        let inlines = paragraph(&input);

        // Then
        assert_eq!(
            inlines,
            vec![text(&format!("{prefix}:func:")), title("spam")],
            "{input}"
        );
    }
}

#[test]
fn test_parse_reads_an_escaped_role_as_text_and_the_default_role() {
    // Given — the escape keeps the role's colon from opening markup
    let input = r"A \:func:`spam` b.";

    // When
    let inlines = paragraph(input);

    // Then
    assert_eq!(inlines, vec![text("A :func:"), title("spam"), text(" b.")]);
}

#[test]
fn test_parse_reads_a_role_after_an_opener_or_a_delimiter() {
    // Given
    for (input, before) in [
        ("a-:func:`spam`", "a-"),
        ("(:func:`spam`", "("),
        ("/:func:`spam`", "/"),
        ("a::func:`spam`", "a:"),
        ("\u{ab}:func:`spam`", "\u{ab}"),
    ] {
        // When
        let inlines = paragraph(input);

        // Then
        assert_eq!(inlines.first(), Some(&text(before)), "{input}");
        assert!(
            matches!(
                inlines.get(1),
                Some(InlineNode::DomainObjectReference { name, .. }) if name == "spam"
            ),
            "{input}: {inlines:?}"
        );
    }
}

#[test]
fn test_parse_reads_a_phrase_reference_glued_to_a_word_as_text() {
    // Given — named and anonymous
    for input in ["word`text`_ here.", "word`text`__ here."] {
        // When
        let inlines = paragraph(input);

        // Then
        assert_eq!(inlines, vec![text(input)], "{input}");
    }
}

#[test]
fn test_parse_reads_a_role_of_an_unknown_domain_whole_in_either_place() {
    // Given — the role before the text and after it
    for (input, written) in [
        ("See :cpp:func:`spam`.", ":cpp:func:`spam`"),
        ("See `spam`:cpp:func:.", "`spam`:cpp:func:"),
    ] {
        // When
        let inlines = paragraph(input);

        // Then — one role, refused and shown as written, never `:cpp` and
        // a Python reference
        assert_eq!(
            inlines,
            vec![text("See "), text(written), text(".")],
            "{input}"
        );
    }
}

/// The paragraph `input` parses to and the code and columns of every
/// diagnostic its parse reports.
fn parse_with_diagnostics(input: &str) -> (Vec<InlineNode>, Vec<(DiagnosticCode, u32, u32)>) {
    let doc = parse_document("test.rst", input);
    let [Node::Paragraph { content, .. }] = doc.nodes.as_slice() else {
        panic!("{:?}", doc.nodes);
    };
    let diagnostics = doc
        .diagnostics
        .iter()
        .map(|diagnostic| {
            let span = diagnostic.span.expect("a position");
            (diagnostic.code, span.start.column, span.end.column)
        })
        .collect();
    (content.clone(), diagnostics)
}

#[test]
fn test_parse_reports_a_start_string_without_an_end_string_per_construct() {
    // Given — one start-string of each construct, none of them closed
    for (input, marker, code) in [
        ("a *b c", "*", DiagnosticCode::EmphasisUnclosed),
        ("a **b c", "**", DiagnosticCode::StrongUnclosed),
        ("a ``b c", "``", DiagnosticCode::LiteralUnclosed),
        ("a `b c", "`", DiagnosticCode::InterpretedUnclosed),
        ("a _`b c", "_`", DiagnosticCode::TargetUnclosed),
        ("a |b c", "|", DiagnosticCode::SubstitutionUnclosed),
    ] {
        // When
        let (inlines, diagnostics) = parse_with_diagnostics(input);

        // Then — shown as written, and reported at the marker
        assert_eq!(
            inlines,
            vec![text("a "), text(marker), text("b c")],
            "{input}"
        );
        assert_eq!(
            diagnostics,
            vec![(code, 3, 3 + u32::try_from(marker.len()).unwrap())],
            "{input}"
        );
    }
}

#[test]
fn test_parse_reads_markup_right_after_an_unclosed_start_string() {
    // Given — docutils resumes the scan as if the text started after it
    let (inlines, diagnostics) = parse_with_diagnostics("|*x*");

    // Then
    assert_eq!(
        inlines,
        vec![
            text("|"),
            InlineNode::Emphasis(vec![InlineNode::Text("x".to_string())])
        ]
    );
    assert_eq!(
        diagnostics,
        vec![(DiagnosticCode::SubstitutionUnclosed, 1, 2)]
    );
}

#[test]
fn test_parse_reads_a_reference_right_after_an_unclosed_emphasis() {
    // Given
    let (inlines, _) = parse_with_diagnostics("*foo_");

    // Then
    assert_eq!(inlines.first(), Some(&text("*")));
    assert!(
        matches!(inlines.get(1), Some(InlineNode::Hyperlink { text, .. }) if inline_plain_text(text) == "foo"),
        "{inlines:?}"
    );
}

#[test]
fn test_parse_reads_text_after_an_unclosed_start_string_from_its_start() {
    // Given — the strong start-string is the leftmost, so the emphasis
    // after it is read on its own
    let (inlines, diagnostics) = parse_with_diagnostics("x **b *c*");

    // Then
    assert_eq!(
        inlines,
        vec![
            text("x "),
            text("**"),
            text("b "),
            InlineNode::Emphasis(vec![InlineNode::Text("c".to_string())])
        ]
    );
    assert_eq!(diagnostics, vec![(DiagnosticCode::StrongUnclosed, 3, 5)]);
}

#[test]
fn test_parse_reports_the_backquote_of_an_unclosed_role() {
    // Given — the role stays text, as docutils shows it
    let (inlines, diagnostics) = parse_with_diagnostics(":title:`x *y*");

    // Then
    assert_eq!(
        inlines,
        vec![
            text(":title:"),
            text("`"),
            text("x "),
            InlineNode::Emphasis(vec![InlineNode::Text("y".to_string())])
        ]
    );
    assert_eq!(
        diagnostics,
        vec![(DiagnosticCode::InterpretedUnclosed, 8, 9)]
    );
}

#[test]
fn test_parse_reads_a_role_right_after_markup() {
    // Given — emphasis, a literal and a reference, each followed by a role
    for (input, first) in [
        (
            "x *a*:title:`y`",
            InlineNode::Emphasis(vec![InlineNode::Text("a".to_string())]),
        ),
        ("x ``a``:title:`y`", InlineNode::Literal("a".to_string())),
    ] {
        // When
        let inlines = paragraph(input);

        // Then
        assert_eq!(inlines, vec![text("x "), first, title("y")], "{input}");
    }
}

#[test]
fn test_parse_keeps_a_quoted_start_string_as_text() {
    // Given — between an opener and its closer (docutils' rule 5), and
    // at the end of the text
    for input in [
        "a \"*\" b",
        "a (*) b",
        "a '|' b",
        "a [``] b",
        "a \u{ab}`\u{bb} b",
        "a \u{201e}*\u{201c} b",
        "a *",
        "a ``",
    ] {
        // When
        let (inlines, diagnostics) = parse_with_diagnostics(input);

        // Then
        assert!(diagnostics.is_empty(), "{input}: {diagnostics:?}");
        assert!(
            inlines
                .iter()
                .all(|node| matches!(node, InlineNode::Text(_))),
            "{input}: {inlines:?}"
        );
    }
}

#[test]
fn test_parse_reads_markup_after_a_quoted_start_string() {
    // Given — the quoted asterisk opens nothing, the later one does
    let (inlines, diagnostics) = parse_with_diagnostics("x (*) and *a*");

    // Then
    assert_eq!(
        inlines,
        vec![
            text("x (*) and "),
            InlineNode::Emphasis(vec![InlineNode::Text("a".to_string())])
        ]
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}

#[test]
fn test_parse_keeps_a_substitution_reference_with_a_link_as_text() {
    // Given — docutils reads `|name|_` whole; this build does not support
    // it, but must not report its bar as unclosed
    let (inlines, diagnostics) = parse_with_diagnostics("a |b|_ and |c|__ d");

    // Then
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(
        inlines
            .iter()
            .all(|node| matches!(node, InlineNode::Text(_))),
        "{inlines:?}"
    );
}

#[test]
fn test_parse_reads_a_role_prefix_right_after_a_reference_as_one_anywhere() {
    // Given — a role with no text, and one whose name is no role's here,
    // after a space and right after a reference
    for (role, reported) in [
        (":title:`", vec![DiagnosticCode::InterpretedUnclosed]),
        (":a.b:`y`", vec![DiagnosticCode::InterpretedUnknownRole]),
    ] {
        for before in ["x_ ", "x_"] {
            let input = format!("{before}{role}");

            // When
            let (inlines, diagnostics) = parse_with_diagnostics(&input);

            // Then
            let codes: Vec<_> = diagnostics.iter().map(|(code, _, _)| *code).collect();
            assert_eq!(codes, reported, "{input}");
            assert!(
                inlines[1..]
                    .iter()
                    .all(|node| matches!(node, InlineNode::Text(_))),
                "{input}: {inlines:?}"
            );
        }
    }
}

#[test]
fn test_parse_reports_a_role_named_like_an_inventory_prefix_right_after_markup() {
    // Given — `external+py:` before no role is no prefix, but a name, as
    // docutils reads it
    for before in ["*x* ", "*x*", "a_"] {
        let input = format!("{before}:external+py:`ref` end");

        // When
        let (inlines, diagnostics) = parse_with_diagnostics(&input);

        // Then
        let codes: Vec<_> = diagnostics.iter().map(|(code, _, _)| *code).collect();
        assert_eq!(codes, [DiagnosticCode::InterpretedUnknownRole], "{input}");
        assert_eq!(
            inlines[inlines.len() - 2..],
            [text(":external+py:`ref`"), text(" end")],
            "{input}"
        );
    }
}

#[test]
fn test_parse_reads_a_doubled_bar_as_text() {
    // Given — docutils' substitution start-string is a `|` no other follows
    for input in ["a ||b", "a (||) b", "a ||b|| c", "||"] {
        // When
        let (inlines, diagnostics) = parse_with_diagnostics(input);

        // Then
        assert_eq!(inlines, vec![text(input)], "{input}");
        assert!(diagnostics.is_empty(), "{input}: {diagnostics:?}");
    }
}

#[test]
fn test_parse_reports_a_start_string_an_end_string_follows_at_once() {
    // Given — docutils takes the first end-string, which closes nothing
    let (inlines, diagnostics) = parse_with_diagnostics("a ****.** b");

    // Then
    assert_eq!(inlines[..2], [text("a "), text("**")]);
    assert_eq!(
        diagnostics.first(),
        Some(&(DiagnosticCode::StrongUnclosed, 3, 5))
    );
}

#[test]
fn test_parse_reads_an_inline_target_only_where_markup_may_start() {
    // Given — quoted, escaped, glued to a word, and before a blank
    for (input, shown) in [
        ("a (_`) b", "a (_`) b"),
        (r"a \_`b", "a _`b"),
        ("a_`b", "a_`b"),
        ("a _` b", "a _` b"),
    ] {
        // When
        let (inlines, diagnostics) = parse_with_diagnostics(input);

        // Then
        assert_eq!(inlines, vec![text(shown)], "{input}");
        assert!(diagnostics.is_empty(), "{input}: {diagnostics:?}");
    }
}

#[test]
fn test_parse_reads_no_markup_inside_an_inline_target() {
    // Given — docutils nests nothing: the backquotes and asterisks are text
    let (inlines, diagnostics) = parse_with_diagnostics("_``x`` and _`a *b*`");

    // Then
    let shown: Vec<&str> = inlines
        .iter()
        .filter_map(|node| match node {
            InlineNode::InternalTarget { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(shown, ["`x`", "a *b*"]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}
