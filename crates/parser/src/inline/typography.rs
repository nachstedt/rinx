//! Smart typography for prose: `---` becomes an em dash, `--` an en dash,
//! `...` an ellipsis, and a straight quote the curly one its place asks for,
//! as docutils' `smartquotes` transform (on by default in Sphinx) sets them.
//!
//! [`typeset_nodes`] sets one text block; [`apply_smart_typography`] one run
//! of text in it. The quotes are English, as Sphinx's are unless its
//! `language` says otherwise.

use rinx_ast::{HyperlinkTarget, InlineNode, LinkDestination, TargetName, inline_plain_text};

use super::escapes::{MARKER, unescape};

/// Sets the prose among `nodes`, a whole text block still holding its escape
/// markers.
pub(super) fn typeset_nodes(nodes: &mut [InlineNode]) {
    typeset_nodes_after(nodes, ' ');
}

/// Sets the prose among `nodes`, a text block or the content of one of its
/// nodes, `before` being the character shown ahead of them.
///
/// A quote's direction depends on the character before it, which may stand in
/// the node before: in ``"``a``"`` the second quote closes.
fn typeset_nodes_after(nodes: &mut [InlineNode], mut before: char) {
    for node in nodes {
        // As written: a dash ending one node is a hyphen to the next.
        let last = inline_plain_text(std::slice::from_ref(node))
            .chars()
            .next_back();
        typeset_node(node, before);
        before = last.unwrap_or(before);
    }
}

/// Sets the text `node` shows when it is prose, `before` being the character
/// shown ahead of it.
///
/// Every other text is code, or a name something else is looked up by. What a
/// role shows as code in Sphinx (`:func:`, `:option:`, `:any:`, `:numref:`,
/// `:download:`, `:program:`) stays as written.
fn typeset_node(node: &mut InlineNode, before: char) {
    match node {
        InlineNode::Emphasis(content)
        | InlineNode::Strong(content)
        | InlineNode::Strikethrough(content)
        | InlineNode::Span { content, .. } => {
            typeset_nodes_after(content, before);
        }
        InlineNode::Text(text)
        | InlineNode::Script { text, .. }
        | InlineNode::TitleReference(text)
        | InlineNode::InternalTarget { text, .. }
        | InlineNode::AnonymousReference { text, .. }
        | InlineNode::IndexReference { title: text, .. }
        | InlineNode::TermReference { display: text, .. }
        | InlineNode::Reference {
            display: Some(text),
            ..
        }
        | InlineNode::DocReference {
            display: Some(text),
            ..
        }
        | InlineNode::RegistryReference {
            display: Some(text),
            ..
        }
        // Written with `!`, it shows this and looks nothing up.
        | InlineNode::Reference {
            target: text,
            link: false,
            ..
        }
        | InlineNode::DocReference {
            target: text,
            link: false,
            ..
        } => typeset(text, before),
        // Without a title of its own it shows the entity's id, unless a `!`
        // makes it text.
        InlineNode::EntityReference {
            display,
            target,
            link,
            ..
        } if !*link || display != target => typeset(display, before),
        InlineNode::Hyperlink { text, target, .. } => match target {
            HyperlinkTarget::Reference(_) | HyperlinkTarget::Uri { .. } => {
                typeset_nodes_after(text, before);
            }
            HyperlinkTarget::Embedded { name, destination } => {
                if !shows_uri(&inline_plain_text(text), destination) {
                    let written = named_by(text);
                    typeset_nodes_after(text, before);
                    // The text names a target too.
                    *name = (named_by(text) != written).then_some(written);
                }
            }
            // An address, not prose: see `shows_uri`.
            HyperlinkTarget::Autolink { .. } => {}
        },
        InlineNode::MarkdownLink(link) => typeset_nodes_after(&mut link.text, before),
        InlineNode::AnonymousHyperlink { text, target, .. } if !shows_uri(text, target) => {
            typeset(text, before);
        }
        _ => {}
    }
}

/// The target a link showing `content`, still escaped, names.
fn named_by(content: &[InlineNode]) -> TargetName {
    TargetName::new(&unescape(&inline_plain_text(content)))
}

/// Whether `text` is the URI it links to. Sphinx sets it like prose, showing
/// an address with a dash that is not in it; here it stays one to copy.
fn shows_uri(text: &str, destination: &LinkDestination) -> bool {
    matches!(destination, LinkDestination::Uri(uri) if *uri == unescape(text))
}

