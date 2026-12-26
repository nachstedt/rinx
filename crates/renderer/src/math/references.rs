//! The references of a formula that lead nowhere: an `\eqref` whose `\label` stands
//! in another formula, in none, or on a line without a number.
//!
//! `math-core` says that there is one, but not which, and draws it as a link that
//! shows `(??)`. The label is read back from the address of that link.

use percent_encoding::percent_decode_str;
use rinx_ast::Span;

use crate::link::LinkWriter;
use crate::{BrokenLink, BrokenLinkKind};

/// How `math-core` starts the link of an `\eqref`, up to the label.
const LINK_START: &str = "<a href=\"#";

/// What a reference that leads nowhere shows, in `math-core` and in rinx.
const UNKNOWN_NUMBER: &str = "(??)";

/// Writes `mathml`, which has references that lead nowhere, with each of them drawn
/// as any other broken link, and reports each of their labels once, at `span`.
pub(super) fn write_with_broken_references(
    html: &mut LinkWriter<'_>,
    mathml: &str,
    span: Option<Span>,
    broken_links: &mut Vec<BrokenLink>,
) {
    let mut labels = Vec::new();
    // The number of an equation may be `??` as well, by a `\tag`.
    let defines = |label: &str| mathml.contains(&format!(" id=\"{label}\""));
    let mut rest = mathml;
    while let Some((before, label, after)) = next_broken_reference(rest, defines) {
        html.push_str(before);
        html.write_broken_link("#", UNKNOWN_NUMBER);
        if !labels.contains(&label) {
            labels.push(label);
        }
        rest = after;
    }
    html.push_str(rest);

    broken_links.extend(labels.into_iter().map(|label| BrokenLink {
        kind: BrokenLinkKind::LatexEquationReference,
        target: percent_decode_str(label).decode_utf8_lossy().into_owned(),
        span,
    }));
}

/// The first reference of `mathml` that leads nowhere: what stands before it, its
/// label as the address has it, and what follows it. `defines` says whether the
/// formula has a label.
fn next_broken_reference(
    mathml: &str,
    defines: impl Fn(&str) -> bool,
) -> Option<(&str, &str, &str)> {
    mathml.match_indices(LINK_START).find_map(|(start, _)| {
        let (label, link) = mathml[start + LINK_START.len()..].split_once("\">")?;
        let after = link.strip_prefix(UNKNOWN_NUMBER)?.strip_prefix("</a>")?;
        (!defines(label)).then_some((&mathml[..start], label, after))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::LinkState;
    use crate::math::MathRenderer;
    use math_core::MathDisplay;
    use rinx_ast::Position;

    #[test]
    fn test_next_broken_reference_passes_over_one_that_leads_somewhere() {
        // Given
        let mathml = "<a href=\"#a\">(1)</a> <a href=\"#o\">(??)</a> \
                      <a href=\"#b%20c\">(??)</a> x";
        let defines = |label: &str| label == "o";

        // When
        let found = next_broken_reference(mathml, defines);

        // Then
        let before = "<a href=\"#a\">(1)</a> <a href=\"#o\">(??)</a> ";
        assert_eq!(found, Some((before, "b%20c", " x")));
        assert_eq!(next_broken_reference(before, defines), None);
    }

    #[test]
    fn test_each_broken_reference_is_marked_and_each_label_reported_once() {
        // Given
        let link = |label: &str| format!("<a href=\"#{label}\">(??)</a>");
        let mathml = format!("{} + {} + {}", link("b%20c"), link("d"), link("b%20c"));
        let span = Some(Span::new(Position::new(4, 2), Position::new(4, 7)));
        let marked = |tag: &str| format!("<{tag} class=\"broken-link\">(??)</");

        for (state, tag) in [
            (LinkState::Outside, "a href=\"#\""),
            (LinkState::Inside, "span"),
        ] {
            // When
            let (mut html, mut broken) = (String::new(), Vec::new());
            let mut writer = LinkWriter::new(&mut html, state);
            write_with_broken_references(&mut writer, &mathml, span, &mut broken);

            // Then
            assert_eq!(html.matches(&marked(tag)).count(), 3, "{html}");
            assert_eq!(html.matches("(??)").count(), 3, "{html}");
            let reported = ["b c", "d"].map(|label| BrokenLink {
                kind: BrokenLinkKind::LatexEquationReference,
                target: label.to_string(),
                span,
            });
            assert_eq!(broken, reported);
        }
    }

    #[test]
    fn test_a_reference_to_a_tag_of_question_marks_leads_somewhere() {
        // Given
        let latex = r"\begin{align}c \tag{??} \label{own 2} \eqref{own 2} \eqref{nope}\end{align}";
        let formula = MathRenderer::new().to_html(latex, MathDisplay::Block);
        let formula = formula.expect("it is valid LaTeX");

        // When
        let (mut html, mut broken) = (String::new(), Vec::new());
        let mut writer = LinkWriter::new(&mut html, LinkState::Outside);
        formula.write(&mut writer, None, &mut broken);

        // Then
        let targets: Vec<_> = broken.iter().map(|link| link.target.as_str()).collect();
        assert_eq!(targets, ["nope"]);
        assert!(html.contains("<a href=\"#own%202\">(??)</a>"), "{html}");
    }
}
