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
mod references;
mod stretch;
mod tokens;

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::BTreeSet;

use math_core::{LatexToMathML, MathCoreConfig, MathDisplay, TaggingStrategy};
use rinx_ast::{DiagnosticCode, Span};

use crate::BrokenLink;
use crate::link::LinkWriter;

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

/// A formula that `math-core` converted.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Formula {
    /// As `math-core` draws it, with a dead link for a reference it cannot resolve.
    mathml: String,
    has_broken_references: bool,
}

impl Formula {
    /// Writes the formula, which stands at `span`. An `\eqref` in it that leads
    /// nowhere is drawn as a broken link and reported.
    pub(crate) fn write(
        &self,
        html: &mut LinkWriter<'_>,
        span: Option<Span>,
        broken_links: &mut Vec<BrokenLink>,
    ) {
        if self.has_broken_references {
            references::write_with_broken_references(html, &self.mathml, span, broken_links);
        } else {
            html.push_str(&self.mathml);
        }
    }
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

/// A converter that numbers what `tags` says, without the macros `left_out`.
fn converter(tags: TaggingStrategy, left_out: &BTreeSet<&str>) -> LatexToMathML {
    let config = MathCoreConfig {
        // Embeds the TeX source in an `<annotation>`, so the markup the
        // author wrote survives a copy-paste out of the rendered page.
        annotation: true,
        tags,
        ..MathCoreConfig::default()
    };
    let macros = macros::without(left_out)
        .into_iter()
        .map(|(name, latex)| (name.to_string(), latex.to_string()))
        .collect();
    // The only fallible part of building a converter is parsing the macros,
    // which are always valid.
    LatexToMathML::new(config, macros).expect("the macros of rinx are valid")
}

impl MathRenderer {
    pub(crate) fn new() -> Self {
        Self {
            converter: converter(TaggingStrategy::default(), &BTreeSet::new()),
            without_numbers: OnceCell::new(),
        }
    }

    /// Converts one equation, returning the formula on success and the message to
    /// warn with on failure: [`refused_latex`] is what the page then shows.
    ///
    /// Uses `math-core`'s *local* state deliberately: its global state exists
    /// to number `\begin{equation}` environments across calls, but rinx
    /// numbers equations itself, per document (see
    /// [`rinx_ast::DocumentAnchors`]). Letting both count would
    /// produce two disagreeing sets of numbers on one page.
    pub(crate) fn to_html(&self, latex: &str, display: MathDisplay) -> Result<Formula, String> {
        convert(&self.converter, TaggingStrategy::default(), latex, display)
    }

    /// The same as [`Self::to_html`] for a block of which rinx writes the
    /// number, so that a `\begin{align}` in it writes none.
    pub(crate) fn to_html_without_numbers(&self, latex: &str) -> Result<Formula, String> {
        let converter = self
            .without_numbers
            .get_or_init(|| converter(TaggingStrategy::None, &BTreeSet::new()));
        convert(converter, TaggingStrategy::None, latex, MathDisplay::Block)
    }
}

/// What `usual` makes of `latex`, drawn as `display` says, or why it rejects
/// it. A formula that defines a macro of rinx anew has its own converter, which
/// numbers as `tags` says, like `usual`.
fn convert(
    usual: &LatexToMathML,
    tags: TaggingStrategy,
    latex: &str,
    display: MathDisplay,
) -> Result<Formula, String> {
    nesting::levels(latex).map_err(nesting::TooMuch::message)?;
    let left_out = tokens::defined_anew(latex);
    let own;
    let converter = if left_out.is_empty() {
        usual
    } else {
        own = converter(tags, &left_out);
        &own
    };
    match converter.convert_with_local_state(latex, display) {
        Ok(result) => Ok(Formula {
            mathml: stretch::stretch_sized_operators(&result.mathml),
            has_broken_references: result.warnings.has_undefined_references(),
        }),
        Err(error) => Err(on_one_line(&error.error_message())),
    }
}

/// A message of `math-core` without the line breaks of the LaTeX it quotes.
///
/// To `math-core`, a backslash that ends a line is a command whose name is the
/// line break.
fn on_one_line(message: &str) -> String {
    message
        .replace("\"\\\n\"", "\"\\\" at the end of a line")
        .replace('\n', " ")
}

/// The LaTeX of a formula as its author wrote it, with `message` as a tooltip: what
/// a page shows for a formula that cannot be converted, so that its content is not
/// dropped silently.
///
/// It is drawn in an element that may stand at `place`: a `<p>` may not within a
/// text.
pub(crate) fn refused_latex(latex: &str, place: MathDisplay, message: &str) -> String {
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
            let part = ready_to_append(part);
            format!("\\begin{{aligned}}{part}\\end{{aligned}}")
        } else {
            part.clone()
        }
    };

    if parts.len() > 1 {
        let parts = parts.iter().map(aligned);
        let parts: Vec<_> = parts
            .map(|part| ready_to_append(&part).into_owned())
            .collect();
        let joined = parts.join("\\\\");
        format!("\\begin{{aligned}}{joined}\\end{{aligned}}")
    } else {
        parts.first().map(aligned).unwrap_or_default()
    }
}

