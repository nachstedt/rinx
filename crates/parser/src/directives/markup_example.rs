//! `.. markup-example::` — one piece of markup in reStructuredText and in
//! Markdown, with what both render to.
//!
//! The directive is rinx's own: no Sphinx extension shows two sources with one
//! result. It holds a `.. rst-example::` and a `.. myst-example::`, which add
//! themselves to an [`ExamplePair`]. The result shown is that of the
//! reStructuredText. The Markdown is parsed too, to report what is wrong in it
//! and that it gives the same.

use rinx_ast::{
    CodeBlock, Diagnostic, DiagnosticCode, Directive, InlineNode, MarkupExample, Named, Node,
    RstExample, SourceFormat, Span, TargetName, comparable_nodes,
};
use serde_json::Value;

use crate::blocks::report_refused_roles;
use crate::diagnostics::Diagnostics;
use crate::example_pair::ExamplePair;
use crate::nesting::limit_inline_texts;

use super::conflicting_options::{ConflictingPair, drop_conflicting_options};
use super::error_node::malformed_directive;
use super::inline_text::parse_title_argument;
use super::invocation::{DirectiveInvocation, ParseState, single};
use super::option_value::Classes;
use super::options::{DirectiveOptions, classify_options, directive_options};
use super::rst_example::parse_output_prefix;
use super::spec::{Arguments, ContentRule, DirectiveSpec};

#[cfg(test)]
mod comparison_tests;
mod difference;
mod links;
mod quoted_texts;
mod shown_nodes;
mod texts;

use links::unify_links;
use quoted_texts::difference_of_results;
use shown_nodes::remove_comments;
use texts::join_neighbouring_texts;

directive_options! {
    /// The options `.. markup-example::` takes: those of `.. rst-example::` about
    /// the whole example, and one of its own.
    enum MarkupExampleOption {
        /// `:output-prefix:`.
        OutputPrefix => (["output-prefix"], Text, "Text between the sources and the result, or a default one with no value."),
        /// `:class:`.
        Class(Classes) => (["class"], "Classes for the whole example."),
        /// `:name:`.
        Name(Named<TargetName>) => (["name"], "A label to reference the example by."),
        /// `:no-result:`.
        NoResult => (["no-result"], Flag, "Shows the sources alone, without reading them."),
    }
}

