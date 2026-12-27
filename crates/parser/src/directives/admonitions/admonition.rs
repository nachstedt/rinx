//! `.. note::`, `.. warning::` and the other specific admonitions, and the
//! generic `.. admonition::`.

use crate::diagnostics::Diagnostics;
use crate::directives::inline_text::parse_title_argument;
use crate::directives::invocation::{DirectiveInvocation, ParseState, single, unknown};
use crate::directives::option_value::Classes;
use crate::directives::options::{DirectiveOptions, classify_options, directive_options};
use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec};
use crate::section_levels::SectionLevels;
use rinx_ast::{AdmonitionKind, Directive, InlineNode, Named, TargetName};

/// The title a generic `.. admonition::` shows: its argument, or a
/// placeholder when the argument is missing — which the reader has reported.
fn generic_title(invocation: &DirectiveInvocation<'_, '_>) -> Vec<InlineNode> {
    parse_title_argument(invocation)
        .unwrap_or_else(|| vec![InlineNode::Text("Admonition".to_string())])
}

directive_options! {
    /// The options every callout takes from docutils.
    pub(super) enum CalloutOption {
        /// `:class:`.
        Class(Classes) => (["class"], "Classes for the callout."),
        /// `:name:`.
        Name(Named<TargetName>) => (["name"], "A label to reference the callout by."),
    }
}

/// What the [`CalloutOption`]s of a callout say.
#[derive(Default)]
pub(super) struct Callout {
    pub(super) classes: Vec<String>,
    pub(super) name: Option<Named<TargetName>>,
}

impl Callout {
    /// Takes in `option`.
    pub(super) fn set(&mut self, option: CalloutOption) {
        match option {
            CalloutOption::Class(classes) => self.classes = classes.0,
            CalloutOption::Name(name) => self.name = Some(name),
        }
    }
}

/// Whether the text of a callout with `classes` is folded, and then whether it
/// starts unfolded. The classes are those of the extension sphinx-togglebutton,
/// which many pages fold a callout with.
pub(crate) fn folded_by_class(classes: &[String]) -> Option<bool> {
    let has = |name: &str| classes.iter().any(|class| class == name);
    has("dropdown").then(|| has("toggle-shown"))
}