/// `latex` with a line break at its end if what is appended to it would otherwise
/// belong to a comment or to a backslash there.
///
/// Any other LaTeX stays as it is, since the page keeps it as an annotation.
fn ready_to_append(latex: &str) -> Cow<'_, str> {
    let backslashes = latex.len() - latex.trim_end_matches('\\').len();
    let last_line = latex.rsplit('\n').next().unwrap_or_default();
    if backslashes % 2 == 1 || last_line.contains('%') {
        Cow::Owned(format!("{latex}\n"))
    } else {
        Cow::Borrowed(latex)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::LinkState;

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
    fn test_ready_to_append_ends_the_line_of_a_comment_or_a_backslash() {
        // Given
        let open = [r"a \", r"a \\\", "a % note", "a\nb % note"];
        let closed = ["", "a", r"a \\", "a % note\nb", "a \\\nb"];

        // When
        let ended = open.map(|latex| ready_to_append(latex).into_owned());
        let kept = closed.map(|latex| ready_to_append(latex).into_owned());

        // Then
        assert_eq!(ended, open.map(|latex| format!("{latex}\n")));
        assert_eq!(kept, closed);
    }

    #[test]
    fn test_a_backslash_at_the_end_of_an_equation_is_reported() {
        // Given equations to which rinx appends LaTeX
        let renderer = MathRenderer::new();
        let bodies: [&[&str]; 3] = [&[r"a \", "b"], &[r"a \", "beta"], &[r"a \\ b \"]];

        for body in bodies {
            // When
            let parts: Vec<_> = body.iter().map(ToString::to_string).collect();
            let drawn = renderer.to_html(&assemble_latex(&parts), MathDisplay::Block);

            // Then
            let message = r#"Unknown command "\" at the end of a line."#;
            assert_eq!(drawn, Err(message.to_string()), "{body:?}");
        }
    }

    #[test]
    fn test_an_equation_may_end_in_a_comment() {
        // Given equations to which rinx appends LaTeX
        let renderer = MathRenderer::new();
        let bodies: [&[&str]; 2] = [&[r"a \\ b % note"], &["a % note", "b"]];

        for body in bodies {
            // When
            let parts: Vec<_> = body.iter().map(ToString::to_string).collect();
            let drawn = renderer.to_html(&assemble_latex(&parts), MathDisplay::Block);

            // Then
            let drawn = drawn.expect("a comment is valid LaTeX").mathml;
            assert_eq!(drawn.matches("<mtr").count(), 2, "{body:?}: {drawn}");
        }
    }

    #[test]
    fn test_to_html_renders_inline_math_without_a_display_attribute() {
        // Given
        let renderer = MathRenderer::new();

        // When
        let html = renderer
            .to_html("a + b", MathDisplay::Inline)
            .expect("valid LaTeX should convert")
            .mathml;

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
            .expect("valid LaTeX should convert")
            .mathml;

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
            .expect("valid LaTeX should convert")
            .mathml;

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
            .expect("valid LaTeX should convert")
            .mathml;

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
            .expect("aligned is supported")
            .mathml;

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
        assert!(numbered.expect("align is supported").mathml.contains("(2)"));
        let without = without.expect("align is supported").mathml;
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
                let html = html.expect("the logos are known").mathml;
                let texts = html.split("<mtext").skip(1);
                let texts = texts.filter_map(|text| text.split(['>', '<']).nth(1));
                assert_eq!(texts.collect::<String>(), letters, "{html}");
            }
        }
    }

    #[test]
    fn test_to_html_draws_the_text_boxes_of_latex() {
        // Given
        let renderer = MathRenderer::new();
        let of_the_size_of_a_text =
            "<mrow displaystyle=\"false\" scriptlevel=\"0\"><mtext>a\u{a0}b</mtext></mrow>";

        for latex in [r"\mbox{a b}", r"x_{\mbox{a {b}}}", r"x^\hbox{a b}"] {
            // When
            let html = renderer.to_html(latex, MathDisplay::Inline);

            // Then the text keeps its space and does not shrink as a script
            let html = html.unwrap().mathml;
            assert!(html.contains(of_the_size_of_a_text), "{html}");
        }
    }

    #[test]
    fn test_to_html_draws_the_upright_text_of_latex() {
        // Given
        let renderer = MathRenderer::new();

        for (latex, text) in [
            (r"x_\textnormal{a b}", "<mtext>a\u{a0}b</mtext></msub>"),
            (r"\textup{a b}", "a\u{a0}b</span></mtext>"),
        ] {
            // When
            let html = renderer.to_html(latex, MathDisplay::Inline);

            // Then
            let html = html.unwrap().mathml;
            assert!(html.contains(text), "{html}");
        }
    }

    #[test]
    fn test_the_message_for_a_broken_text_box_names_no_command_of_rinx() {
        // Given
        let renderer = MathRenderer::new();

        for latex in [r"\mbox{a", r"\mbox", r"\mbox{\alpha}", r"\mbox{$x$}"] {
            // When
            let message = renderer.to_html(latex, MathDisplay::Inline).unwrap_err();

            // Then
            assert!(!message.contains(r"\text"), "{message}");
        }
    }

    #[test]
    fn test_a_formula_may_define_a_text_box_itself() {
        // Given
        let renderer = MathRenderer::new();

        // When
        let html = renderer.to_html(r"\renewcommand{\mbox}[1]{z} \mbox{a}", MathDisplay::Inline);

        // Then
        let html = html.unwrap().mathml;
        assert!(html.contains("<mi>z</mi>"), "{html}");
    }

    #[test]
    fn test_a_formula_may_define_a_macro_of_rinx_anew() {
        // Given
        let renderer = MathRenderer::new();

        for latex in [
            r"\newcommand{\mbox}[1]{z#1} x_{\mbox{a}}",
            r"\newcommand\hbox[1]{z#1} \hbox{a}",
            r"\newcommand{\textup}[1]{z} \textup{a}",
            r"\newcommand{\textnormal}[1]{z} \textnormal{a}",
            r"\providecommand{\mbox}[1]{z} \mbox{a}",
            r"\def\mbox#1{z} \mbox{a}",
            r"\newcommand{\TeX}{z}\TeX",
            r"\newcommand{\LaTeX}{z}\LaTeX",
        ] {
            // When
            let inline = renderer.to_html(latex, MathDisplay::Inline);
            let block = renderer.to_html_without_numbers(latex);

            // Then
            for html in [inline, block] {
                let html = html.unwrap().mathml;
                assert!(html.contains("<mi>z</mi>"), "{latex}: {html}");
            }
        }
    }

    #[test]
    fn test_a_formula_that_defines_tex_anew_keeps_the_logo_of_latex() {
        // Given
        let renderer = MathRenderer::new();

        // When
        let html = renderer.to_html(r"\newcommand{\TeX}{z}\LaTeX\TeX", MathDisplay::Inline);

        // Then
        let html = html.unwrap().mathml;
        assert!(html.contains("<mtext>X</mtext>"), "{html}");
        assert!(html.contains("<mi>z</mi>"), "{html}");
    }

    #[test]
    fn test_a_definition_anew_leaves_the_messages_of_a_formula() {
        // Given
        let renderer = MathRenderer::new();

        for (latex, expected) in [
            (
                r"\newcommand{\mbox}{z} \bogus",
                r#"Unknown command "\bogus"."#,
            ),
            (r"\newcommand{\text}{z}", "This command is already defined."),
            (
                r"\newcommand{\mbox}{z}\newcommand{\mbox}{z}",
                "This command is already defined.",
            ),
            (
                "% \\newcommand{\\mbox}{z}\n\\mbox{a",
                r#"Expected closing token "}", but reached end of input."#,
            ),
        ] {
            // When
            let message = renderer.to_html(latex, MathDisplay::Inline).unwrap_err();

            // Then
            assert_eq!(message, expected, "{latex}");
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
                    html.expect("it is valid LaTeX").mathml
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
        let html = html.expect("it is valid LaTeX").mathml;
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
        let html = html.expect("a macro may be redefined").mathml;
        assert!(html.contains("<mi>y</mi>"), "{html}");
        assert!(!html.contains("<mtext>"), "{html}");
    }

    #[test]
    fn test_to_html_reports_unbalanced_braces() {
        // Given
        let renderer = MathRenderer::new();

        // When
        let message = renderer
            .to_html(r"\frac{1}{2", MathDisplay::Inline)
            .expect_err("unbalanced braces should fail");

        // Then
        assert!(message.contains("Expected closing token"), "{message}");
    }

    #[test]
    fn test_refused_latex_is_an_element_that_may_stand_there() {
        // Given
        let (latex, message) = ("a < \"b\"", "Unknown \"<\".");

        // When
        let block = refused_latex(latex, MathDisplay::Block, message);
        let inline = refused_latex(latex, MathDisplay::Inline, message);

        // Then
        let shown = "class=\"math-error\" title=\"Unknown &quot;&lt;&quot;.\">\
                     <code>a &lt; \"b\"</code>";
        assert_eq!(block, format!("<p {shown}</p>"));
        assert_eq!(inline, format!("<span {shown}</span>"));
    }

    #[test]
    fn test_a_backslash_at_the_end_of_a_line_is_named_on_one_line() {
        // Given
        let renderer = MathRenderer::new();

        // When
        let message = renderer
            .to_html("a \\\nb", MathDisplay::Block)
            .expect_err("no command has a line break as its name");

        // Then
        assert_eq!(message, r#"Unknown command "\" at the end of a line."#);
    }

    #[test]
    fn test_on_one_line_replaces_every_line_break() {
        // Given
        let message = "Unknown environment \"a\nb\".";

        // When
        let line = on_one_line(message);

        // Then
        assert_eq!(line, "Unknown environment \"a b\".");
    }

    #[test]
    fn test_to_html_reports_an_unknown_command() {
        // Given
        let renderer = MathRenderer::new();

        // When
        let message = renderer
            .to_html(r"\bogus{x}", MathDisplay::Block)
            .expect_err("an unknown command should fail");

        // Then
        assert!(message.contains("Unknown command"), "{message}");
    }

    #[test]
    fn test_a_formula_that_nests_too_deeply_is_refused() {
        // Given
        let renderer = MathRenderer::new();
        let latex = "{".repeat(20_000);

        // When
        let message = renderer.to_html(&latex, MathDisplay::Block);

        // Then
        let message = message.expect_err("it nests too deeply");
        assert!(message.contains("32 levels"), "{message}");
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

    #[test]
    fn test_a_formula_is_written_with_its_broken_references_reported() {
        // Given a label of the formula itself, one without a number, and none
        let renderer = MathRenderer::new();
        let own = r"\begin{align}a \label{x} \\ \eqref{x}\end{align}";
        let unnumbered = r"\begin{align*}a \label{x} \\ \eqref{x}\end{align*}";
        let formulas = [
            (renderer.to_html(own, MathDisplay::Block), 0),
            (renderer.to_html(unnumbered, MathDisplay::Block), 1),
            (renderer.to_html_without_numbers(own), 1),
            (renderer.to_html(r"\eqref{x}", MathDisplay::Inline), 1),
        ];

        for (formula, count) in formulas {
            // When
            let formula = formula.expect("it is valid LaTeX");
            let (mut html, mut broken) = (String::new(), Vec::new());
            let mut writer = LinkWriter::new(&mut html, LinkState::Outside);
            formula.write(&mut writer, None, &mut broken);

            // Then
            assert_eq!(broken.len(), count, "{html}");
            assert_eq!(html.matches("broken-link").count(), count, "{html}");
            assert_eq!(html == formula.mathml, count == 0, "{html}");
        }
    }
}