/// What `:no-result:` leaves without a meaning.
const CONFLICTS: &[ConflictingPair] = &[ConflictingPair {
    kept: "no-result",
    ignored: "output-prefix",
}];

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const SPEC: DirectiveSpec = DirectiveSpec {
    names: &["markup-example"],
    doc: "One example in reStructuredText and in Markdown, with what both render to.",
    arguments: Arguments::OPTIONAL_TEXT,
    content: ContentRule::Optional,
    content_hint: None,
    options: <MarkupExampleOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// What a `.. markup-example::` says about the example as a whole.
struct Whole {
    caption: Option<Vec<InlineNode>>,
    output_prefix: Option<Vec<InlineNode>>,
    classes: Vec<String>,
    name: Option<Named<TargetName>>,
    span: Option<Span>,
}

/// Interprets `.. markup-example::`: the example, then what else is written in
/// it.
pub(in crate::directives) fn interpret_markup_example(
    input: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<Node> {
    let (whole, has_result) = read_whole(input, state.diagnostics);
    let pair = ExamplePair::new(has_result, state.section_levels, &input.ctx);
    let mut content = input.content();
    let ctx = content.ctx;
    content.ctx = ctx.inside_example_pair(&pair);
    let mut further = content.parse(state.section_levels, state.diagnostics);
    drop(content);

    let mut rst = None;
    let mut myst = None;
    for source in pair.into_sources() {
        let place = match source.source.format() {
            SourceFormat::Rst => &mut rst,
            SourceFormat::Markdown => &mut myst,
        };
        if place.is_none() {
            *place = Some(source);
        } else {
            further.push(Node::directive(alone(source, Whole::nothing(), has_result)));
        }
    }
    report_unexpected(&further, input, state.diagnostics);

    let example = match (rst, myst) {
        (Some(mut rst), Some(mut myst)) => {
            if has_result {
                // Comparing goes through the texts recursively.
                limit_inline_texts(&mut rst.body, state.diagnostics);
                limit_inline_texts(&mut myst.body, state.diagnostics);
                report_difference(&rst, &myst, input, state.diagnostics);
                // The parse reports those of what the document holds.
                report_refused_roles(&mut myst.body, state.diagnostics);
            }
            join(rst, myst, whole, has_result)
        }
        (Some(only), None) | (None, Some(only)) => {
            report_missing(only.source.format(), input, state.diagnostics);
            alone(only, whole, has_result)
        }
        (None, None) => return without_sources(further, input, state.diagnostics),
    };
    let mut nodes = single(example);
    nodes.append(&mut further);
    nodes
}

/// Reports that the example has no source. Its content, `further`, is shown as it
/// is; only an example without any is shown as an error.
fn without_sources(
    further: Vec<Node>,
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) -> Vec<Node> {
    let error = malformed_directive(
        invocation,
        DiagnosticCode::MarkupExampleMissingSource,
        format!(
            "{}: needs a `{}` and a `{}`",
            invocation.name,
            invocation.ctx.directive("rst-example"),
            invocation.ctx.directive("myst-example")
        ),
        diagnostics,
    );
    if has_content(&further) {
        further
    } else {
        single(error)
    }
}

/// Whether `nodes` hold more than comments.
fn has_content(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| !matches!(node, Node::Comment))
}

/// Reads the caption and the options, and whether the example has a result.
fn read_whole(
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) -> (Whole, bool) {
    let ctx = &invocation.ctx;
    let mut whole = Whole {
        caption: parse_title_argument(invocation),
        span: invocation.span,
        ..Whole::nothing()
    };
    let mut has_result = true;
    let options = classify_options::<MarkupExampleOption>(
        &invocation.options,
        invocation.name,
        diagnostics,
        ctx,
    );
    let options = drop_conflicting_options(options, CONFLICTS, invocation.name, diagnostics, ctx);
    for (option, line) in options {
        match option {
            MarkupExampleOption::OutputPrefix => {
                whole.output_prefix = Some(parse_output_prefix(line, ctx));
            }
            MarkupExampleOption::Class(written) => whole.classes = written.0,
            MarkupExampleOption::Name(written) => whole.name = Some(written),
            MarkupExampleOption::NoResult => has_result = false,
        }
    }
    (whole, has_result)
}

impl Whole {
    /// What an example is without a caption and without options.
    const fn nothing() -> Self {
        Self {
            caption: None,
            output_prefix: None,
            classes: Vec::new(),
            name: None,
            span: None,
        }
    }
}

/// The example of both sources.
fn join(rst: RstExample, myst: RstExample, whole: Whole, has_result: bool) -> Directive {
    Directive::MarkupExample(Box::new(MarkupExample {
        rst: rst.code,
        myst: myst.code,
        caption: whole.caption,
        output_prefix: whole.output_prefix,
        classes: whole.classes,
        name: whole.name,
        body: has_result.then_some(rst.body),
        span: whole.span,
    }))
}

/// `source` without its other half, but with what is said about the whole.
fn alone(source: RstExample, whole: Whole, has_result: bool) -> Directive {
    if has_result {
        Directive::RstExample(Box::new(RstExample {
            code: CodeBlock {
                caption: whole.caption,
                ..source.code
            },
            output_prefix: whole.output_prefix,
            classes: whole.classes,
            name: whole.name,
            span: whole.span.or(source.span),
            ..source
        }))
    } else {
        Directive::CodeBlock(CodeBlock {
            caption: whole.caption,
            classes: whole.classes,
            name: whole.name,
            ..source.code
        })
    }
}

/// Reports that the example has only the source in `format`.
fn report_missing(
    format: SourceFormat,
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) {
    let missing = match format {
        SourceFormat::Rst => "myst-example",
        SourceFormat::Markdown => "rst-example",
    };
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::MarkupExampleMissingSource,
        format!(
            "{}: has no `{}`",
            invocation.name,
            invocation.ctx.directive(missing)
        ),
        invocation.span,
    ));
}

/// Reports `further`, what is written beside the two sources. A comment may
/// stand there.
fn report_unexpected(
    further: &[Node],
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) {
    if has_content(further) {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::MarkupExampleUnexpectedChild,
            format!(
                "{}: holds one `{}` and one `{}` and nothing else",
                invocation.name,
                invocation.ctx.directive("rst-example"),
                invocation.ctx.directive("myst-example")
            ),
            invocation.span,
        ));
    }
}

/// The result `nodes` of a source in `format` as a value that equals that of the
/// same content in the other format.
fn comparable_result(mut nodes: Vec<Node>, format: SourceFormat) -> Value {
    remove_comments(&mut nodes);
    unify_links(&mut nodes);
    let mut nodes = comparable_nodes(&nodes, format);
    join_neighbouring_texts(&mut nodes);
    nodes
}

