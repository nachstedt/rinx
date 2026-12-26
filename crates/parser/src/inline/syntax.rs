//! Recording the names an inline construct writes, for an editor colouring
//! them — see [`rinx_ast::SyntaxTable`]: a role's `:name:`, what a reference
//! leads to, the name an inline target defines, a `|substitution|`.
//!
//! Read off the text the scan matched, once it knows what node the match
//! made, so only a construct the scan read as a role or reference is
//! coloured as one.

use std::ops::Range;

use rinx_ast::{InlineNode, TokenKind, TokenModifier, TokenModifiers};

use super::backquotes::backquotes;
use super::escapes::EscapedText;
use super::source_map::SourceMap;
use crate::context::ParseCtx;
use crate::explicit_title::{link_target_bytes, target_bytes};

/// Records the names in `matched`, which the scan read into `node` at byte
/// `offset` of the text `map` positions.
pub(super) fn record_inline_syntax(
    matched: &str,
    node: &InlineNode,
    offset: usize,
    map: &SourceMap,
    ctx: &ParseCtx<'_>,
) {
    for (kind, range) in inline_tokens(matched, node) {
        let span = map.span(offset + range.start, offset + range.end, ctx);
        if kind == TokenKind::Role && matches!(node, InlineNode::Text(_)) {
            let name = matched[range].trim_matches(':');
            if ctx.ignores_role(name) {
                ctx.record_ignored_role(name, span);
            }
        }
        let modifiers = match node {
            InlineNode::InternalTarget { .. } => {
                TokenModifiers::NONE.with(TokenModifier::Declaration)
            }
            _ => TokenModifiers::NONE,
        };
        ctx.record_token(kind, modifiers, span);
    }
}

/// The names `matched`, read into `node`, writes, as byte ranges of it.
fn inline_tokens(matched: &str, node: &InlineNode) -> Vec<(TokenKind, Range<usize>)> {
    if matches!(node, InlineNode::SubstitutionReference { .. }) {
        return vec![(TokenKind::Substitution, substitution_range(matched))];
    }
    if matches!(node, InlineNode::InternalTarget { .. }) {
        return vec![(TokenKind::Reference, internal_target_name(matched))];
    }
    let mut tokens = Vec::new();
    let Some((open, close)) = backquotes(matched) else {
        // A bare `name_` or `name__`: the name is the target.
        if leads_somewhere(node) {
            let name = matched.trim_end_matches('_');
            tokens.push((TokenKind::Reference, 0..name.len()));
        }
        return tokens;
    };
    if matched.starts_with(':') && matched[..open].ends_with(':') {
        tokens.push((TokenKind::Role, 0..open));
    }
    let content = &matched[open + 1..close];
    let target = if matched[close + 1..].starts_with('_') {
        Some(link_target_bytes(content)).filter(|target| !target.is_empty())
    } else {
        reference_range(EscapedText::new(content).as_str(), node)
    };
    if let Some(target) = target {
        let content = open + 1;
        tokens.push((
            TokenKind::Reference,
            content + target.start..content + target.end,
        ));
    }
    let after = &matched[close + 1..];
    if after.len() > 1 && after.starts_with(':') && after.ends_with(':') {
        tokens.push((TokenKind::Role, close + 1..matched.len()));
    }
    tokens
}

/// What `node`, read from a role's `content`, leads to, as a byte range of that
/// content; none when it leads nowhere. The content has a marker for each
/// escaping backslash.
pub(crate) fn reference_range(content: &str, node: &InlineNode) -> Option<Range<usize>> {
    leads_somewhere(node)
        .then(|| target_bytes(content))
        .filter(|target| !target.is_empty())
}

/// The name in `matched`, an inline internal target: what stands between its
/// `` _` `` and its closing backquote.
pub(super) fn internal_target_name(matched: &str) -> Range<usize> {
    "_`".len()..matched.len() - "`".len()
}

/// A substitution's `|name|`, without the `_` or `__` that makes it a
/// reference too.
fn substitution_range(matched: &str) -> Range<usize> {
    0..matched.trim_end_matches('_').len()
}

