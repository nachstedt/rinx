//! The one place `math-core` is called, converting LaTeX to `MathML` Core.
//!
//! Everything outside this module speaks in `&str` LaTeX in and HTML out, so
//! the choice of math backend never leaks into the node renderers — and never
//! into a `.ast` file either, since the conversion happens at render time
//! rather than at parse time.
//!
//! `MathML` is rendered by browsers natively, which is why this is a build-time
//! conversion at all rather than a client-side script: a page carries its own
//! equations, needs no network to display them, and invalid LaTeX becomes a
//! rinx diagnostic instead of a silent failure in someone's browser.
//! See `docs/decisions/004-math-rendering.md`.

mod macros;
mod meaning;
mod nesting;
mod stretch;
mod tokens;

use std::cell::OnceCell;

use math_core::{LatexToMathML, MathCoreConfig, MathDisplay, TaggingStrategy};
use rinx_ast::{DiagnosticCode, Span};

/// LaTeX the math backend rejected, reported while rendering.
///
/// Not a [`crate::BrokenLink`]: nothing failed to *resolve*: the markup itself
/// is malformed, which is a different thing to tell an author and reports under
/// its own [`DiagnosticCode::MathInvalidLatex`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathError {
    /// The backend's own message, e.g. `Unknown command "\bogus".`
    pub message: String,
    /// Where the offending markup was written, when the AST node carried a
    /// position — see [`crate::BrokenLink::span`].
    pub span: Option<Span>,
}

impl MathError {
    /// The diagnostic code this reports under — what a `.. noqa:` names to
    /// suppress it.
    #[must_use]
    pub const fn code(&self) -> DiagnosticCode {
        DiagnosticCode::MathInvalidLatex
    }
}

/// What a failed conversion produces: the fallback HTML to put on the page,
/// and the message to warn with.
#[derive(Debug)]
pub(crate) struct MathFailure {
    /// `math-core`'s own error rendering — the source LaTeX with the message
    /// as a tooltip, in a `<span>` for inline math and a `<p>` for a block.
    /// Shown so a page with a broken equation still says what its author
    /// wrote, rather than dropping the content silently.
    pub html: String,
    pub message: String,
}

/// Converts LaTeX to `MathML`.
///
/// Holds a configured converter rather than exposing a free function because
/// building one parses the table of [`macros::MACROS`], which is per-render
/// work, not per-equation work.
pub(crate) struct MathRenderer {
    converter: LatexToMathML,
    /// The same without numbers: made for the first equation that needs it.
    without_numbers: OnceCell<LatexToMathML>,
}

/// A converter that numbers what `tags` says.
fn converter(tags: TaggingStrategy) -> LatexToMathML {
    let config = MathCoreConfig {
        // Embeds the TeX source in an `<annotation>`, so the markup the
        // author wrote survives a copy-paste out of the rendered page.
        annotation: true,
        tags,
        ..MathCoreConfig::default()
    };
    let macros = macros::MACROS.map(|(name, latex)| (name.to_string(), latex.to_string()));
    // The only fallible part of building a converter is parsing the macros,
    // which are always the same.
    LatexToMathML::new(config, macros.to_vec()).expect("the macros of rinx are valid")
}

impl MathRenderer {
    pub(crate) fn new() -> Self {
        Self {
            converter: converter(TaggingStrategy::default()),
            without_numbers: OnceCell::new(),
        }
    }

    /// Renders one equation, returning `MathML` on success and the fallback
    /// rendering plus a message on failure.
    ///
    /// Uses `math-core`'s *local* state deliberately: its global state exists
    /// to number `\begin{equation}` environments across calls, but rinx
    /// numbers equations itself, per document (see
    /// [`rinx_ast::DocumentAnchors`]). Letting both count would
    /// produce two disagreeing sets of numbers on one page.
    pub(crate) fn to_html(&self, latex: &str, display: MathDisplay) -> Result<String, MathFailure> {
        convert(&self.converter, latex, display, display)
    }

    /// The same for a formula that stands within a text, whatever its size.
    pub(crate) fn to_html_within_text(
        &self,
        latex: &str,
        display: MathDisplay,
    ) -> Result<String, MathFailure> {
        convert(&self.converter, latex, display, MathDisplay::Inline)
    }

    /// The same as [`Self::to_html`] for a block of which rinx writes the
    /// number, so that a `\begin{align}` in it writes none.
    pub(crate) fn to_html_without_numbers(&self, latex: &str) -> Result<String, MathFailure> {
        let converter = self
            .without_numbers
            .get_or_init(|| converter(TaggingStrategy::None));
        convert(converter, latex, MathDisplay::Block, MathDisplay::Block)
    }
}