/// Reports, at the Markdown, that `myst` renders to something else than `rst`.
/// Says nothing of an example that is only quoted.
fn report_difference(
    rst: &RstExample,
    myst: &RstExample,
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) {
    if invocation.ctx.is_quoted_text() {
        return;
    }
    let [of_rst, of_myst] =
        [rst, myst].map(|source| comparable_result(source.body.clone(), source.source.format()));
    if let Some(difference) = difference_of_results(of_rst, of_myst, &invocation.ctx) {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::MarkupExampleResultsDiffer,
            format!(
                "{}: the Markdown gives {}, but the reStructuredText {}",
                invocation.name, difference.second, difference.first
            ),
            myst.span,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{Document, explicit_targets, inline_plain_text};

    /// A pair in reStructuredText of the two texts, with `options` on it.
    fn pair(options: &str, rst: &str, myst: &str) -> String {
        let indented = |text: &str| {
            let lines = text.lines().map(|line| format!("      {line}\n"));
            lines.collect::<String>()
        };
        format!(
            ".. markup-example::{options}\n\n   .. rst-example::\n\n{}\n   .. myst-example::\n\n{}\n",
            indented(rst),
            indented(myst)
        )
    }

    fn parse(text: &str) -> Document {
        crate::parse_document("test.rst", text)
    }

    fn examples(document: &Document) -> Vec<&MarkupExample> {
        let mut found = Vec::new();
        for node in &document.nodes {
            if let Node::Directive {
                directive: Directive::MarkupExample(example),
                ..
            } = node
            {
                found.push(&**example);
            }
        }
        found
    }

    fn codes(document: &Document) -> Vec<&'static str> {
        let codes = document.diagnostics.iter();
        codes.map(|found| found.code.as_str()).collect()
    }

    #[test]
    fn test_both_sources_are_kept_and_the_result_is_there_once() {
        // Given
        let text = pair(
            " A *title*\n   :name: both\n   :class: one\n   :output-prefix: Gives:",
            ".. tip::\n\n   Pick *apples*.",
            "```{tip}\nPick *apples*.\n```",
        );

        // When
        let document = parse(&text);

        // Then
        assert_eq!(document.diagnostics, []);
        assert_eq!(document.nodes.len(), 1);
        let example = examples(&document)[0];
        assert_eq!(example.rst.content, ".. tip::\n\n   Pick *apples*.");
        assert_eq!(example.myst.content, "```{tip}\nPick *apples*.\n```");
        let plain = |text: &Option<Vec<InlineNode>>| text.as_deref().map(inline_plain_text);
        assert_eq!(plain(&example.caption).as_deref(), Some("A title"));
        assert_eq!(plain(&example.output_prefix).as_deref(), Some("Gives:"));
        assert_eq!(example.classes, ["one"]);
        assert!(example.name.is_some());
        assert_eq!(example.body.as_ref().map(Vec::len), Some(1));
    }

    #[test]
    fn test_different_results_are_reported_at_the_markdown() {
        // Given
        let text = pair("", "Some *text*.", "Some **text**.");

        // When
        let document = parse(&text);

        // Then
        assert_eq!(codes(&document), ["markup-example.results-differ"]);
        let found = &document.diagnostics[0];
        assert_eq!(found.span.map(|span| span.start.line), Some(7));
        assert!(
            found.message.ends_with(
                "the Markdown gives Strong \"text\", but the reStructuredText Emphasis \"text\""
            ),
            "{}",
            found.message
        );
    }

    #[test]
    fn test_the_same_mistake_in_both_is_no_difference() {
        for (rst, myst, code) in [
            (":nope:`x`", "{nope}`x`", "interpreted.unknown-role"),
            (
                ".. nope::\n\n   x",
                "```{nope}\nx\n```",
                "directive.unknown",
            ),
        ] {
            // Given / When
            let document = parse(&pair("", rst, myst));

            // Then
            assert_eq!(codes(&document), [code, code], "{rst}");
        }
    }

    #[test]
    fn test_a_comment_silences_the_difference() {
        // Given
        let text = pair("", "a", "b").replace(
            "   .. myst-example::",
            "   .. noqa: markup-example.results-differ\n\n   .. myst-example::",
        );

        // When
        let document = parse(&text);

        // Then
        assert_eq!(codes(&document), ["markup-example.results-differ"]);
        let found = &document.diagnostics[0];
        assert!(rinx_ast::is_suppressed(
            &document.suppressions,
            found.code,
            found.span
        ));
    }

    #[test]
    fn test_the_markdown_leaves_nothing_in_the_document() {
        // Given what gives the page a label, an object and an index entry
        let rst =
            ".. _here:\n\n.. py:function:: f(x)\n\n.. index:: pear\n\n.. note:: a\n   :name: n";
        let myst = "(here)=\n```{py:function} f(x)\n```\n\n```{index} pear\n```\n\n```{note} a\n:name: n\n```";

        // When
        let alone = parse(&format!(".. rst-example::\n\n{}", {
            let lines = rst.lines().map(|line| format!("   {line}\n"));
            lines.collect::<String>()
        }));
        let both = parse(&pair("", rst, myst));

        // Then
        assert_eq!(both.diagnostics, []);
        let Node::Directive {
            directive: Directive::RstExample(example),
            ..
        } = &alone.nodes[0]
        else {
            panic!("an example");
        };
        let body = examples(&both)[0].body.as_deref().expect("a result");
        let comparable = |nodes: &[Node]| comparable_nodes(nodes, SourceFormat::Rst);
        assert_eq!(comparable(body), comparable(&example.body));
        let names = |document: &Document| {
            let targets = explicit_targets(&document.nodes).into_iter();
            targets.map(|target| target.name).collect::<Vec<_>>()
        };
        assert_eq!(names(&both), names(&alone));
        assert_eq!(names(&both).len(), 2);
    }

    #[test]
    fn test_what_the_markdown_defines_ends_with_it() {
        // Given two pairs whose Markdown defines a link, a role and a language
        let example = pair(
            "",
            ".. role:: x(code)\n   :language: c\n\n.. highlight:: c\n\n:x:`a` `b <https://b>`_",
            "```{role} x(code)\n:language: c\n```\n\n```{highlight} c\n```\n\n{x}`a` [b][l]\n\n[l]: https://b",
        );

        // When
        let twice = parse(&format!("{example}\n{example}"));
        let after = parse(&format!(
            "{}\n:x:`a`\n",
            pair("", "a", "```{role} x(code)\n```\n\na")
        ));

        // Then
        assert_eq!(codes(&twice), Vec::<&str>::new(), "{:?}", twice.diagnostics);
        assert_eq!(examples(&twice).len(), 2);
        assert_eq!(codes(&after), ["interpreted.unknown-role"]);
    }

    #[test]
    fn test_the_markdown_does_not_rely_on_the_rst() {
        // Given a role that only the reStructuredText defines
        let text = pair("", ".. role:: x(code)\n\n:x:`a`", "{x}`a`");

        // When
        let codes = codes(&parse(&text));

        // Then
        assert_eq!(
            codes,
            ["markup-example.results-differ", "interpreted.unknown-role"]
        );
    }

    #[test]
    fn test_no_result_reads_neither_source() {
        // Given titles, a label twice and a mistake
        let text = pair(
            "\n   :no-result:",
            ".. _a:\n\nTitle\n=====\n\n.. nope::",
            "(a)=\n# Title\n\n```{nope}\n```",
        );

        // When
        let document = parse(&format!(".. _a:\n\n{text}"));

        // Then
        assert_eq!(document.diagnostics, []);
        assert_eq!(explicit_targets(&document.nodes).len(), 1);
        let example = examples(&document)[0];
        assert_eq!(example.body, None);
        assert!(example.rst.content.contains("====="));
    }

    #[test]
    fn test_a_prefix_needs_a_result() {
        // Given
        let text = pair("\n   :no-result:\n   :output-prefix: Gives:", "a", "a");

        // When
        let document = parse(&text);

        // Then
        assert_eq!(document.diagnostics.len(), 1);
        assert_eq!(examples(&document)[0].output_prefix, None);
    }

    #[test]
    fn test_what_the_children_say_about_the_whole_is_reported() {
        // Given
        let text = pair("", "a", "a").replace(
            ".. rst-example::\n",
            ".. rst-example:: Title\n      :name: n\n      :force:\n      :emphasize-lines: 1\n",
        );

        // When
        let document = parse(&text);

        // Then
        assert_eq!(codes(&document), ["markup-example.misplaced-option"; 2]);
        let lines = document.diagnostics.iter();
        let lines: Vec<_> = lines.map(|it| it.span.map(|at| at.start.line)).collect();
        assert_eq!(lines, [Some(3), Some(4)]);
        let example = examples(&document)[0];
        assert!(example.rst.force);
        assert_eq!(example.rst.emphasize_lines.len(), 1);
        assert_eq!((&example.caption, &example.rst.caption), (&None, &None));
        assert!(explicit_targets(&document.nodes).is_empty());
    }

    #[test]
    fn test_a_source_without_the_other_is_shown_alone() {
        for (kept, options, has_result) in [
            ("rst-example", "", true),
            ("rest-example", "", true),
            ("myst-example", "", true),
            ("myst-example", "   :no-result:\n", false),
        ] {
            // Given
            let text = format!(
                ".. markup-example:: Title\n   :name: whole\n{options}\n   .. {kept}::\n\n      a\n"
            );

            // When
            let document = parse(&text);

            // Then
            assert_eq!(codes(&document), ["markup-example.missing-source"]);
            let Node::Directive { directive, .. } = &document.nodes[0] else {
                panic!("a directive");
            };
            let caption = match directive {
                Directive::RstExample(example) if has_result => {
                    assert_eq!(example.body.len(), 1);
                    &example.code.caption
                }
                Directive::CodeBlock(code) if !has_result => &code.caption,
                other => panic!("{other:?}"),
            };
            assert!(caption.is_some());
            assert_eq!(explicit_targets(&document.nodes).len(), 1);
        }
    }

    #[test]
    fn test_no_source_at_all_is_an_error_block() {
        // Given / When
        let document = parse(".. markup-example::\n\nEnd.\n");

        // Then
        assert_eq!(codes(&document), ["markup-example.missing-source"]);
        assert!(matches!(
            document.nodes[0],
            Node::Directive {
                directive: Directive::Malformed { .. },
                ..
            }
        ));
    }

    #[test]
    fn test_other_content_alone_is_shown_as_it_is() {
        // Given / When
        let document = parse(".. markup-example::\n\n   Kept.\n");

        // Then
        let expected = [
            "markup-example.unexpected-child",
            "markup-example.missing-source",
        ];
        assert_eq!(codes(&document), expected);
        assert!(matches!(document.nodes[..], [Node::Paragraph { .. }]));
    }

    #[test]
    fn test_anything_else_is_reported_and_kept_below() {
        // Given a paragraph, a third source, a source that is not the pair's own,
        // and a comment
        let text = pair("", "a", "a")
            + "   Kept.\n\n   .. A comment.\n\n   .. rst-example::\n\n      Third.\n\n   .. note::\n\n      .. myst-example::\n\n         *Own*.\n";

        // When
        let document = parse(&text);

        // Then
        assert_eq!(codes(&document), ["markup-example.unexpected-child"]);
        assert_eq!(examples(&document).len(), 1);
        let kept = format!("{:?}", &document.nodes[1..]);
        for text in ["Kept.", "Third.", "Own"] {
            assert!(kept.contains(text), "{kept}");
        }
        let comment = pair("", "a", "a") + "   .. A comment.\n";
        assert_eq!(parse(&comment).diagnostics, []);
    }

    #[test]
    fn test_it_works_in_markdown_lists_and_boxes() {
        // Given
        let fences = "````{markup-example}\n:name: n\n```{rst-example}\n*a* :sub:`b`\n```\n\n```{myst-example}\n*a* {sub}`b`, not [c]\n\n[c]: https://c\n```\n````\n";
        let equal = fences.replace(", not [c]", "");
        let indented = |text: &str, by: &str| {
            let lines = text.lines().map(|line| format!("{by}{line}\n"));
            lines.collect::<String>()
        };
        let in_list = format!("- {}", indented(&equal, "  ").trim_start());
        let in_box = format!("`````{{note}}\n{equal}`````\n");

        // When / Then
        for text in [equal.as_str(), &in_list, &in_box] {
            let document = crate::parse_document("test.md", text);
            assert_eq!(document.diagnostics, [], "{text}");
            assert_eq!(explicit_targets(&document.nodes).len(), 1, "{text}");
        }
        let after = format!("{fences}\n[c]\n");
        let document = crate::parse_document("test.md", &after);
        assert_eq!(codes(&document), ["markup-example.results-differ"]);
        let link = format!("{:?}", document.nodes[1]);
        assert!(!link.contains("https://c"), "{link}");
    }

    #[test]
    fn test_a_pair_can_show_a_pair() {
        // Given
        let inner = pair("", "*a*", "*a*");
        let fences = "`````{markup-example}\n````{rst-example}\n*a*\n````\n````{myst-example}\n*a*\n````\n`````";

        // When
        let document = parse(&pair("", &inner, fences));

        // Then
        assert_eq!(document.diagnostics, []);
        let body = examples(&document)[0].body.as_deref().expect("a result");
        assert!(matches!(
            body,
            [Node::Directive {
                directive: Directive::MarkupExample(_),
                ..
            }]
        ));
    }

    #[test]
    fn test_the_directive_is_named_as_its_page_writes_it() {
        // Given / When
        let document = crate::parse_document("test.md", "```{markup-example}\n```\n");

        // Then
        let message = &document.diagnostics[0].message;
        assert!(message.contains("`{rst-example}`"), "{message}");
    }
}