/// Whether `node` leads somewhere — a cross-reference or a hyperlink —
/// rather than only marking text up.
const fn leads_somewhere(node: &InlineNode) -> bool {
    matches!(
        node,
        InlineNode::Reference { .. }
            | InlineNode::Hyperlink { .. }
            | InlineNode::MarkdownLink(_)
            | InlineNode::AnonymousReference { .. }
            | InlineNode::AnonymousHyperlink { .. }
            | InlineNode::TermReference { .. }
            | InlineNode::DomainObjectReference { .. }
            | InlineNode::OptionReference { .. }
            | InlineNode::AnyReference { .. }
            | InlineNode::DocReference { .. }
            | InlineNode::NumberReference { .. }
            | InlineNode::RegistryReference { .. }
            | InlineNode::DocutilsPepReference { .. }
            | InlineNode::DocutilsRfcReference { .. }
            | InlineNode::DownloadReference { .. }
            | InlineNode::EntityReference { .. }
            | InlineNode::EquationReference { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{Position, Span, SyntaxToken};

    /// The tokens a paragraph of `text` on line 1 records.
    fn tokens(text: &str) -> Vec<(TokenKind, u32, u32)> {
        crate::blocks::parse_source_map("test.rst", text)
            .syntax
            .tokens
            .iter()
            .map(|token| (token.kind, token.span.start.column, token.span.end.column))
            .collect()
    }

    #[test]
    fn test_a_prefix_role_records_its_name_and_target() {
        // When
        let found = tokens("See :ref:`install`.");

        // Then
        assert_eq!(
            found,
            vec![(TokenKind::Role, 5, 10), (TokenKind::Reference, 11, 18)]
        );
    }

    #[test]
    fn test_an_explicit_title_records_only_the_target_as_the_reference() {
        // When
        let found = tokens(":doc:`the guide <guide>`");

        // Then
        assert_eq!(
            found,
            vec![(TokenKind::Role, 1, 6), (TokenKind::Reference, 18, 23)]
        );
    }

    #[test]
    fn test_an_escaped_bracket_is_part_of_the_reference() {
        // Given / When
        let found = tokens(r":meth:`error_\<n\>`");

        // Then
        assert_eq!(
            found,
            [(TokenKind::Role, 1, 7), (TokenKind::Reference, 8, 19)]
        );
    }

    #[test]
    fn test_an_inline_target_records_its_name_as_a_declaration() {
        // When
        let map = crate::blocks::parse_source_map("test.rst", "An _`inline spot` here.");

        // Then
        let [token] = map.syntax.tokens.as_slice() else {
            panic!("{:?}", map.syntax.tokens);
        };
        assert_eq!(token.kind, TokenKind::Reference);
        assert!(token.modifiers.contains(TokenModifier::Declaration));
        assert_eq!((token.span.start.column, token.span.end.column), (6, 17));
    }

    #[test]
    fn test_internal_target_name_is_what_the_backquotes_hold() {
        // When / Then
        assert_eq!(internal_target_name("_`ab`"), 2..4);
    }

    #[test]
    fn test_a_domain_role_records_its_whole_name() {
        // When
        let found = tokens(":py:func:`open`");

        // Then
        assert_eq!(
            found,
            vec![(TokenKind::Role, 1, 10), (TokenKind::Reference, 11, 15)]
        );
    }

    #[test]
    fn test_a_suffix_role_records_its_name_after_the_text() {
        // When
        let found = tokens("`install`:ref:");

        // Then
        assert_eq!(
            found,
            vec![(TokenKind::Reference, 2, 9), (TokenKind::Role, 10, 15)]
        );
    }

    #[test]
    fn test_a_role_that_leads_nowhere_records_only_its_name() {
        // When
        let found = tokens(":math:`x^2`");

        // Then
        assert_eq!(found, vec![(TokenKind::Role, 1, 7)]);
    }

    #[test]
    fn test_a_named_reference_records_its_name_without_the_underscore() {
        // When
        let found = tokens("Read install_ now.");

        // Then
        assert_eq!(found, vec![(TokenKind::Reference, 6, 13)]);
    }

    #[test]
    fn test_a_phrased_hyperlink_records_its_address() {
        // When
        let found = tokens("`Python <https://python.org>`_");

        // Then
        assert_eq!(found, vec![(TokenKind::Reference, 10, 28)]);
    }

    #[test]
    fn test_a_substitution_reference_is_recorded_before_it_is_resolved() {
        // When
        let map = crate::blocks::parse_source_map(
            "test.rst",
            "A |name| here.\n\n.. |name| replace:: text\n",
        );

        // Then
        assert!(map.syntax.tokens.contains(&SyntaxToken {
            kind: TokenKind::Substitution,
            modifiers: TokenModifiers::NONE,
            span: Span::new(Position::new(1, 3), Position::new(1, 9)),
        }));
    }

    #[test]
    fn test_an_inline_literal_records_nothing() {
        // When / Then
        assert_eq!(tokens("``:ref:`x```"), Vec::new());
    }

    #[test]
    fn test_substitution_range_drops_a_reference_underscore() {
        // When / Then
        assert_eq!(substitution_range("|logo|__"), 0..6);
    }
}
