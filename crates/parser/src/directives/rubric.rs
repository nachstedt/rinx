//! `.. rubric::` — a heading that is no section.
//!
//! docutils' directive with Sphinx's `:heading-level:`
//! (`sphinx/directives/patches.py`): the argument is the title, and there is
//! no content.

use rinx_ast::{Directive, Named, Node, Rubric, RubricLevel, TargetName};

use crate::diagnostics::Diagnostics;

use super::error_node::malformed_node;
use super::inline_text::parse_title_argument;
use super::invocation::{DirectiveInvocation, ParseState, single};
use super::option_value::Classes;
use super::options::{DirectiveOptions, classify_options, directive_options};
use super::spec::{Arguments, ContentRule, DirectiveSpec};

const DIRECTIVE: &str = "rubric";

directive_options! {
    /// The options `.. rubric::` takes.
    enum RubricOption {
        /// `:heading-level:`.
        HeadingLevel(RubricLevel) => (["heading-level"], RubricInvalidHeadingLevel, "Which HTML heading it is, from 1 to 6; a paragraph without."),
        /// `:class:`.
        Class(Classes) => (["class"], "Classes for the rubric."),
        /// `:name:`.
        Name(Named<TargetName>) => (["name"], "A label to reference the rubric by."),
    }
}

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const SPEC: DirectiveSpec = DirectiveSpec {
    names: &[DIRECTIVE],
    doc: "A heading that is no section, so it may stand anywhere.",
    arguments: Arguments::ONE_TEXT,
    content: ContentRule::Refused,
    content_hint: None,
    options: <RubricOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// Interprets `.. rubric::`.
pub(in crate::directives) fn interpret_rubric(
    input: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<Node> {
    single(parse_rubric(input, state.diagnostics))
}

/// Parses a `.. rubric::` into a [`Directive::Rubric`], or into a
/// [`Directive::Malformed`] when it has no title.
fn parse_rubric(
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) -> Directive {
    let Some(title) = parse_title_argument(invocation) else {
        // The reader has reported the missing argument.
        return malformed_node(
            invocation,
            format!("{DIRECTIVE}: the directive needs a title as its argument"),
        );
    };
    let mut rubric = Rubric {
        title,
        heading_level: None,
        classes: Vec::new(),
        name: None,
        implicit_name: None,
        slug: None,
        span: invocation.span,
    };
    for (option, _) in classify_options::<RubricOption>(
        &invocation.options,
        DIRECTIVE,
        diagnostics,
        &invocation.ctx,
    ) {
        match option {
            RubricOption::HeadingLevel(level) => rubric.heading_level = Some(level),
            RubricOption::Class(classes) => rubric.classes = classes.0,
            RubricOption::Name(name) => rubric.name = Some(name),
        }
    }
    Directive::Rubric(Box::new(rubric))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{DiagnosticCode, InlineNode};

    /// The first directive of `input`, with the codes the document reports.
    fn parse_first(input: &str) -> (Directive, Vec<DiagnosticCode>) {
        let document = crate::parse_document("test.rst", input);
        let directive = document
            .nodes
            .iter()
            .find_map(|node| match node {
                Node::Directive { directive, .. } => Some(directive.clone()),
                _ => None,
            })
            .expect("a directive");
        let codes = document
            .diagnostics
            .iter()
            .map(|found| found.code)
            .collect();
        (directive, codes)
    }

    fn parse_rubric_of(input: &str) -> (Rubric, Vec<DiagnosticCode>) {
        match parse_first(input) {
            (Directive::Rubric(rubric), codes) => (*rubric, codes),
            (other, _) => panic!("expected a rubric, got {other:?}"),
        }
    }

    #[test]
    fn test_the_argument_is_a_title_with_inline_markup() {
        // Given
        let input = ".. rubric:: Before *you*\n   climb\n";

        // When
        let (rubric, codes) = parse_rubric_of(input);

        // Then
        assert_eq!(
            rubric.title,
            vec![
                InlineNode::Text("Before ".to_string()),
                InlineNode::Emphasis(vec![InlineNode::Text("you".to_string())]),
                InlineNode::Text("\nclimb".to_string()),
            ]
        );
        assert_eq!(rubric.heading_level, None);
        assert!(codes.is_empty(), "{codes:?}");
    }

    #[test]
    fn test_the_options_are_read() {
        // Given
        let input = ".. rubric:: Title\n   :heading-level: 3\n   :class: a b\n   :name: here\n";

        // When
        let (rubric, codes) = parse_rubric_of(input);

        // Then
        assert_eq!(rubric.heading_level, Some(RubricLevel::Three));
        assert_eq!(rubric.classes, ["a", "b"]);
        assert_eq!(
            rubric.name.map(|name| name.value().clone()),
            Some(TargetName::new("here"))
        );
        assert!(codes.is_empty(), "{codes:?}");
    }

    #[test]
    fn test_a_level_html_does_not_have_is_reported_and_dropped() {
        // Given
        let input = ".. rubric:: Title\n   :heading-level: 7\n";

        // When
        let (rubric, codes) = parse_rubric_of(input);

        // Then
        assert_eq!(rubric.heading_level, None);
        assert_eq!(codes, [DiagnosticCode::RubricInvalidHeadingLevel]);
    }

    #[test]
    fn test_a_rubric_without_a_title_is_an_error_block() {
        // Given
        let input = ".. rubric::\n";

        // When
        let (directive, codes) = parse_first(input);

        // Then
        assert!(matches!(directive, Directive::Malformed { .. }));
        assert_eq!(codes, [DiagnosticCode::DirectiveMissingArgument]);
    }

    #[test]
    fn test_a_rubric_may_stand_where_a_section_title_may_not() {
        // Given
        let input = ".. note::\n\n   .. rubric:: Title\n\n   Text.\n";

        // When
        let (directive, codes) = parse_first(input);

        // Then
        let Directive::Admonition { body, .. } = directive else {
            panic!("expected an admonition, got {directive:?}");
        };
        assert!(matches!(
            body.first(),
            Some(Node::Directive {
                directive: Directive::Rubric(_),
                ..
            })
        ));
        assert!(codes.is_empty(), "{codes:?}");
    }
}
