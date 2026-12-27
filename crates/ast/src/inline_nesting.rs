//! How deep inline content may nest.
//!
//! Every phase recurses over nested inline content — to serialize, clone,
//! compare, render and drop it — so without a limit a text nested deeply
//! enough overflows the stack, which aborts the process. The parser applies
//! [`limit_inline_nesting`] to what a document holds, and a container refuses
//! to be read back from an `.ast` that nests deeper (`container_content`).

use crate::inline_children::inline_nodes;
use crate::inline_node::InlineNode;
use crate::span::Span;

/// How many emphases, strong emphases and links may be written inside each
/// other.
///
/// A limit of rinx's own, and a deliberate deviation from MyST-Parser, which
/// draws any number of them: markdown-it's `maxNesting` counts link texts and
/// image descriptions, but not emphasis. It is many times what real text
/// nests, and counts on top of the blocks around the text:
/// `crates/worker/tests/integration/nesting_depth.rs` takes the deepest text
/// in the deepest block through every phase.
pub const MAX_INLINE_NESTING: usize = 20;

/// Markup [`limit_inline_nesting`] took away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InlineTooDeep {
    /// Where the first of it was written, as far as it or what it holds has a
    /// position.
    pub span: Option<Span>,
}

/// Takes away the containers of `inlines` nested deeper than
/// [`MAX_INLINE_NESTING`], leaving what they hold in their place, and says
/// whether there were any. Text, references and images all stay. `around` is
/// how many containers `inlines` stand in themselves.
///
/// Safe on content of any depth: nothing below the limit is recursed into,
/// not even to drop it.
pub fn limit_inline_nesting(inlines: &mut Vec<InlineNode>, around: usize) -> Option<InlineTooDeep> {
    limit_to(inlines, MAX_INLINE_NESTING.saturating_sub(around))
}

/// [`limit_inline_nesting`] for a list that may hold `levels` containers
/// inside each other.
fn limit_to(inlines: &mut Vec<InlineNode>, levels: usize) -> Option<InlineTooDeep> {
    if levels > 0 {
        let mut first = None;
        for children in inlines.iter_mut().filter_map(InlineNode::children_mut) {
            let found = limit_to(children, levels - 1);
            first = first.or(found);
        }
        return first;
    }
    let container = inlines.iter().find(|node| node.children().is_some())?;
    let too_deep = InlineTooDeep {
        span: inline_nodes(std::slice::from_ref(container)).find_map(InlineNode::span),
    };
    *inlines = without_containers(std::mem::take(inlines));
    Some(too_deep)
}

/// `inlines` with every container replaced by what it holds.
fn without_containers(inlines: Vec<InlineNode>) -> Vec<InlineNode> {
    let mut kept = Vec::with_capacity(inlines.len());
    // What is still to be looked at, the next one last.
    let mut waiting: Vec<InlineNode> = inlines.into_iter().rev().collect();
    while let Some(mut node) = waiting.pop() {
        match node.children_mut() {
            Some(children) => waiting.extend(std::mem::take(children).into_iter().rev()),
            None => kept.push(node),
        }
    }
    kept
}

