//! `.. button-link::` — sphinx-design's button-shaped external link.
//!
//! sphinx-design's `_ButtonDirective.option_spec` is the authority for every
//! name and value below, and its `directives.choice` validators are why
//! `:color:` and `:align:` are matched case-insensitively against a closed
//! set.
//!
//! Two shapes here differ from the sphinx-design directives already parsed in
//! this crate. The directive's **content is its label**, parsed as inline
//! markup rather than as block content. And the argument is **required**:
//! with nothing to point at there is no button, so it degrades to a
//! [`Directive::Malformed`] that quotes its source, the way an argument-less
//! `.. image::` does.
//!
//! An unreadable *option* never costs the button, the error-resilience every
//! directive here follows.

use crate::directives::invocation::{DirectiveInvocation, ParseState, single};
use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec};
use rinx_ast::{
    ButtonFlag, ButtonLink, ButtonTarget, Diagnostic, DiagnosticCode, Directive, InlineNode,
    SemanticColor, Span, TextAlign, inline_nodes,
};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;

use super::error_node::malformed_node;
use super::inline_text::parse_inline_lines;
use super::option_value::{Classes, NonEmptyText};
use super::options::{
    DirectiveOptions, OptionLine, classify_options, directive_options, uri_argument,
};
use super::placed_text::PlacedText;

const DIRECTIVE: &str = "button-link";

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const SPEC: DirectiveSpec = DirectiveSpec {
    names: &["button-link"],
    doc: "A link drawn as a button.",
    arguments: Arguments::ONE_TEXT,
    content: ContentRule::Optional,
    content_hint: None,
    options: <ButtonLinkOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// Interprets `.. button-link::`.
pub(in crate::directives) fn interpret_button_link(
    input: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<rinx_ast::Node> {
    single(parse_button_link(input, state.diagnostics))
}

/// Parses a `.. button-link::` into a [`Directive::ButtonLink`].
pub(super) fn parse_button_link(
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) -> Directive {
    let ctx = &invocation.ctx;
    let directive_span = invocation.span;
    let option_lines = &invocation.options;

    let target = uri_argument(invocation.argument(0));
    if target.is_empty() {
        // The reader has reported the missing argument.
        return malformed_node(
            invocation,
            format!("{DIRECTIVE}: the directive needs a URL as its argument"),
        );
    }

    let mut button = ButtonLink::new(ButtonTarget::Url(target));
    button.span = directive_span;
    read_options(&mut button, option_lines, diagnostics, ctx);
    if button.has_unusable_outline() {
        report_unusable_outline(option_lines, diagnostics, ctx);
    }

    let content = invocation.content();
    button.label = parse_label(&content.lines, 0, diagnostics, &content.ctx);
    Directive::ButtonLink(Box::new(button))
}

/// Reads the directive's content as the button's label.
///
/// `body_start` rebases the lines onto the directive body, since they arrive
/// already split from the option block above them.
fn parse_label(
    content: &[String],
    body_start: usize,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<InlineNode> {
    let lines = content.iter().enumerate().map(|(offset, line)| {
        let text = line.as_str();
        (body_start + offset, PlacedText { text, column: 0 })
    });
    let label = parse_inline_lines(lines, ctx).unwrap_or_default();
    report_nested_references(&label, diagnostics, ctx);
    label
}

/// Reports every link written in the label. One a substitution puts there is
/// reported once substitutions are resolved, see
/// [`nested_reference_diagnostic`].
fn report_nested_references(
    label: &[InlineNode],
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    for node in inline_nodes(label).filter(|node| node.renders_as_link()) {
        let span = node.span().or_else(|| ctx.line_span(0, ""));
        diagnostics.push(nested_reference_diagnostic(span));
    }
}

/// The report of a link in the label, written at `span`.
///
/// A button *is* a link, so one in its label would nest an `<a>` inside
/// another. It is kept in the node and drawn without its `<a>` — dropping it
/// would lose what the author wrote.
pub(crate) fn nested_reference_diagnostic(span: Option<Span>) -> Diagnostic {
    Diagnostic::at(
        DiagnosticCode::ButtonLinkNestedReference,
        format!(
            "{DIRECTIVE}: a link in the label would stand inside the button's own, \
             so it is shown without its link — the button already links to its argument"
        ),
        span,
    )
}

directive_options! {
    /// The options `.. button-link::` takes: sphinx-design's nine.
    enum ButtonLinkOption {
        /// `:color:`.
        Color(SemanticColor) => (["color"], ButtonLinkInvalidColor, "The button's colour."),
        /// `:align:`.
        Align(TextAlign) => (["align"], ButtonLinkInvalidAlign, "Where the button sits on its line."),
        /// `:tooltip:`.
        Tooltip(NonEmptyText) => (["tooltip"], "Text shown when hovering the button."),
        /// `:class:`.
        Class(Classes) => (["class"], "Classes for the button."),
        /// `:outline:`.
        Outline => (["outline"], Flag, "Draws the button as an outline."),
        /// `:expand:`.
        Expand => (["expand"], Flag, "Stretches the button across its line."),
        /// `:click-parent:`.
        ClickParent => (["click-parent"], Flag, "Makes the whole parent element clickable."),
        /// `:shadow:`.
        Shadow => (["shadow"], Flag, "Draws a shadow under the button."),
        // Accepted by sphinx-design here only because both button directives
        // share one option spec.
        _ => (["ref-type"], Text, "How a button-ref resolves its target; meaningless here.", "it selects how a `button-ref` resolves its target, and this directive's argument is a URL"),
    }
}

/// Reads every option onto `button`, returning the lines nobody claimed.
fn read_options(
    button: &mut ButtonLink,
    option_lines: &[OptionLine],
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    for (option, _line) in
        classify_options::<ButtonLinkOption>(option_lines, DIRECTIVE, diagnostics, ctx)
    {
        match option {
            // `directives.flag` accepts no value at all, so what matters is
            // only that one of the four was written.
            ButtonLinkOption::Outline => {
                button.flags.insert(ButtonFlag::Outline);
            }
            ButtonLinkOption::Expand => {
                button.flags.insert(ButtonFlag::Expand);
            }
            ButtonLinkOption::ClickParent => {
                button.flags.insert(ButtonFlag::ClickParent);
            }
            ButtonLinkOption::Shadow => {
                button.flags.insert(ButtonFlag::Shadow);
            }
            ButtonLinkOption::Color(color) => button.color = Some(color),
            ButtonLinkOption::Align(align) => button.align = Some(align),
            ButtonLinkOption::Tooltip(tooltip) => button.tooltip = Some(tooltip.0),
            ButtonLinkOption::Class(classes) => button.class = classes.0,
        }
    }
}

/// Reports an `:outline:` with no `:color:` to outline.
///
/// sphinx-design adds a colour class only when `:color:` was written, so
/// `:outline:` alone produces nothing at all. Pointed at the `:outline:` line,
/// which is the one the author can act on — the missing option has no line.
fn report_unusable_outline(
    option_lines: &[OptionLine],
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    let Some(line) = option_lines
        .iter()
        .find(|line| line.name == ButtonFlag::Outline.as_str())
    else {
        return;
    };
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::ButtonLinkUnusableOutline,
        format!(
            "{DIRECTIVE}: :outline: has no :color: to outline, so it was ignored — \
             add a :color:, which is what an outline is drawn in"
        ),
        line.span(ctx),
    ));
}

#[cfg(test)]
mod tests;
