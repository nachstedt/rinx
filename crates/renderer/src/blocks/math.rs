//! Rendering `.. math::` — display equations.
//!
//! Two jobs live here. First, assembling one LaTeX string out of the
//! [`Directive::Math`] parts the parser split, which is where Sphinx's own
//! rules about multi-equation bodies are reproduced. Second, wrapping the
//! resulting `MathML` in the `div.math` shell that carries the equation number
//! and its anchor.
//!
//! The class names are Sphinx's (`math notranslate nohighlight`, `eqno`,
//! `headerlink`) so CSS borrowed from a Sphinx theme styles equations here
//! too — the same reason the rest of the renderer borrows Sphinx's vocabulary
//! (see `docs/decisions/001-template-system.md`).

use std::fmt::Write as _;

use math_core::MathDisplay;
use rinx_ast::{Directive, Named};

use crate::RenderCtx;
use crate::math::{MathError, assemble_latex, refused_latex};

/// Renders the `<span class="eqno">` an equation's number lives in, with the
/// permalink to `href` beside it.
fn render_equation_number(html: &mut String, number: usize, href: &str) {
    let href = html_escape::encode_double_quoted_attribute(href);
    let _ = write!(
        html,
        "<span class=\"eqno\">({number})\
         <a class=\"headerlink\" href=\"{href}\" title=\"Permalink to this equation\">¶</a>\
         </span>"
    );
}

/// Renders a `.. math::` directive.
///
/// `:nowrap:` hands the body to the backend untouched: the author owns the
/// LaTeX environment. A labelled one is numbered as any other. Sphinx counts it
/// and links to it by its number too, but does not show the number on the page.
///
/// An equation that has a number without a label, as `\begin{align}` in
/// Markdown, has it from the ids of the page. Beside a number that rinx writes,
/// an environment in the LaTeX writes none.
pub(super) fn render_math(html: &mut String, directive: &Directive, ctx: &mut RenderCtx<'_>) {
    let Directive::Math {
        parts,
        name,
        nowrap,
        classes,
        span,
        ..
    } = directive
    else {
        return;
    };
    let latex = if *nowrap {
        parts.join("\n")
    } else {
        assemble_latex(parts)
    };

    // Reading the number back out of the index rather than recomputing it here
    // keeps one source of truth: the same lookup an `:eq:` in another document
    // performs.
    let label = directive.equation_label().map(Named::value);
    let location = label
        .and_then(|name| ctx.names.own_equation(name))
        .filter(|location| location.doc_path == ctx.original_doc_path);
    let unlabelled = ctx.claim_unlabelled_equation(directive);
    let id = match unlabelled {
        Some((equation, is_new)) => is_new.then_some(equation.id.as_str()),
        None => label.and_then(|name| ctx.claim_equation_id(name)),
    };
    let numbered = unlabelled
        .map(|(equation, _)| (equation.number, equation.id.as_str()))
        .or_else(|| location.map(|location| (location.number, location.anchor.as_str())));

    let mut class_names = String::from("math notranslate nohighlight");
    for class in classes {
        let _ = write!(
            class_names,
            " {}",
            html_escape::encode_double_quoted_attribute(class)
        );
    }

    let _ = write!(html, "<div class=\"{class_names}\"");
    // The `:name:` is the element's id, and the equation's stands within it, as
    // in Sphinx. An equation without a `:name:` carries its own.
    let name_id = ctx.claim_target_id(name.as_ref().map(Named::value));
    if let Some(id) = name_id.or(id) {
        let id_attr = html_escape::encode_double_quoted_attribute(id);
        let _ = write!(html, " id=\"{id_attr}\"");
    }
    let _ = writeln!(html, ">");
    if let Some(id) = id.filter(|_| name_id.is_some()) {
        let id_attr = html_escape::encode_double_quoted_attribute(id);
        let _ = write!(html, "<span id=\"{id_attr}\"></span>");
    }

    if let Some((number, anchor)) = numbered {
        // A copy on another page carries no id, so it links the original.
        let href = ctx.page_uri(&format!("#{anchor}")).into_owned();
        let from = html.len();
        render_equation_number(html, number, &href);
        ctx.leave_unsearched(&html[from..]);
    }

    let formula = if numbered.is_some() {
        ctx.math.to_html_without_numbers(&latex)
    } else {
        ctx.math.to_html(&latex, MathDisplay::Block)
    };
    match formula {
        Ok(formula) => {
            formula.write(&mut ctx.links.writer(html), *span, ctx.broken_links);
        }
        Err(message) => {
            // Not `latex`, which may have an environment the author did not write.
            let written = parts.join("\n\n");
            html.push_str(&refused_latex(&written, MathDisplay::Block, &message));
            ctx.math_errors.push(MathError {
                message,
                span: *span,
            });
        }
    }

    html.push_str("\n</div>\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_equation_number_writes_the_number_and_permalink() {
        // Given
        let mut html = String::new();

        // When
        render_equation_number(&mut html, 3, "#equation-euler");

        // Then
        assert!(html.contains("<span class=\"eqno\">(3)"), "{html}");
        assert!(html.contains("href=\"#equation-euler\""), "{html}");
    }
}

