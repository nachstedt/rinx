//! Rendering math within a text (`:math:`, or `$x$` in Markdown) and `:eq:` (a
//! reference to a numbered equation).
//!
//! They sit together because they are two halves of one feature, but they are
//! dispatched differently: `:math:` needs nothing but the LaTeX, while `:eq:`
//! must resolve against the project index like any other cross-reference.

use std::fmt::Write as _;

use math_core::MathDisplay;
use rinx_ast::{InventorySelector, SourceFormat, Span, TargetName};
use rinx_index::{EquationLocation, NameLookup, NamesView};

use super::RefText;
use crate::link::LinkWriter;
use crate::math::{MathError, assemble_latex, refused_latex};
use crate::resolution::{
    Found, FullName, Lookup, ambiguous, search, unless_in_another_namespace, way_by_role,
};
use crate::{BrokenLink, BrokenLinkKind, ReferenceTarget, RenderCtx};
use rinx_index::relative_doc_href;

/// Renders math within a text, on a line of its own if `is_display`.
///
/// The wrapper span carries Sphinx's class names so a borrowed theme styles
/// inline math the same way it styles a display equation.
///
/// An `\eqref` in it that leads nowhere is a [`BrokenLink`], as an `:eq:` is.
pub(super) fn render_inline_math(
    html: &mut String,
    latex: &str,
    is_display: bool,
    span: Option<Span>,
    ctx: &mut RenderCtx<'_>,
) {
    html.push_str("<span class=\"math notranslate nohighlight\">");
    let formula = if is_display {
        ctx.math
            .to_html(&assemble_latex(&[latex.to_string()]), MathDisplay::Block)
    } else {
        ctx.math.to_html(latex, MathDisplay::Inline)
    };
    match formula {
        Ok(formula) => formula.write(&mut ctx.links.writer(html), span, ctx.broken_links),
        Err(message) => {
            html.push_str(&refused_latex(latex, MathDisplay::Inline, &message));
            ctx.math_errors.push(MathError { message, span });
        }
    }
    html.push_str("</span>");
}

/// Renders an `:eq:` role: a link to a labeled `.. math::`, showing that
/// equation's number as the link text.
///
/// For a label that names no equation the author asked for a number that
/// doesn't exist, so `(?)` stands in and a [`BrokenLink`] is reported.
pub(super) fn render_equation_reference(
    html: &mut LinkWriter<'_>,
    reference: RefText<'_>,
    names: NamesView<'_>,
    doc_path: &str,
    broken_links: &mut Vec<BrokenLink>,
) {
    let RefText {
        display,
        target: label,
        link,
        span,
    } = reference;
    if !link {
        let _ = write!(
            html,
            "<code class=\"xref eq docutils literal notranslate\">{}</code>",
            html_escape::encode_text(display)
        );
        return;
    }
    match resolve_equation(names, label) {
        Ok((_, location)) => write_equation_link(html, location, doc_path),
        Err(kind) => {
            html.write_broken_link("#", "<span class=\"eqno\">(?)</span>");
            broken_links.push(BrokenLink {
                kind,
                target: label.to_string(),
                span,
            });
        }
    }
}

/// The equation `label`, of this namespace or of that in front of it, with its
/// name there, or why there is none. No inventory lists any.
fn resolve_equation<'a>(
    names: NamesView<'a>,
    label: &str,
) -> Result<(TargetName, &'a EquationLocation), BrokenLinkKind> {
    let any = InventorySelector::Any;
    let in_step = |Lookup { step, name, .. }: Lookup<'a, '_>| {
        let name = TargetName::new(name);
        let found = step.equation(&name);
        (!found.is_missing()).then_some((name, found))
    };
    match search(names, label, &any, in_step, || None) {
        Found::InSite((name, NameLookup::Defined(location))) => Ok((name, location)),
        Found::InSite((_, NameLookup::Contested(documents))) => Err(ambiguous(documents)),
        _ => Err(unless_in_another_namespace(
            names,
            &any,
            BrokenLinkKind::EquationReference,
            |step| {
                let found = step.equation(&TargetName::new(label)).defined();
                let found = found.map(|_| FullName::of_equation(label));
                found.into_iter().collect()
            },
            |prefix, found| way_by_role("eq", label, SourceFormat::Rst, prefix, found),
        )
        .unwrap_or_else(|missed| missed)),
    }
}