/// Replaces `text` by [`apply_smart_typography`]'s, when that could change it.
fn typeset(text: &mut String, before: char) {
    if text.contains(['-', '.', '"', '\'']) {
        *text = apply_smart_typography(text, before);
    }
}

/// One character of a text being set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Glyph {
    char: char,
    /// Whether a backslash keeps it as it is written.
    escaped: bool,
}

impl Glyph {
    const fn plain(char: char) -> Self {
        Self {
            char,
            escaped: false,
        }
    }

    fn is(self, char: char) -> bool {
        !self.escaped && self.char == char
    }
}

/// `text`, still holding its escape markers, with dashes, ellipses and curly
/// quotes; `before` is the character shown ahead of it.
///
/// An escaped character stays as written, its marker kept.
fn apply_smart_typography(text: &str, before: char) -> String {
    let mut glyphs = read_glyphs(text);
    for (written, set) in [
        ("---", '\u{2014}'),
        ("--", '\u{2013}'),
        ("...", '\u{2026}'),
        (". . .", '\u{2026}'),
    ] {
        glyphs = replace_runs(&glyphs, written, set);
    }
    educate_quotes(&mut glyphs, before);
    glyphs.into_iter().map(|glyph| glyph.char).collect()
}

/// The characters of `text`, each one smart typography reads marked as
/// escaped after a marker. Any other counts as itself, as in docutils.
fn read_glyphs(text: &str) -> Vec<Glyph> {
    let mut marked = false;
    text.chars()
        .map(|char| {
            let escaped = marked && matches!(char, '-' | '\\' | '\'' | '"' | '.' | '`');
            marked = char == MARKER;
            Glyph { char, escaped }
        })
        .collect()
}

/// `glyphs` with every run spelling `written`, none of it escaped, replaced by
/// `set`.
fn replace_runs(glyphs: &[Glyph], written: &str, set: char) -> Vec<Glyph> {
    let run: Vec<Glyph> = written.chars().map(Glyph::plain).collect();
    let mut replaced = Vec::with_capacity(glyphs.len());
    let mut rest = glyphs;
    while let Some((&first, after)) = rest.split_first() {
        if let Some(after_run) = rest.strip_prefix(run.as_slice()) {
            replaced.push(Glyph::plain(set));
            rest = after_run;
        } else {
            replaced.push(first);
            rest = after;
        }
    }
    replaced
}

/// The two curly forms of a straight quote.
#[derive(Clone, Copy)]
struct QuotePair {
    straight: char,
    opening: char,
    /// An apostrophe too, for the single quote.
    closing: char,
}

const SINGLE: QuotePair = QuotePair {
    straight: '\'',
    opening: '\u{2018}',
    closing: '\u{2019}',
};

const DOUBLE: QuotePair = QuotePair {
    straight: '"',
    opening: '\u{201C}',
    closing: '\u{201D}',
};

/// Replaces the straight quotes of `glyphs`: docutils' `educateQuotes` for
/// English, its substitutions grouped where the ones between see no
/// difference. `before` is the character shown ahead.
fn educate_quotes(glyphs: &mut [Glyph], before: char) {
    open_adjacent_quotes(glyphs);
    curl(glyphs, before, SINGLE, |_, next| {
        starts_decade(next).then_some(false)
    });
    curl(glyphs, before, DOUBLE, |previous, next| {
        closes_after_opener(previous, next).then_some(false)
    });
    curl(glyphs, before, SINGLE, |previous, next| {
        let opens = !closes_after_opener(previous, next)
            && (opens_word(previous, next) || is_whitespace(previous));
        Some(opens)
    });
    curl(glyphs, before, DOUBLE, |previous, next| {
        let closes =
            !is_whitespace(previous) || next.first().is_some_and(|&next| is_whitespace(next));
        Some(opens_word(previous, next) || !closes)
    });
}

/// Opens both quotes of each `"'` and `'"` before a word: a quotation
/// starting with another one.
fn open_adjacent_quotes(glyphs: &mut [Glyph]) {
    for (outer, inner) in [(DOUBLE, SINGLE), (SINGLE, DOUBLE)] {
        for at in 2..glyphs.len() {
            if glyphs[at - 2].is(outer.straight)
                && glyphs[at - 1].is(inner.straight)
                && is_word(glyphs[at])
            {
                glyphs[at - 2].char = outer.opening;
                glyphs[at - 1].char = inner.opening;
            }
        }
    }
}