/// How many containers `inlines` hold inside each other. Recurses, so only
/// for content whose containers were read by `container_content`.
pub(crate) fn nesting(inlines: &[InlineNode]) -> usize {
    inlines
        .iter()
        .filter_map(InlineNode::children)
        .map(|children| 1 + nesting(children))
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HyperlinkTarget, Position, TargetName, inline_plain_text};

    fn text(value: &str) -> InlineNode {
        InlineNode::Text(value.to_string())
    }

    /// `core` with `levels` strong emphases around it, each between two texts.
    fn nested(core: Vec<InlineNode>, levels: usize) -> Vec<InlineNode> {
        (0..levels).fold(core, |content, _| {
            vec![text("<"), InlineNode::Strong(content), text(">")]
        })
    }

    #[test]
    fn test_limit_inline_nesting_leaves_content_at_the_limit_alone() {
        // Given
        let mut inlines = nested(vec![text("core")], MAX_INLINE_NESTING);
        let written = inlines.clone();

        // When
        let too_deep = limit_inline_nesting(&mut inlines, 0);

        // Then
        assert_eq!(too_deep, None);
        assert_eq!(inlines, written);
    }

    #[test]
    fn test_limit_inline_nesting_keeps_the_text_of_the_markup_it_takes_away() {
        // Given
        let mut inlines = nested(vec![text("core")], MAX_INLINE_NESTING + 3);
        let written = inline_plain_text(&inlines);

        // When
        let too_deep = limit_inline_nesting(&mut inlines, 0);

        // Then
        assert_eq!(too_deep, Some(InlineTooDeep { span: None }));
        assert_eq!(nesting(&inlines), MAX_INLINE_NESTING);
        assert_eq!(inline_plain_text(&inlines), written);
    }

    #[test]
    fn test_limit_inline_nesting_counts_the_containers_around() {
        // Given
        for (around, left) in [
            (MAX_INLINE_NESTING - 2, 2),
            (MAX_INLINE_NESTING, 0),
            (MAX_INLINE_NESTING + 5, 0),
        ] {
            let mut inlines = nested(vec![text("core")], 3);

            // When
            let too_deep = limit_inline_nesting(&mut inlines, around);

            // Then
            assert!(too_deep.is_some());
            assert_eq!(nesting(&inlines), left, "{around}");
        }
    }

    #[test]
    fn test_limit_inline_nesting_keeps_a_reference_and_says_where_it_was() {
        // Given
        let at = Span::new(Position::new(3, 1), Position::new(3, 9));
        let reference = InlineNode::EquationReference {
            label: "euler".to_string(),
            link: true,
            span: Some(at),
        };
        let mut inlines = nested(vec![reference.clone()], MAX_INLINE_NESTING + 1);

        // When
        let too_deep = limit_inline_nesting(&mut inlines, 0);

        // Then
        assert_eq!(too_deep, Some(InlineTooDeep { span: Some(at) }));
        assert!(inline_nodes(&inlines).any(|node| *node == reference));
    }

    #[test]
    fn test_limit_inline_nesting_survives_content_of_any_depth() {
        // Given
        let mut inlines = nested(vec![text("core")], 200_000);

        // When
        let too_deep = limit_inline_nesting(&mut inlines, 0);

        // Then — dropping it is safe, too
        assert!(too_deep.is_some());
        assert_eq!(nesting(&inlines), MAX_INLINE_NESTING);
    }

    #[test]
    fn test_without_containers_keeps_the_order() {
        // Given
        let inlines = nested(nested(vec![text("a"), text("b")], 1), 1);

        // When
        let kept = without_containers(inlines);

        // Then
        assert_eq!(inline_plain_text(&kept), "<<ab>>");
        assert_eq!(nesting(&kept), 0);
    }

    #[test]
    fn test_nesting_counts_the_deepest_container() {
        // Given
        let mut inlines = nested(vec![text("core")], 2);
        inlines.push(InlineNode::Hyperlink {
            text: nested(Vec::new(), 2),
            target: HyperlinkTarget::Reference(TargetName::new("x")),
            span: None,
        });

        // When / Then
        assert_eq!(nesting(&inlines), 3);
        assert_eq!(nesting(&[text("flat")]), 0);
        assert_eq!(nesting(&[]), 0);
    }

    #[test]
    fn test_content_at_the_limit_round_trips_and_deeper_content_is_refused() {
        // Given
        let deepest = nested(vec![text("core")], MAX_INLINE_NESTING);
        let deeper = nested(vec![text("core")], MAX_INLINE_NESTING + 1);

        // When
        let read = |inlines: &[InlineNode]| {
            let json = serde_json::to_string(inlines).expect("serializes");
            serde_json::from_str::<Vec<InlineNode>>(&json)
        };

        // Then
        assert_eq!(read(&deepest).expect("within the limit"), deepest);
        let error = read(&deeper).expect_err("too deep").to_string();
        assert!(error.contains("nests more than 20 deep"), "{error}");
    }
}