/// Where the `:eq:` to `label` leads — `None` when
/// [`render_equation_reference`] would draw it broken.
pub(super) fn equation_target(names: NamesView<'_>, label: &str) -> Option<ReferenceTarget> {
    let (name, location) = resolve_equation(names, label).ok()?;
    Some(equation_reference_target(&name, location))
}

/// The equation labeled `label` as a reference target, titled with its
/// number as `:eq:` shows it — shared with `:any:`.
pub(super) fn equation_reference_target(
    label: &TargetName,
    location: &EquationLocation,
) -> ReferenceTarget {
    ReferenceTarget::in_document(
        format!("({})", location.number),
        &location.doc_path,
        Some(location.anchor.clone()),
    )
    .defined_as(rinx_index::DefinitionKey::Equation(label.clone()))
}

/// The href a page at `doc_path` links the equation at `location` by.
pub(super) fn equation_href(location: &EquationLocation, doc_path: &str) -> String {
    format!(
        "{}#{}",
        relative_doc_href(&location.doc_path, doc_path),
        location.anchor
    )
}

/// Writes a link to the equation at `location`, showing its number — what
/// every reference that resolved to an equation renders as.
pub(super) fn write_equation_link(
    html: &mut LinkWriter<'_>,
    location: &EquationLocation,
    doc_path: &str,
) {
    let href = equation_href(location, doc_path);
    let href_attr = html_escape::encode_double_quoted_attribute(&href);
    html.write_link(
        format_args!("class=\"reference internal\" href=\"{href_attr}\""),
        equation_number(location),
    );
}