/// Curls each straight quote of `pair` in `glyphs` that `opens` decides, from
/// the glyph before it and those after it: `Some(true)` for an opening one,
/// `Some(false)` for a closing one, `None` to leave it for later.
///
/// Every decision sees the glyphs as they were before the first one, as those
/// of one regular-expression substitution do.
fn curl(
    glyphs: &mut [Glyph],
    before: char,
    pair: QuotePair,
    opens: impl Fn(Glyph, &[Glyph]) -> Option<bool>,
) {
    let decided: Vec<(usize, bool)> = glyphs
        .iter()
        .enumerate()
        .filter(|(_, glyph)| glyph.is(pair.straight))
        .filter_map(|(at, _)| {
            let previous = at
                .checked_sub(1)
                .map_or(Glyph::plain(before), |previous| glyphs[previous]);
            Some((at, opens(previous, &glyphs[at + 1..])?))
        })
        .collect();
    for (at, opens) in decided {
        glyphs[at].char = if opens { pair.opening } else { pair.closing };
    }
}

/// Whether a quote before `next` abbreviates a decade: `the '80s`.
fn starts_decade(next: &[Glyph]) -> bool {
    matches!(next, [tens, ones, s, ..]
        if tens.char.is_ascii_digit() && ones.char.is_ascii_digit() && s.is('s'))
}

/// Whether a quote closes although an opening bracket or a dash is before it,
/// since a blank follows, or a punctuation mark and a blank.
fn closes_after_opener(previous: Glyph, next: &[Glyph]) -> bool {
    is_opener(previous)
        && match next {
            [blank, ..] if blank.is(' ') => true,
            [mark, blank, ..] => is_punctuation(*mark) && blank.is(' '),
            _ => false,
        }
}

/// Whether a quote opens the word or the punctuation after it, standing after
/// a blank, an opening bracket or a dash.
fn opens_word(previous: Glyph, next: &[Glyph]) -> bool {
    (is_opener(previous)
        || is_whitespace(previous)
        || previous.is('\u{200B}')
        || previous.is('\u{200C}'))
        && next
            .first()
            .is_some_and(|&next| is_word(next) || is_punctuation(next))
}

/// Whether `glyph` is an opening bracket or a dash.
fn is_opener(glyph: Glyph) -> bool {
    !glyph.escaped && matches!(glyph.char, '[' | '(' | '{' | '-' | '\u{2013}' | '\u{2014}')
}

fn is_whitespace(glyph: Glyph) -> bool {
    glyph.char.is_whitespace()
}

/// Whether `glyph` is a character of a word, as Python's `\w` reads one.
fn is_word(glyph: Glyph) -> bool {
    glyph.char.is_alphanumeric() || glyph.char == '_'
}