directive_options! {
    /// The options an admonition takes: docutils' two and Sphinx's
    /// `:collapsible:`.
    enum AdmonitionOption {
        /// `:collapsible:`.
        Collapsible => (["collapsible"], Choice(|| vec!["open", "closed"]), "Draws the callout folded; `open` starts it unfolded.");
        Callout(CalloutOption),
    }
}

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const ADMONITION_SPEC: DirectiveSpec = DirectiveSpec {
    names: &[
        "attention",
        "caution",
        "danger",
        "error",
        "hint",
        "important",
        "note",
        "tip",
        "warning",
    ],
    doc: "A callout of one of docutils' nine kinds, titled by its kind.",
    arguments: Arguments::NONE,
    content: ContentRule::Required,
    content_hint: None,
    options: <AdmonitionOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const GENERIC_ADMONITION_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["admonition"],
    doc: "A callout titled by its argument.",
    arguments: Arguments::ONE_TEXT,
    content: ContentRule::Required,
    content_hint: None,
    options: <AdmonitionOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// Interprets `.. note::` and the other eight titled by their kind: the text
/// after the `::` is the first line of the content.
pub(in crate::directives) fn interpret_admonition(
    input: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<rinx_ast::Node> {
    let Ok(kind) = input.name.parse::<rinx_ast::AdmonitionKind>() else {
        return unknown(input, state);
    };
    single(parse_admonition(
        kind,
        None,
        input,
        state.section_levels,
        state.diagnostics,
    ))
}

/// Interprets `.. admonition::`, whose marker text is its title rather than
/// content.
pub(in crate::directives) fn interpret_generic_admonition(
    input: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<rinx_ast::Node> {
    single(parse_admonition(
        rinx_ast::AdmonitionKind::Admonition,
        Some(generic_title(input)),
        input,
        state.section_levels,
        state.diagnostics,
    ))
}

/// Parses an admonition of `kind` from its content, which for every kind but
/// the generic one may have begun on the marker line.
pub(super) fn parse_admonition(
    kind: AdmonitionKind,
    title: Option<Vec<InlineNode>>,
    invocation: &DirectiveInvocation<'_, '_>,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
) -> Directive {
    // `:collapsible:` alone or `:collapsible: closed` starts closed.
    let mut collapsible = None;
    let mut callout = Callout::default();
    for (option, line) in classify_options::<AdmonitionOption>(
        &invocation.options,
        invocation.name,
        diagnostics,
        &invocation.ctx,
    ) {
        match option {
            AdmonitionOption::Collapsible => {
                collapsible = Some(line.value.eq_ignore_ascii_case("open"));
            }
            AdmonitionOption::Callout(option) => callout.set(option),
        }
    }
    Directive::Admonition {
        kind,
        title,
        collapsible: collapsible.or_else(|| folded_by_class(&callout.classes)),
        classes: callout.classes,
        name: callout.name,
        body: invocation.content().parse(section_levels, diagnostics),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::ParseCtx;
    use crate::parse_document;
    use rinx_ast::{DiagnosticCode, Domain, InlineNode, Node, Position};

    /// Parses an admonition of `kind` titled `title`, with `body` below its
    /// marker, as the reader hands it over.
    fn admonition(
        kind: AdmonitionKind,
        title: Option<Vec<InlineNode>>,
        body: &[&str],
    ) -> Directive {
        let mut diagnostics = Diagnostics::default();
        let ctx = ParseCtx::with_domain(Domain::Py);
        let invocation = crate::directives::rst_block::test_invocation(
            "note",
            &ADMONITION_SPEC,
            "",
            body,
            &mut diagnostics,
            &ctx,
        );
        parse_admonition(
            kind,
            title,
            &invocation,
            &mut SectionLevels::default(),
            &mut diagnostics,
        )
    }

    fn only_admonition(input: &str) -> (Option<Vec<InlineNode>>, Option<bool>, Vec<Node>) {
        let doc = parse_document("test.rst", input);
        let [
            Node::Directive {
                directive:
                    Directive::Admonition {
                        title,
                        collapsible,
                        body,
                        ..
                    },
                ..
            },
        ] = &doc.nodes[..]
        else {
            panic!("Expected one Admonition, got {:?}", doc.nodes);
        };
        (title.clone(), *collapsible, body.clone())
    }

    #[test]
    fn test_parse_admonition_basic() {
        // Given
        let kind = AdmonitionKind::Note;

        // When
        let directive = admonition(kind, None, &["Body line"]);

        // Then
        let Directive::Admonition {
            kind, title, body, ..
        } = directive
        else {
            panic!("Expected Admonition directive");
        };
        assert_eq!(kind, AdmonitionKind::Note);
        assert_eq!(title, None);
        assert_eq!(body.len(), 1);
    }

    #[test]
    fn test_parse_admonition_keeps_the_title_it_is_given() {
        // Given
        let title = Some(vec![InlineNode::Text("Custom Title".to_string())]);

        // When
        let directive = admonition(AdmonitionKind::Admonition, title, &["Body line"]);

        // Then
        let Directive::Admonition { title, .. } = directive else {
            panic!("Expected Admonition directive");
        };
        assert_eq!(
            title.as_deref().map(rinx_ast::inline_plain_text).as_deref(),
            Some("Custom Title")
        );
    }

    #[test]
    fn test_parse_admonition_collapsible() {
        // Given
        let lines = [":collapsible: open", "", "Content"];

        // When
        let directive = admonition(AdmonitionKind::Warning, None, &lines);

        // Then
        let Directive::Admonition {
            collapsible, body, ..
        } = directive
        else {
            panic!("Expected Admonition directive");
        };
        assert_eq!(collapsible, Some(true));
        assert_eq!(body.len(), 1);
    }

    #[test]
    fn test_parse_admonition_keeps_its_classes_and_its_name() {
        // Given
        let lines = [":class: tip wide", ":name: A  b", "", "Content"];

        // When
        let directive = admonition(AdmonitionKind::Note, None, &lines);

        // Then
        let Directive::Admonition {
            collapsible,
            classes,
            name,
            ..
        } = directive
        else {
            panic!("Expected Admonition directive");
        };
        assert_eq!(collapsible, None);
        assert_eq!(classes, ["tip", "wide"]);
        assert_eq!(
            name.map(|it| it.value().clone()),
            Some(TargetName::new("a b"))
        );
    }

    #[test]
    fn test_folded_by_class_is_what_sphinx_togglebutton_does() {
        // Given
        let folded = |classes: &str| {
            let classes: Vec<_> = classes.split_whitespace().map(str::to_string).collect();
            folded_by_class(&classes)
        };

        // When / Then
        assert_eq!(folded("a toggle-shown"), None);
        assert_eq!(folded("a dropdown"), Some(false));
        assert_eq!(folded("dropdown toggle-shown"), Some(true));
    }

    #[test]
    fn test_the_option_wins_over_the_class_that_folds() {
        // Given
        let lines = [":class: dropdown", ":collapsible: open", "", "Content"];

        // When
        let directive = admonition(AdmonitionKind::Note, None, &lines);

        // Then
        assert!(matches!(
            directive,
            Directive::Admonition {
                collapsible: Some(true),
                ..
            }
        ));
    }

    #[test]
    fn test_generic_title_is_the_argument() {
        // Given / When
        let (title, ..) = only_admonition(".. admonition:: Custom *Title*\n\n   Body.");

        // Then
        assert_eq!(
            title,
            Some(vec![
                InlineNode::Text("Custom ".to_string()),
                InlineNode::Emphasis(vec![InlineNode::Text("Title".to_string())]),
            ])
        );
    }

    #[test]
    fn test_generic_title_falls_back_to_a_placeholder() {
        // Given / When — the missing argument is the reader's to report
        let (title, ..) = only_admonition(".. admonition::\n\n   Body.");

        // Then
        assert_eq!(
            title,
            Some(vec![InlineNode::Text("Admonition".to_string())])
        );
    }

    #[test]
    fn test_parse_reports_a_missing_generic_title_on_the_marker_line() {
        // Given
        let input = "Intro.\n\n.. admonition::\n\n   Body.\n";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        let diagnostic = doc
            .diagnostics
            .iter()
            .find(|d| d.code == DiagnosticCode::DirectiveMissingArgument)
            .expect("reported");
        assert_eq!(diagnostic.span.expect("positioned").start.line, 3);
    }

    #[test]
    fn test_parse_admonition_places_a_diagnostic_below_its_options_on_its_own_line() {
        // Given — the unknown directive sits on line 4, below an option and a
        // blank line
        let input = ".. note::\n   :collapsible:\n\n   .. bogus::\n";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        let lines: Vec<u32> = doc
            .diagnostics
            .iter()
            .filter(|d| d.code == DiagnosticCode::DirectiveUnknown)
            .map(|d| d.span.expect("a directive has a position").start.line)
            .collect();
        assert_eq!(lines, [4]);
    }

    #[test]
    fn test_parse_note_keeps_content_written_on_its_marker_line() {
        // Given
        let input = ".. note:: Plain text\n";

        // When
        let (title, _, body) = only_admonition(input);

        // Then
        assert_eq!(title, None);
        assert_eq!(
            body,
            [Node::paragraph(vec![InlineNode::Text(
                "Plain text".to_string()
            )])]
        );
    }

    #[test]
    fn test_parse_warning_keeps_content_written_on_its_marker_line() {
        // Given
        let input = ".. warning:: Careful\n\n   More.\n";

        // When
        let (_, _, body) = only_admonition(input);

        // Then
        assert_eq!(body.len(), 2);
    }

    #[test]
    fn test_parse_note_reads_an_option_below_marker_line_content() {
        // Given
        let input = ".. note:: Some text\n   :collapsible: open\n\n   Body.\n";

        // When
        let (_, collapsible, body) = only_admonition(input);

        // Then
        assert_eq!(collapsible, Some(true));
        assert_eq!(
            body,
            [
                Node::paragraph(vec![InlineNode::Text("Some text".to_string())]),
                Node::paragraph(vec![InlineNode::Text("Body.".to_string())]),
            ]
        );
    }

    #[test]
    fn test_parse_note_reads_an_option_below_content_starting_the_body() {
        // Given — docutils reads the first block's field lines as options
        // wherever the content above them began
        let input = ".. note::\n   Some text\n   :collapsible:\n";

        // When
        let (_, collapsible, body) = only_admonition(input);

        // Then
        assert_eq!(collapsible, Some(false));
        assert_eq!(body.len(), 1);
    }

    #[test]
    fn test_parse_note_keeps_a_role_opening_its_body_as_content() {
        // Given
        let input = ".. note::\n   :ref:`label` explains it.\n";

        // When
        let (_, collapsible, body) = only_admonition(input);

        // Then
        assert_eq!(collapsible, None);
        assert_eq!(body.len(), 1);
    }

    #[test]
    fn test_parse_note_places_a_marker_line_diagnostic_at_its_column() {
        // Given an invalid PEP number written after the marker's `::`, and
        // another on the line continuing it
        let input = ".. note:: See :pep:`eight`.\n   And :pep:`nine`.\n";

        // When
        let doc = parse_document("test.rst", input);

        // Then
        let starts: Vec<Position> = doc
            .diagnostics
            .iter()
            .filter_map(|d| d.span.map(|span| span.start))
            .collect();
        assert_eq!(starts, [Position::new(1, 15), Position::new(2, 8)]);
    }

    #[test]
    fn test_interpret_admonition_refuses_a_name_no_admonition_kind_spells() {
        // Given — `seealso` is a directive of its own, no admonition kind
        let ctx = ParseCtx::with_domain(Domain::Py);
        let mut section_levels = SectionLevels::default();
        let mut diagnostics = Diagnostics::default();
        let input = crate::directives::rst_block::test_invocation(
            "seealso",
            &ADMONITION_SPEC,
            "",
            &[],
            &mut diagnostics,
            &ctx,
        );

        // When
        let nodes = interpret_admonition(
            &input,
            &mut ParseState {
                section_levels: &mut section_levels,
                diagnostics: &mut diagnostics,
            },
        );

        // Then
        assert!(matches!(
            nodes[..],
            [Node::Directive {
                directive: Directive::Unknown { .. },
                ..
            }]
        ));
    }
}
