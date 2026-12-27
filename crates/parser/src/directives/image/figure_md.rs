//! `figure-md`, MyST-Parser's own directive: a figure whose picture is an image
//! of Markdown, or an `<img>`, above the caption.
//!
//! It is the same [`Figure`] that `figure` makes. MyST-Parser refuses it in
//! reStructuredText; here it works there too, with an `.. image::` in it, as
//! every directive works in both formats.

use rinx_ast::{
    DiagnosticCode, Directive, Figure, FigureWidth, ImageOptions, InlineNode, Named, Node,
    TargetName,
};

use crate::directives::body::DirectiveContent;
use crate::directives::error_node::malformed_directive;
use crate::directives::invocation::{DirectiveInvocation, ParseState};
use crate::directives::option_value::Classes;
use crate::directives::options::{DirectiveOptions, classify_options, directive_options};
use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec};

use super::figure::report_caption_classes;
use super::options::{BlockOnlyImageOption, CommonImageOptions, read_block_only_image_option};

const DIRECTIVE: &str = "figure-md";

/// What the content has to be, as the report about any other says.
const EXPECTED: &str =
    "figure-md: expected one image, then a blank line and one paragraph as the caption";

directive_options! {
    /// The options `figure-md` takes. All are about the figure, as the image has
    /// its own in braces or as an `<img>`.
    enum FigureMdOption {
        /// `:width:`.
        Width(FigureWidth) => (["width"], ImageInvalidLength, "The figure's width, or `image` for the picture's."),
        /// `:class:`.
        Class(Classes) => (["class"], "Classes for the figure.");
        Placed(BlockOnlyImageOption),
    }
}

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const FIGURE_MD_SPEC: DirectiveSpec = DirectiveSpec {
    names: &[DIRECTIVE],
    doc: "A picture written in Markdown, and its caption. The argument is a label to reference it by.",
    arguments: Arguments::OPTIONAL_TEXT,
    content: ContentRule::Optional,
    content_hint: None,
    options: <FigureMdOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// Interprets `figure-md`: the figure, and above it the targets for all of its
/// names but one.
pub(in crate::directives) fn interpret_figure_md(
    input: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<Node> {
    let mut placed = CommonImageOptions::empty();
    let mut figwidth = None;
    let mut figclasses = Vec::new();
    let ctx = &input.ctx;
    let diagnostics = &mut *state.diagnostics;
    for (option, line) in
        classify_options::<FigureMdOption>(&input.options, DIRECTIVE, diagnostics, ctx)
    {
        match option {
            FigureMdOption::Width(width) => figwidth = Some(width),
            FigureMdOption::Class(classes) => figclasses = classes.0,
            FigureMdOption::Placed(option) => {
                read_block_only_image_option(
                    option,
                    line,
                    &mut placed,
                    DIRECTIVE,
                    diagnostics,
                    ctx,
                );
            }
        }
    }

    let content = input.content().without_suppression_sites();
    let content = DirectiveContent {
        ctx: content.ctx.with_html_images(),
        ..content
    };
    let blocks = content.parse(state.section_levels, state.diagnostics);
    let Some(body) = FigureMdBody::read(blocks) else {
        return vec![Node::directive(malformed_directive(
            input,
            DiagnosticCode::FigureMdInvalidContent,
            EXPECTED.to_string(),
            state.diagnostics,
        ))];
    };
    report_caption_classes(
        &body.caption_classes,
        ":class:",
        input.content_span(),
        state.diagnostics,
    );

    // MyST-Parser passes over `:name:`. Whoever writes it means a name.
    let mut names: Vec<_> = argument_name(input)
        .into_iter()
        .chain(placed.name)
        .collect();
    let name = (!names.is_empty()).then(|| names.remove(0));
    let mut nodes = body.targets;
    nodes.extend(names.into_iter().map(target));
    nodes.push(Node::directive(Directive::Figure(Box::new(Figure {
        image: ImageOptions {
            name,
            // The box has one place on the page for itself and its picture.
            align: placed.align.or(body.image.align),
            ..body.image
        },
        figwidth,
        figclasses,
        caption: Some(body.caption),
        legend: Vec::new(),
    }))));
    nodes
}

/// The name that the argument of `input` gives the figure.
fn argument_name(input: &DirectiveInvocation<'_, '_>) -> Option<Named<TargetName>> {
    let written = input.argument(0).trim();
    (!written.is_empty()).then(|| {
        Named::new(
            TargetName::new(written),
            input.ctx.record_name(input.argument_span()),
        )
    })
}

/// The target `name`, which leads to what stands below it.
fn target(name: Named<TargetName>) -> Node {
    Node::Target {
        name,
        destination: None,
        block: None,
    }
}

/// What the content of a `figure-md` holds.
struct FigureMdBody {
    /// The names given to the image or the caption, which are the figure's.
    targets: Vec<Node>,
    image: ImageOptions,
    caption: Vec<InlineNode>,
    caption_classes: Vec<String>,
}

impl FigureMdBody {
    /// Reads `blocks`, which must be an image and a paragraph. Nothing else is
    /// taken: MyST-Parser refuses it too, but for a text behind the image, which
    /// it leaves out.
    fn read(blocks: Vec<Node>) -> Option<Self> {
        let is_target = |node: &Node| {
            matches!(
                node,
                Node::Target {
                    destination: None,
                    ..
                }
            )
        };
        let (mut targets, blocks): (Vec<_>, Vec<_>) = blocks.into_iter().partition(is_target);
        let [image, caption] = <[Node; 2]>::try_from(blocks).ok()?;
        let mut image = image_of(image, &mut targets)?;
        targets.extend(image.name.take().map(target));
        let Node::Paragraph {
            content, classes, ..
        } = caption
        else {
            return None;
        };
        Some(Self {
            targets,
            image,
            caption: content,
            caption_classes: classes,
        })
    }
}

/// The image that is all of `block`. The names in front of it go to `targets`.
fn image_of(block: Node, targets: &mut Vec<Node>) -> Option<ImageOptions> {
    let content = match block {
        Node::Directive {
            directive: Directive::Image(options),
            ..
        } => return Some(*options),
        Node::Paragraph { content, .. } => content,
        _ => return None,
    };
    let mut image = None;
    for node in content {
        match node {
            InlineNode::InternalTarget { text, name } if text.is_empty() => {
                targets.push(target(name));
            }
            InlineNode::InlineImage(options) if image.is_none() => image = Some(*options),
            _ => return None,
        }
    }
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::ParseCtx;
    use crate::parse;
    use rinx_ast::{AssetUri, ImageAlign, inline_plain_text};

    /// The nodes of `text`, a page of Markdown, and the codes of its reports.
    fn markdown(text: &str) -> (Vec<Node>, Vec<DiagnosticCode>) {
        let parsed = parse("a.md", text, &ParseCtx::default());
        let codes = parsed
            .document
            .diagnostics
            .iter()
            .map(|it| it.code)
            .collect();
        (parsed.document.nodes, codes)
    }

    /// The figure that is the last of `nodes`, and the names above it.
    fn figure(nodes: &[Node]) -> (&Figure, Vec<&str>) {
        let Some((
            Node::Directive {
                directive: Directive::Figure(figure),
                ..
            },
            above,
        )) = nodes.split_last()
        else {
            panic!("a figure: {nodes:?}");
        };
        let names = above.iter().map(|node| match node {
            Node::Target { name, .. } => name.value().as_str(),
            node => panic!("a target: {node:?}"),
        });
        (figure, names.collect())
    }

    /// The name of `image`.
    fn name(image: &ImageOptions) -> Option<&str> {
        image.name.as_ref().map(|name| name.value().as_str())
    }

    #[test]
    fn test_a_figure_is_an_image_and_its_caption() {
        // Given
        let text = "```{figure-md} My Fig\n:width: 50%\n:class: a b\n:align: left\n\n\
                    ![A fish](fish.png \"T\")\n\nThe *caption*\n```\n";

        // When
        let (nodes, codes) = markdown(text);

        // Then
        assert_eq!(codes, []);
        let (figure, names) = figure(&nodes);
        assert_eq!(names, Vec::<&str>::new());
        assert_eq!(figure.image.uri, AssetUri::new("fish.png"));
        assert_eq!(figure.image.alt.as_deref(), Some("A fish"));
        assert!(figure.image.title.is_some());
        assert_eq!(name(&figure.image), Some("my fig"));
        assert_eq!(figure.image.align, Some(ImageAlign::Left));
        assert!(matches!(figure.figwidth, Some(FigureWidth::Percentage(_))));
        assert_eq!(figure.figclasses, ["a", "b"]);
        let caption = figure.caption.as_deref().map(inline_plain_text);
        assert_eq!(caption.as_deref(), Some("The caption"));
        assert_eq!(figure.legend, []);
    }

    #[test]
    fn test_an_img_is_an_image_without_the_extension() {
        for image in [
            "<img src=\"a.png\" id=\"in\">",
            "<img src=\"a.png\" id=\"in\"/>\n",
        ] {
            // Given
            let text = format!("```{{figure-md}}\n{image}\n\nCaption\n```\n");

            // When
            let (nodes, codes) = markdown(&text);

            // Then
            assert_eq!(codes, [], "{image}");
            let (figure, names) = figure(&nodes);
            assert_eq!(names, ["in"]);
            assert_eq!(figure.image.uri, AssetUri::new("a.png"));
            assert_eq!(name(&figure.image), None);
        }
        let (nodes, _) = markdown("<img src=\"a.png\">\n");
        assert!(matches!(nodes[..], [Node::RawHtml { .. }]));
    }

    #[test]
    fn test_every_name_leads_to_the_figure() {
        for (text, own, above) in [
            (
                "```{figure-md} a\n:name: b\n![](a.png)\n\nC\n```\n",
                Some("a"),
                vec!["b"],
            ),
            (
                "```{figure-md}\n:name: b\n![](a.png)\n\nC\n```\n",
                Some("b"),
                vec![],
            ),
            (
                "```{figure-md}\n![](a.png)\n\n(c)=\nC\n```\n",
                None,
                vec!["c"],
            ),
        ] {
            // Given / When
            let (nodes, codes) = markdown(text);

            // Then
            assert_eq!(codes, [], "{text}");
            let (figure, names) = figure(&nodes);
            assert_eq!((name(&figure.image), names), (own, above), "{text}");
        }
    }

    #[test]
    fn test_attributes_of_the_image_and_the_caption_are_read() {
        // Given
        let text = "---\nmyst:\n  enable_extensions: [attrs_inline, attrs_block]\n---\n\
                    ```{figure-md} a\n![](a.png){#in width=9px align=right}\n\n{#cap .c}\nC\n```\n";

        // When
        let (nodes, codes) = markdown(text);

        // Then: a caption has no classes, so these are reported
        assert_eq!(codes, [DiagnosticCode::AttributeUnused]);
        let (figure, mut names) = figure(&nodes);
        names.sort_unstable();
        assert_eq!(names, ["cap", "in"]);
        assert!(figure.image.width.is_some());
        assert_eq!(figure.image.align, Some(ImageAlign::Right));
    }

    #[test]
    fn test_other_content_is_refused_and_shown() {
        for content in [
            "",
            "![A](a.png)",
            "Caption",
            "Text ![A](a.png)\n\nCaption",
            "![A](a.png) text\n\nCaption",
            "![A](a.png)![B](b.png)\n\nCaption",
            "[![A](a.png)](https://example.org)\n\nCaption",
            "![A](a.png)\n\n- list",
            "- list\n\nCaption",
            "![A](a.png)\n\nCaption\n\nMore",
        ] {
            // Given
            let text = format!("```{{figure-md}} a\n{content}\n```\n");

            // When
            let (nodes, codes) = markdown(&text);

            // Then
            assert_eq!(codes, [DiagnosticCode::FigureMdInvalidContent], "{content}");
            let [
                Node::Directive {
                    directive:
                        Directive::Malformed {
                            source, message, ..
                        },
                    ..
                },
            ] = &nodes[..]
            else {
                panic!("{content}: {nodes:?}");
            };
            assert_eq!(message, EXPECTED);
            assert!(source.contains(content), "{source}");
        }
    }

    #[test]
    fn test_it_works_in_restructured_text_with_its_image() {
        // Given
        let text = ".. figure-md:: a\n\n   .. image:: a.png\n\n   Caption\n";

        // When
        let parsed = parse("a.rst", text, &ParseCtx::default());

        // Then
        assert_eq!(parsed.document.diagnostics, []);
        let (figure, _) = figure(&parsed.document.nodes);
        assert_eq!(name(&figure.image), Some("a"));
    }
}