/// What `converter` makes of `latex`, drawn as `display` says. What it rejects
/// is shown in an element that may stand at `place`: a `<p>` may not within a
/// text.
fn convert(
    converter: &LatexToMathML,
    latex: &str,
    display: MathDisplay,
    place: MathDisplay,
) -> Result<String, MathFailure> {
    if let Err(too_much) = nesting::levels(latex) {
        let message = too_much.message();
        return Err(MathFailure {
            html: refused_latex(latex, place, &message),
            message,
        });
    }
    match converter.convert_with_local_state(latex, display) {
        Ok(result) => Ok(stretch::stretch_sized_operators(&result.mathml)),
        Err(error) => Err(MathFailure {
            html: error.to_html(latex, place, Some("math-error")),
            message: error.error_message(),
        }),
    }
}

/// `latex` as it is written with `message` as a tooltip, as `math-core` shows
/// what it rejects.
fn refused_latex(latex: &str, place: MathDisplay, message: &str) -> String {
    let tag = match place {
        MathDisplay::Block => "p",
        MathDisplay::Inline => "span",
    };
    let message = html_escape::encode_double_quoted_attribute(message);
    let latex = html_escape::encode_text(latex);
    format!("<{tag} class=\"math-error\" title=\"{message}\"><code>{latex}</code></{tag}>")
}