/// Whether `glyph` is in docutils' `punct` class, which holds the space but
/// neither `&` nor a curly quote.
fn is_punctuation(glyph: Glyph) -> bool {
    !glyph.escaped
        && (glyph.char == ' ' || (glyph.char.is_ascii_punctuation() && glyph.char != '&'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{AdvisoryTitle, InventorySelector, ScriptPosition};

    #[test]
    fn test_apply_smart_typography_converts_triple_hyphen_to_em_dash() {
        // Given
        let text = "wait---no";

        // When
        let result = apply_smart_typography(text, ' ');

        // Then
        assert_eq!(result, "wait\u{2014}no");
    }

    #[test]
    fn test_apply_smart_typography_converts_double_hyphen_to_en_dash() {
        // Given
        let text = "pages 10--20";

        // When
        let result = apply_smart_typography(text, ' ');

        // Then
        assert_eq!(result, "pages 10\u{2013}20");
    }

    #[test]
    fn test_apply_smart_typography_converts_triple_dot_to_ellipsis() {
        // Given
        let text = "Wait... what";

        // When
        let result = apply_smart_typography(text, ' ');

        // Then
        assert_eq!(result, "Wait\u{2026} what");
    }

    #[test]
    fn test_apply_smart_typography_leaves_single_hyphen_untouched() {
        // Given
        let text = "well-known issue";

        // When
        let result = apply_smart_typography(text, ' ');

        // Then
        assert_eq!(result, "well-known issue");
    }

    #[test]
    fn test_apply_smart_typography_leaves_single_or_double_dot_untouched() {
        // Given
        let text = "e.g. a file, or a.b pair";

        // When
        let result = apply_smart_typography(text, ' ');

        // Then
        assert_eq!(result, "e.g. a file, or a.b pair");
    }

    #[test]
    fn test_apply_smart_typography_handles_multiple_occurrences() {
        // Given
        let text = "a--b---c...d";

        // When
        let result = apply_smart_typography(text, ' ');

        // Then
        assert_eq!(result, "a\u{2013}b\u{2014}c\u{2026}d");
    }

    #[test]
    fn test_apply_smart_typography_does_not_leave_leftover_hyphen_after_em_dash() {
        // Given — exactly three hyphens should not become en dash + hyphen
        let text = "---";

        // When
        let result = apply_smart_typography(text, ' ');

        // Then
        assert_eq!(result, "\u{2014}");
    }

    #[test]
    fn test_apply_smart_typography_handles_four_hyphens_as_em_dash_plus_hyphen() {
        // Given
        let text = "----";

        // When
        let result = apply_smart_typography(text, ' ');

        // Then
        assert_eq!(result, "\u{2014}-");
    }

    #[test]
    fn test_apply_smart_typography_empty_string_returns_empty() {
        assert_eq!(apply_smart_typography("", ' '), "");
    }

    /// `text`, written with its backslashes, set after a blank.
    fn set(text: &str) -> String {
        let escaped = crate::inline::escapes::EscapedText::new(text);
        unescape(&apply_smart_typography(escaped.as_str(), ' '))
    }

    #[test]
    fn test_apply_smart_typography_curls_quotes_as_docutils_does() {
        // Given / When / Then — each checked against docutils 0.22's
        // `educate_tokens(…, "qDe", "en")`
        for (written, shown) in [
            (r#""Quoted" text, it's here."#, "“Quoted” text, it’s here."),
            (r#""'Both' of them""#, "“‘Both’ of them”"),
            (r#"'"Both" of them'"#, "‘“Both” of them’"),
            ("the '80s, the dogs' 'x'", "the ’80s, the dogs’ ‘x’"),
            (r#"("a") ['b'] --"c"--"#, "(“a”) [‘b’] –“c”–"),
            (r#"(" x (". y"#, "(” x (”. y"),
            (r#"a " b ' c"#, "a “ b ‘ c"),
            (r#"6" of 5'"#, "6” of 5’"),
            (r#" "& ("&"#, " “& (”&"),
        ] {
            assert_eq!(set(written), shown, "{written}");
        }
    }

    #[test]
    fn test_apply_smart_typography_keeps_escaped_characters() {
        // Given / When / Then
        for (written, shown) in [
            (r#"\"a\" it\'s"#, r#""a" it's"#),
            (r"\... \-- \---", "... -- -\u{2013}"),
            (r#"\-"a""#, "-”a”"),
        ] {
            assert_eq!(set(written), shown, "{written}");
        }
    }

    #[test]
    fn test_apply_smart_typography_reads_spaced_dots_as_an_ellipsis() {
        assert_eq!(set("a . . . b"), "a \u{2026} b");
    }

    #[test]
    fn test_apply_smart_typography_sees_the_character_before() {
        // Given / When / Then
        assert_eq!(apply_smart_typography("\"", 'a'), "”");
        assert_eq!(apply_smart_typography("\"", ' '), "“");
        assert_eq!(apply_smart_typography("'s", '"'), "’s");
    }

    #[test]
    fn test_read_glyphs_marks_only_the_characters_typography_reads() {
        // Given / When
        let glyphs = read_glyphs("\0-\0(-");

        // Then
        let escaped: Vec<bool> = glyphs.iter().map(|glyph| glyph.escaped).collect();
        assert_eq!(escaped, [false, true, false, false, false]);
    }

    #[test]
    fn test_replace_runs_replaces_from_the_left() {
        // Given
        let glyphs = read_glyphs("-----a---");

        // When
        let replaced = replace_runs(&glyphs, "---", '=');

        // Then
        assert_eq!(replaced, read_glyphs("=--a="));
    }

    #[test]
    fn test_glyph_classes_hold_what_docutils_puts_in_them() {
        // Given / When / Then
        let every = |chars: &str, class: fn(Glyph) -> bool| {
            chars.chars().all(|char| class(Glyph::plain(char)))
        };
        let none = |chars: &str, class: fn(Glyph) -> bool| {
            !chars.chars().any(|char| class(Glyph::plain(char)))
        };
        assert!(every("[({-–—", is_opener) && none(")a \"", is_opener));
        assert!(every("aé_1", is_word) && none("- '’", is_word));
        assert!(every(" !\"'~", is_punctuation) && none("&a’…", is_punctuation));
        assert!(every(" \n\u{A0}", is_whitespace) && none("a\u{200B}", is_whitespace));
    }

    #[test]
    fn test_quote_rules_read_their_surroundings() {
        // Given
        let glyph = Glyph::plain;

        // When / Then
        assert!(starts_decade(&read_glyphs("80s")) && !starts_decade(&read_glyphs("8s")));
        assert!(closes_after_opener(glyph('('), &read_glyphs(". ")));
        assert!(!closes_after_opener(glyph('('), &read_glyphs("a ")));
        assert!(!closes_after_opener(glyph('a'), &read_glyphs(" ")));
        assert!(opens_word(glyph('\u{200B}'), &read_glyphs("a")));
        assert!(!opens_word(glyph('a'), &read_glyphs("a")) && !opens_word(glyph(' '), &[]));
    }

    #[test]
    fn test_curl_decides_over_the_glyphs_as_written() {
        // Given
        let mut glyphs = read_glyphs("''");

        // When — a quote opens only when a straight one is next
        curl(&mut glyphs, ' ', SINGLE, |_, next| {
            next.first().map(|next| next.is('\''))
        });

        // Then
        assert_eq!(glyphs, read_glyphs("‘'"));
    }

    #[test]
    fn test_typeset_nodes_carries_the_context_across_nodes() {
        // Given
        let text = |text: &str| InlineNode::Text(text.to_string());
        let literal = || InlineNode::Literal("it's".to_string());
        let mut nodes = [text("\""), literal(), text("\" and '")];

        // When
        typeset_nodes(&mut nodes);

        // Then
        assert_eq!(nodes, [text("“"), literal(), text("” and ‘")]);
    }

    #[test]
    fn test_typeset_node_typesets_a_target_only_where_it_is_shown_as_text() {
        // Given
        let label = |target: &str, link| InlineNode::Reference {
            display: None,
            target: target.to_string(),
            link,
            span: None,
            inventory: InventorySelector::Any,
        };
        let document = |target: &str, link| InlineNode::DocReference {
            display: None,
            target: target.to_string(),
            link,
            span: None,
            inventory: InventorySelector::Any,
        };
        let entity = |display: &str, link| InlineNode::EntityReference {
            role: "req".to_string(),
            target: "it's".to_string(),
            display: display.to_string(),
            link,
            span: None,
        };

        for (mut node, expected) in [
            (entity("it's", true), entity("it's", true)),
            (entity("it's", false), entity("it’s", false)),
            (label("it's", true), label("it's", true)),
            (label("it's", false), label("it’s", false)),
            (document("it's", true), document("it's", true)),
            (document("it's", false), document("it’s", false)),
        ] {
            // When
            typeset_node(&mut node, ' ');

            // Then
            assert_eq!(node, expected);
        }
    }

    #[test]
    fn test_typeset_node_typesets_prose_only() {
        // Given
        let text = || "it's 1--2".to_string();
        let script = |text| InlineNode::Script {
            position: ScriptPosition::Superscript,
            text,
            classes: Vec::new(),
        };
        let anonymous = |text| InlineNode::AnonymousReference { text, span: None };
        let emphasis = |text| InlineNode::Emphasis(vec![InlineNode::Text(text)]);
        let strong = |text| InlineNode::Strong(vec![InlineNode::Text(text)]);
        let struck = |text| InlineNode::Strikethrough(vec![InlineNode::Text(text)]);
        let classed = |text| InlineNode::Span {
            content: vec![InlineNode::Text(text)],
            classes: Vec::new(),
        };

        // When / Then
        for prose in [
            InlineNode::Text,
            emphasis,
            strong,
            struck,
            classed,
            InlineNode::TitleReference,
            script,
            anonymous,
        ] {
            let mut node = prose(text());
            typeset_node(&mut node, ' ');
            assert_eq!(node, prose("it’s 1–2".to_string()));
        }
        for code in [InlineNode::Literal, InlineNode::Program] {
            let mut node = code(text());
            typeset_node(&mut node, ' ');
            assert_eq!(node, code(text()));
        }
    }

    #[test]
    fn test_typeset_node_keeps_the_name_of_an_embedded_target() {
        // Given
        let link = |text: &str, name: Option<&str>| InlineNode::Hyperlink {
            text: vec![InlineNode::Text(text.to_string())],
            target: HyperlinkTarget::Embedded {
                name: name.map(TargetName::new),
                destination: LinkDestination::Uri("https://e.com/a--b".to_string()),
            },
            span: None,
        };

        // When / Then — an address is shown as it is
        for (mut node, set) in [
            (link("It's", None), link("It’s", Some("it's"))),
            (link("Plain", None), link("Plain", None)),
            (
                link("https://e.com/a--b", None),
                link("https://e.com/a--b", None),
            ),
        ] {
            typeset_node(&mut node, ' ');
            assert_eq!(node, set);
        }
    }

    #[test]
    fn test_shows_uri_compares_the_text_without_its_escapes() {
        // Given
        let uri = LinkDestination::Uri("https://e.com/a--b".to_string());
        let escaped = format!("https://e.com/a{MARKER}--b");

        // When / Then
        assert!(shows_uri("https://e.com/a--b", &uri));
        assert!(shows_uri(&escaped, &uri));
        assert!(!shows_uri("a--b", &uri));
        assert!(!shows_uri(
            "a",
            &LinkDestination::Name(TargetName::new("a"))
        ));
    }

    #[test]
    fn test_typeset_node_sets_the_text_of_a_link_that_names_nothing() {
        // Given
        let link = |text: &str, target: &HyperlinkTarget| InlineNode::Hyperlink {
            text: vec![InlineNode::Text(text.to_string())],
            target: target.clone(),
            span: None,
        };
        let written = HyperlinkTarget::Uri {
            uri: rinx_ast::LinkAddress::new("https://e.com/a--b").expect("an address"),
            title: AdvisoryTitle::new("it's"),
            attributes: None,
        };
        let mail = HyperlinkTarget::autolink(
            rinx_ast::LinkAddress::new("mailto:a--b@e.com").expect("an address"),
        );

        // When / Then — an address is shown as it is, whatever its URI
        for (text, target, set) in [
            ("It's", written, "It’s"),
            ("a--b@e.com", mail, "a--b@e.com"),
        ] {
            let mut node = link(text, &target);
            typeset_node(&mut node, ' ');
            assert_eq!(node, link(set, &target));
        }
    }

    #[test]
    fn test_typeset_nodes_after_looks_past_raw_html_for_the_character_before() {
        // Given — `<b title="x">"a"</b><br>"c"`, with a hard line break
        let nodes = |texts: [&str; 3]| {
            let [a, b, c] = texts.map(|text| InlineNode::Text(text.to_string()));
            let raw = |html: &str| InlineNode::RawHtml(html.to_string());
            vec![
                raw("<b title=\"x\">"),
                a,
                raw("</b>"),
                b,
                InlineNode::LineBreak,
                c,
            ]
        };
        let mut written = nodes(["\"a\"", "'s", "\"c\""]);

        // When
        typeset_nodes(&mut written);

        // Then
        assert_eq!(written, nodes(["“a”", "’s", "“c”"]));
    }

    #[test]
    fn test_typeset_nodes_after_carries_the_context_into_nested_content() {
        // Given — `"*it's **"a"***"`, the last quote closing after nested markup
        let text = |text: &str| InlineNode::Text(text.to_string());
        let markup = |first: &str, second: &str| {
            vec![InlineNode::Emphasis(vec![
                text(first),
                InlineNode::Strong(vec![InlineNode::Literal("it's".to_string()), text(second)]),
            ])]
        };
        let mut nodes = markup("\"it's", "\"--");

        // When
        typeset_nodes_after(&mut nodes, ' ');

        // Then
        assert_eq!(nodes, markup("“it’s", "”–"));
    }

    #[test]
    fn test_named_by_joins_the_text_of_nested_content() {
        // Given
        let content = [
            InlineNode::Text("a\u{0}*".to_string()),
            InlineNode::Strong(vec![InlineNode::Text(" B".to_string())]),
        ];

        // When / Then
        assert_eq!(named_by(&content), TargetName::new("a* b"));
    }
}