#[cfg(test)]
mod render_tests {
    use crate::blocks::render_test_support::with_ctx_over;
    use crate::test_support::names_mut;
    use rinx_ast::{Directive, Document, Node, TargetName};
    use rinx_index::{EquationLocation, ProjectIndex};

    fn math_node(label: Option<&str>, nowrap: bool, classes: Vec<String>, parts: &[&str]) -> Node {
        Node::directive(Directive::Math {
            parts: parts.iter().map(|p| (*p).to_string()).collect(),
            label: label.map(|text| TargetName::new(text).into()),
            name: None,
            nowrap,
            is_numbered: false,
            classes,
            span: None,
        })
    }

    fn index_with(label: &str, doc_path: &str, number: usize) -> ProjectIndex {
        let mut index = ProjectIndex::default();
        names_mut(&mut index).equations.insert(
            TargetName::new(label),
            EquationLocation::new(doc_path, number, format!("equation-{label}")),
        );
        index
    }

    fn render_with(index: &ProjectIndex, node: Node) -> crate::RenderOutput {
        let doc = Document::new("math.rst".to_string(), vec![node]);
        crate::render(&doc, index, &doc.path)
    }

    #[test]
    fn test_render_math_emits_a_block_equation_without_a_number_when_unlabeled() {
        // Given an unlabeled equation
        let output = render_with(
            &ProjectIndex::default(),
            math_node(None, false, vec![], &["a = b"]),
        );

        // Then it renders as display math with no number and no anchor
        assert!(
            output
                .html
                .contains("<div class=\"math notranslate nohighlight\">"),
            "{}",
            output.html
        );
        assert!(
            output.html.contains("<math display=\"block\">"),
            "{}",
            output.html
        );
        assert!(!output.html.contains("eqno"), "{}", output.html);
        assert!(!output.html.contains("id=\"equation-"), "{}", output.html);
        assert!(output.math_errors.is_empty());
    }

    #[test]
    fn test_render_math_numbers_and_anchors_a_labeled_equation() {
        // Given an equation the analyzer numbered
        let index = index_with("euler", "math.rst", 1);

        // When
        let output = render_with(&index, math_node(Some("euler"), false, vec![], &["a = b"]));

        // Then the anchor, number and permalink are all present
        assert!(
            output.html.contains("id=\"equation-euler\""),
            "{}",
            output.html
        );
        assert!(
            output.html.contains("<span class=\"eqno\">(1)"),
            "{}",
            output.html
        );
        assert!(
            output.html.contains("href=\"#equation-euler\""),
            "{}",
            output.html
        );
    }

    #[test]
    fn test_render_math_appends_the_class_option_to_the_wrapper() {
        // Given `:class: boxed`
        let output = render_with(
            &ProjectIndex::default(),
            math_node(None, false, vec!["boxed".to_string()], &["a = b"]),
        );

        // Then the class joins Sphinx's own on the wrapper
        assert!(
            output
                .html
                .contains("<div class=\"math notranslate nohighlight boxed\">"),
            "{}",
            output.html
        );
    }

    #[test]
    fn test_render_math_numbers_an_environment_without_a_label() {
        // Given
        let mut environment = math_node(None, true, vec![], &[r"\begin{align}a &= b\end{align}"]);
        if let Node::Directive {
            directive: Directive::Math { is_numbered, .. },
            ..
        } = &mut environment
        {
            *is_numbered = true;
        }

        // When
        let output = render_with(&ProjectIndex::default(), environment);

        // Then — by rinx, and not by the environment as well
        let start = "<div class=\"math notranslate nohighlight\" id=\"equation-0\">\n\
                     <span class=\"eqno\">(1)<a class=\"headerlink\" href=\"#equation-0\"";
        assert!(output.html.starts_with(start), "{}", output.html);
        assert_eq!(output.html.matches("(1)").count(), 1, "{}", output.html);
    }