/// Joins the parts of a math body into the single LaTeX string the backend is
/// given, following `sphinx.ext.mathjax`'s `html_visit_displaymath`.
///
/// Two rules, both about alignment. A part containing `\\` holds several
/// aligned lines, so it is wrapped in an alignment environment; and when there
/// is more than one part, the whole body is wrapped in one so the separate
/// equations line up with each other, joined by `\\`.
///
/// Sphinx uses `\begin{split}` for the first of those. `split` is not a
/// environment the `MathML` backend implements, so `aligned` — which produces the
/// same alignment and is implemented — is used for both. This is the one
/// deliberate divergence from Sphinx's LaTeX assembly.
pub(crate) fn assemble_latex(parts: &[String]) -> String {
    let aligned = |part: &String| {
        if part.contains("\\\\") {
            format!("\\begin{{aligned}}{part}\\end{{aligned}}")
        } else {
            part.clone()
        }
    };

    if parts.len() > 1 {
        let joined = parts.iter().map(aligned).collect::<Vec<_>>().join("\\\\");
        format!("\\begin{{aligned}}{joined}\\end{{aligned}}")
    } else {
        parts.first().map(aligned).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_assemble_latex_leaves_a_single_plain_equation_alone() {
        // Given one equation with no alignment marks
        let parts = vec!["a = b".to_string()];

        // When
        let latex = assemble_latex(&parts);

        // Then nothing is wrapped around it
        assert_eq!(latex, "a = b");
    }

    #[test]
    fn test_assemble_latex_wraps_a_single_part_containing_a_row_break() {
        // Given one equation holding two aligned lines
        let parts = vec![r"a &= b \\ c &= d".to_string()];

        // When
        let latex = assemble_latex(&parts);

        // Then it gains an alignment environment
        assert_eq!(latex, r"\begin{aligned}a &= b \\ c &= d\end{aligned}");
    }

    #[test]
    fn test_assemble_latex_joins_several_parts_into_one_alignment() {
        // Given two separate equations
        let parts = vec!["a = b".to_string(), "c = d".to_string()];

        // When
        let latex = assemble_latex(&parts);

        // Then they are aligned with each other, separated by a row break
        assert_eq!(latex, r"\begin{aligned}a = b\\c = d\end{aligned}");
    }

    #[test]
    fn test_assemble_latex_wraps_each_multiline_part_and_the_whole_body() {
        // Given two equations, one of which is itself multi-line
        let parts = vec![r"a &= b \\ a &= c".to_string(), "d = e".to_string()];

        // When
        let latex = assemble_latex(&parts);

        // Then the inner part keeps its own alignment inside the outer one
        assert_eq!(
            latex,
            r"\begin{aligned}\begin{aligned}a &= b \\ a &= c\end{aligned}\\d = e\end{aligned}"
        );
    }

    #[test]
    fn test_assemble_latex_returns_nothing_for_an_empty_body() {
        // Given no equations at all
        let parts: Vec<String> = Vec::new();

        // When
        let latex = assemble_latex(&parts);

        // Then
        assert_eq!(latex, "");
    }

    #[test]
    fn test_to_html_renders_inline_math_without_a_display_attribute() {
        // Given
        let renderer = MathRenderer::new();

        // When
        let html = renderer
            .to_html("a + b", MathDisplay::Inline)
            .expect("valid LaTeX should convert");

        // Then
        assert!(html.starts_with("<math>"), "{html}");
        assert!(html.contains("<mi>a</mi>"), "{html}");
    }

    #[test]
    fn test_the_source_of_an_equation_is_not_searched() {
        // Given
        let renderer = MathRenderer::new();
        let html = renderer
            .to_html("x^2", MathDisplay::Inline)
            .expect("valid LaTeX should convert");

        // When
        let searched = crate::page::searched_markup(html.clone());

        // Then
        assert!(html.contains(">x^2</annotation>"), "{html}");
        assert!(!searched.contains("annotation"), "{searched}");
        assert!(searched.contains("<mi>x</mi>"), "{searched}");
    }

    #[test]
    fn test_to_html_marks_block_math_as_display_block() {
        // Given
        let renderer = MathRenderer::new();

        // When
        let html = renderer
            .to_html("a + b", MathDisplay::Block)
            .expect("valid LaTeX should convert");

        // Then
        assert!(html.starts_with("<math display=\"block\">"), "{html}");
    }

    #[test]
    fn test_to_html_embeds_the_latex_source_as_an_annotation() {
        // Given
        let renderer = MathRenderer::new();

        // When
        let html = renderer
            .to_html("x^2", MathDisplay::Inline)
            .expect("valid LaTeX should convert");

        // Then the original markup survives in the output
        assert!(
            html.contains("<annotation encoding=\"application/x-tex\">x^2</annotation>"),
            "{html}"
        );
    }

    #[test]
    fn test_to_html_renders_a_supported_environment() {
        // Given
        let renderer = MathRenderer::new();

        // When
        let html = renderer
            .to_html(
                r"\begin{aligned}a &= b \\ c &= d\end{aligned}",
                MathDisplay::Block,
            )
            .expect("aligned is supported");

        // Then
        assert!(html.contains("<mtable"), "{html}");
    }

    #[test]
    fn test_to_html_without_numbers_leaves_out_those_of_an_environment() {
        // Given
        let renderer = MathRenderer::new();
        let latex = r"\begin{align}a &= b \\ c &= d\end{align}";

        // When
        let numbered = renderer.to_html(latex, MathDisplay::Block);
        let without = renderer.to_html_without_numbers(latex);

        // Then
        assert!(numbered.expect("align is supported").contains("(2)"));
        let without = without.expect("align is supported");
        assert!(!without.contains("(1)"), "{without}");
        assert!(renderer.to_html_without_numbers(r"\nonesuch").is_err());
    }

    #[test]
    fn test_to_html_draws_the_logos_of_tex_and_latex() {
        // Given
        let renderer = MathRenderer::new();

        for (latex, letters) in [(r"\TeX", "TEX"), (r"x_\LaTeX", "LATEX")] {
            // When
            let drawn = [
                renderer.to_html(latex, MathDisplay::Inline),
                renderer.to_html_without_numbers(latex),
            ];

            // Then
            for html in drawn {
                let html = html.expect("the logos are known");
                let texts = html.split("<mtext").skip(1);
                let texts = texts.filter_map(|text| text.split(['>', '<']).nth(1));
                assert_eq!(texts.collect::<String>(), letters, "{html}");
            }
        }
    }

    #[test]
    fn test_a_delimiter_of_a_given_size_may_be_given_a_class() {
        // Given
        let renderer = MathRenderer::new();
        let sized = [
            r"\Big|",
            r"\bigl/",
            r"\biggr\|",
            r"\Bigm\backslash",
            r"\Big(",
        ];

        for class in ["rel", "bin", "op", "open", "close", "ord", "punct", "inner"] {
            for delimiter in sized {
                // When
                let direct = format!(r"a \math{class}{delimiter} b");
                let by_macro = format!(r"\newcommand{{\x}}{{\math{class}}} a \x{delimiter} b");
                let in_braces = format!(r"a \math{class}{{{delimiter}}} b");
                let html = [direct, by_macro, in_braces].map(|latex| {
                    let html = renderer.to_html(&latex, MathDisplay::Inline);
                    html.expect("it is valid LaTeX")
                });

                // Then it has its size and may grow to it. In braces,
                // `math-core` loses the size.
                for html in &html[..2] {
                    assert!(html.contains(" minsize="), "{html}");
                    assert!(!html.contains("stretchy=\"false\""), "{html}");
                }
                assert!(html[2].matches("stretchy=").count() <= 1, "{}", html[2]);
            }
        }
    }

    #[test]
    fn test_a_middle_delimiter_with_a_class_may_stretch() {
        // Given
        let renderer = MathRenderer::new();
        let latex = r"\left(a \mathrel\middle| b\right)";

        // When
        let html = renderer.to_html(latex, MathDisplay::Inline);

        // Then
        let html = html.expect("it is valid LaTeX");
        assert_eq!(html.matches("stretchy=").count(), 1, "{html}");
        assert!(html.contains("<mo stretchy=\"true\""), "{html}");
    }

    #[test]
    fn test_a_formula_may_define_a_logo_itself() {
        // Given
        let renderer = MathRenderer::new();

        // When
        let html = renderer.to_html(r"\renewcommand{\TeX}{y}\TeX", MathDisplay::Inline);

        // Then
        let html = html.expect("a macro may be redefined");
        assert!(html.contains("<mi>y</mi>"), "{html}");
        assert!(!html.contains("<mtext>"), "{html}");
    }

    #[test]
    fn test_to_html_reports_unbalanced_braces_with_the_source_kept() {
        // Given
        let renderer = MathRenderer::new();

        // When
        let failure = renderer
            .to_html(r"\frac{1}{2", MathDisplay::Inline)
            .expect_err("unbalanced braces should fail");

        // Then the author is told what is wrong and still shown what they wrote
        assert!(
            failure.message.contains("Expected closing token"),
            "{}",
            failure.message
        );
        assert!(failure.html.contains(r"\frac{1}{2"), "{}", failure.html);
        assert!(failure.html.contains("math-error"), "{}", failure.html);
    }

    #[test]
    fn test_a_faulty_formula_is_shown_in_an_element_that_may_stand_there() {
        // Given
        let renderer = MathRenderer::new();
        let (inline, block) = (MathDisplay::Inline, MathDisplay::Block);

        // When
        let faulty = [
            renderer.to_html(r"\bogus", inline),
            renderer.to_html(r"\bogus", block),
            renderer.to_html_within_text(r"\bogus", inline),
            renderer.to_html_within_text(r"\bogus", block),
        ];

        // Then
        let elements = faulty.map(|shown| {
            let html = shown.expect_err("an unknown command should fail").html;
            html.split(' ').next().map(str::to_string)
        });
        let elements = elements.each_ref().map(Option::as_deref);
        let span = Some("<span");
        assert_eq!(elements, [span, Some("<p"), span, span]);
        let large = renderer.to_html_within_text("x", block);
        let large = large.expect("valid LaTeX should convert");
        assert!(large.starts_with("<math display=\"block\">"), "{large}");
    }

    #[test]
    fn test_to_html_reports_an_unknown_command() {
        // Given
        let renderer = MathRenderer::new();

        // When
        let failure = renderer
            .to_html(r"\bogus{x}", MathDisplay::Block)
            .expect_err("an unknown command should fail");

        // Then
        assert!(
            failure.message.contains(r"Unknown command"),
            "{}",
            failure.message
        );
    }

    #[test]
    fn test_a_formula_that_nests_too_deeply_is_shown_as_it_is_written() {
        // Given
        let renderer = MathRenderer::new();
        let latex = "{".repeat(20_000) + "\"<";

        // When
        let block = renderer.to_html(&latex, MathDisplay::Block);
        let inline = renderer.to_html_within_text(&latex, MathDisplay::Block);

        // Then
        let block = block.expect_err("it nests too deeply");
        assert!(block.message.contains("32 levels"), "{}", block.message);
        let title = format!("title=\"{}\"", block.message);
        let start = format!("<p class=\"math-error\" {title}><code>{{{{");
        assert!(block.html.starts_with(&start));
        assert!(block.html.ends_with("{\"&lt;</code></p>"));
        let inline = inline.expect_err("it nests too deeply").html;
        assert!(inline.starts_with("<span class=\"math-error\""));
        assert!(inline.ends_with("</code></span>"));
    }

    #[test]
    fn test_math_error_reports_under_the_math_code() {
        // Given
        let error = MathError {
            message: "boom".to_string(),
            span: None,
        };

        // When / Then
        assert_eq!(error.code(), DiagnosticCode::MathInvalidLatex);
    }
}