/// The number of the equation at `location`, as a link to it shows it.
pub(super) fn equation_number(location: &EquationLocation) -> String {
    format!("<span class=\"eqno\">({})</span>", location.number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::render_test_support::with_ctx;
    use crate::link::LinkState;
    use crate::test_support::{names_mut, names_of, seen};
    use rinx_ast::Position;
    use rinx_index::EquationLocation;
    use rinx_index::ProjectIndex;

    fn index_with(label: &str, doc_path: &str, number: usize) -> ProjectIndex {
        let mut index = ProjectIndex::default();
        names_mut(&mut index).equations.insert(
            rinx_ast::TargetName::new(label),
            EquationLocation::new(doc_path, number, format!("equation-{label}")),
        );
        index
    }

    /// What [`render_inline_math`] writes and reports of `latex`.
    fn draw(
        latex: &str,
        is_display: bool,
        span: Option<Span>,
    ) -> (String, Vec<MathError>, Vec<BrokenLink>) {
        with_ctx(|ctx| {
            let mut html = String::new();
            render_inline_math(&mut html, latex, is_display, span, ctx);
            (html, ctx.math_errors.clone(), ctx.broken_links.clone())
        })
    }

    #[test]
    fn test_render_inline_math_wraps_mathml_in_a_math_span() {
        // Given / When
        let (html, errors, _) = draw("a + b", false, None);

        // Then
        assert!(
            html.starts_with("<span class=\"math notranslate nohighlight\">"),
            "{html}"
        );
        assert!(html.contains("<math>"), "{html}");
        assert!(html.ends_with("</span>"), "{html}");
        assert!(errors.is_empty());
    }

    #[test]
    fn test_render_inline_math_on_a_line_of_its_own() {
        // Given / When — two rows need an environment around them
        let (html, errors, _) = draw(r"a \\ b", true, None);

        // Then
        assert_eq!(errors, []);
        assert!(html.contains("<math display=\"block\">"), "{html}");
        assert!(html.contains("<mtr>"), "{html}");
    }

    #[test]
    fn test_a_faulty_formula_of_two_dollar_signs_stays_within_its_text() {
        // Given / When
        let (html, errors, _) = draw(r"a \\ \nonesuch", true, None);

        // Then
        assert_eq!(errors.len(), 1);
        assert!(html.contains("<span class=\"math-error\""), "{html}");
        assert!(html.contains(r"<code>a \\ \nonesuch</code>"), "{html}");
        assert!(!html.contains("<p"), "{html}");
    }

    #[test]
    fn test_render_inline_math_reports_invalid_latex_and_keeps_the_source() {
        // Given LaTeX the backend rejects
        let span = Some(Span::new(Position::new(4, 2), Position::new(4, 7)));

        // When
        let (html, errors, _) = draw(r"\frac{1}{2", false, span);

        // Then the reader still sees the source, and the author gets a placed warning
        assert!(html.contains(r"\frac{1}{2"), "{html}");
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].span, span);
    }

    #[test]
    fn test_render_inline_math_reports_a_reference_to_another_formula() {
        // Given
        let span = Some(Span::new(Position::new(4, 2), Position::new(4, 7)));

        // When
        let (html, errors, broken) = draw(r"\eqref{x}", false, span);

        // Then
        assert_eq!(errors, []);
        let expected = BrokenLink {
            kind: BrokenLinkKind::LatexEquationReference,
            target: "x".to_string(),
            span,
        };
        assert_eq!(broken, [expected]);
        assert!(html.contains("class=\"broken-link\">(??)</a>"), "{html}");
    }

    #[test]
    fn test_render_equation_reference_links_to_a_numbered_equation() {
        // Given an equation numbered in this same document
        let index = index_with("euler", "math.rst", 3);
        let mut html = String::new();
        let mut broken = Vec::new();

        // When
        render_equation_reference(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            RefText {
                display: "euler",
                target: "euler",
                link: true,
                span: None,
            },
            seen(&index),
            "math.rst",
            &mut broken,
        );

        // Then
        assert_eq!(
            html,
            "<a class=\"reference internal\" href=\"math.html#equation-euler\">\
             <span class=\"eqno\">(3)</span></a>"
        );
        assert!(broken.is_empty());
    }

    #[test]
    fn test_an_equation_is_linked_by_the_anchor_the_index_records() {
        // Given — an anchor that does not follow from the label
        let mut index = ProjectIndex::default();
        names_mut(&mut index).equations.insert(
            rinx_ast::TargetName::new("a b"),
            EquationLocation::new("math.rst", 2, "equation-0"),
        );

        // When
        let target = equation_target(seen(&index), "a b").unwrap();
        let href = equation_href(
            &names_of(&index).equations[&rinx_ast::TargetName::new("a b")],
            "x.rst",
        );

        // Then
        assert_eq!(
            target.destination,
            crate::Destination::Document {
                doc_path: "math.rst".to_string(),
                anchor: Some("equation-0".to_string()),
            }
        );
        assert_eq!(href, "math.html#equation-0");
    }

    #[test]
    fn test_render_equation_reference_resolves_across_directories() {
        // Given an equation defined in another directory
        let index = index_with("euler", "math.rst", 1);
        let mut html = String::new();
        let mut broken = Vec::new();

        // When referenced from a nested page
        render_equation_reference(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            RefText {
                display: "euler",
                target: "euler",
                link: true,
                span: None,
            },
            seen(&index),
            "team_a/index.rst",
            &mut broken,
        );

        // Then the href walks back up
        assert!(
            html.contains("href=\"../math.html#equation-euler\""),
            "{html}"
        );
    }

    #[test]
    fn test_render_equation_reference_reports_an_unknown_label() {
        // Given an empty index
        let index = ProjectIndex::default();
        let mut html = String::new();
        let mut broken = Vec::new();
        let span = Some(Span::new(Position::new(9, 1), Position::new(9, 5)));

        // When
        render_equation_reference(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            RefText {
                display: "missing",
                target: "missing",
                link: true,
                span,
            },
            seen(&index),
            "math.rst",
            &mut broken,
        );

        // Then a placeholder is shown and the reference is reported
        assert!(html.contains("class=\"broken-link\""), "{html}");
        assert!(html.contains("(?)"), "{html}");
        assert_eq!(broken.len(), 1);
        assert_eq!(broken[0].kind, BrokenLinkKind::EquationReference);
        assert_eq!(broken[0].target, "missing");
        assert_eq!(broken[0].span, span);
    }

    #[test]
    fn test_equation_number_is_in_parentheses() {
        // Given
        let location = EquationLocation::new("a.rst", 3, "equation-x".to_string());

        // When / Then
        assert_eq!(
            equation_number(&location),
            "<span class=\"eqno\">(3)</span>"
        );
    }
}