    #[test]
    fn test_a_numbered_environment_shown_twice_has_its_id_once() {
        // Given
        let mut environment = math_node(None, true, vec![], &["a"]);
        if let Node::Directive {
            directive: Directive::Math { is_numbered, .. },
            ..
        } = &mut environment
        {
            *is_numbered = true;
        }
        let Node::Directive { directive, .. } = &environment else {
            unreachable!("a directive was made")
        };
        let (nodes, index) = (std::slice::from_ref(&environment), ProjectIndex::default());
        let assets = crate::EmbeddedAssets::new();
        let (mut first, mut second) = (String::new(), String::new());

        // When
        let language = rinx_ast::ResolvedLanguage::default();
        with_ctx_over(nodes, &index, "a.md", language, &assets, |ctx| {
            super::render_math(&mut first, directive, ctx);
            super::render_math(&mut second, directive, ctx);
        });

        // Then — the number leads to the first
        assert!(first.contains(" id=\"equation-0\""), "{first}");
        assert!(!second.contains(" id="), "{second}");
        assert!(second.contains("href=\"#equation-0\""), "{second}");
    }

    #[test]
    fn test_render_math_numbers_a_labelled_nowrap_body_once() {
        // Given an environment that would number itself
        let latex = r"\begin{align}a &= b\end{align}";
        let index = index_with("raw", "math.rst", 3);

        // When
        let output = render_with(&index, math_node(Some("raw"), true, vec![], &[latex]));

        // Then
        let start = "<div class=\"math notranslate nohighlight\" id=\"equation-raw\">\n\
                     <span class=\"eqno\">(3)<a class=\"headerlink\" href=\"#equation-raw\"";
        assert!(output.html.starts_with(start), "{}", output.html);
        assert!(!output.html.contains("(1)"), "{}", output.html);
        assert!(output.math_errors.is_empty(), "{:?}", output.math_errors);
    }

    #[test]
    fn test_an_environment_within_a_labelled_equation_writes_no_number() {
        // Given
        let latex = r"\begin{equation}q\end{equation}";
        let index = index_with("inner", "math.rst", 2);

        // When
        let output = render_with(&index, math_node(Some("inner"), false, vec![], &[latex]));

        // Then
        assert!(output.html.contains("(2)"), "{}", output.html);
        assert!(!output.html.contains("(1)"), "{}", output.html);
    }

    #[test]
    fn test_an_unlabelled_environment_numbers_itself() {
        // Given
        let latex = r"\begin{align}a &= b\end{align}";
        let index = ProjectIndex::default();

        // When
        let output = render_with(&index, math_node(None, true, vec![], &[latex]));

        // Then
        assert!(!output.html.contains("eqno"), "{}", output.html);
        assert!(output.html.contains("(1)"), "{}", output.html);
    }

    #[test]
    fn test_a_faulty_equation_is_shown_without_the_alignment_added_to_it() {
        // Given
        let parts = [r"a \\ \nonesuch", "b"];

        // When
        let output = render_with(
            &ProjectIndex::default(),
            math_node(None, false, vec![], &parts),
        );

        // Then
        let shown = "<code>a \\\\ \\nonesuch\n\nb</code>";
        assert!(output.html.contains(shown), "{}", output.html);
        assert_eq!(output.math_errors.len(), 1);
    }

    #[test]
    fn test_render_math_reports_invalid_latex_and_keeps_the_source_visible() {
        // Given LaTeX the backend rejects
        let output = render_with(
            &ProjectIndex::default(),
            math_node(None, false, vec![], &[r"\frac{1}{2"]),
        );

        // Then the page still shows what the author wrote, and a warning is raised
        assert!(output.html.contains(r"\frac{1}{2"), "{}", output.html);
        assert!(output.html.contains("math-error"), "{}", output.html);
        assert_eq!(output.math_errors.len(), 1);
        assert!(
            output.math_errors[0]
                .message
                .contains("Expected closing token"),
            "{}",
            output.math_errors[0].message
        );
    }

    #[test]
    fn test_render_math_aligns_several_equations_as_one_block() {
        // Given two equations in one directive
        let output = render_with(
            &ProjectIndex::default(),
            math_node(None, false, vec![], &["a = b", "c = d"]),
        );

        // Then they render into a single aligned table, not two separate blocks
        assert_eq!(output.html.matches("<math").count(), 1, "{}", output.html);
        assert!(output.html.contains("<mtable"), "{}", output.html);
        assert!(output.math_errors.is_empty(), "{:?}", output.math_errors);
    }

    #[test]
    fn test_render_math_does_not_number_an_equation_defined_in_another_document() {
        // Given an index whose label points at a *different* document — the
        // shape a duplicated label across two files produces
        let index = index_with("euler", "other.rst", 1);

        // When this document renders its own equation under that label
        let output = render_with(&index, math_node(Some("euler"), false, vec![], &["a = b"]));

        // Then it claims no number, rather than borrowing the other file's
        assert!(!output.html.contains("eqno"), "{}", output.html);
    }
}
