//! The picture a diagram directive puts on the page.
//!
//! Shared by every diagram this build renders — the six spellings of a written
//! `PlantUML` diagram and the generated flowchart — because a diagram's *markup*
//! has nothing to do with where its text came from. An author looking at two
//! pictures should not be able to tell which one was generated, and a page
//! already styled for one should need no new rule for the other.
//!
//! What reaches the page is an `<img>` pointing into the site's `_images/`
//! directory, named by the hash of the `PlantUML` text the build compiled. This
//! renderer never opens that file and never runs `PlantUML`: the picture is
//! produced by a build action, and the only thing agreed between the two is the
//! hash — which is why the text is hashed exactly once, here in the render, and
//! handed back for the same process to write.
//!
//! The language server's preview compiles nothing, so under
//! [`DiagramPictures::Source`] the picture's place holds the `PlantUML` text
//! instead, for the webview to draw, and a diagram that could not be drawn
//! shows why there ([`render_diagram_failure`]).

use std::fmt::Write as _;

use rinx_ast::{HashedContent, ImageAlign, InlineNode, LengthOrPercentage};

use crate::{DiagramPictures, RenderCtx};

use crate::asset_href::{AssetDir, relative_asset_href};
use crate::inline::render_inlines;

/// The alt text every diagram gets.
///
/// Deliberately generic: the alt text of a diagram whose content is generated
/// cannot describe the picture, and a `:caption:` — which authors write in
/// prose — is rendered as visible text below it, where a screen reader reaches
/// it anyway.
const DIAGRAM_ALT: &str = "PlantUML Diagram";

/// The caption under a diagram.
#[derive(Debug, Clone, Copy)]
pub(super) enum DiagramCaption<'a> {
    /// A generated diagram's: text, as sphinx-needs shows it.
    Text(&'a str),
    /// A written diagram's: inline markup.
    Inline(&'a [InlineNode]),
}

/// One compiled diagram and the options deciding how it sits on the page.
///
/// Borrowed rather than owned because every field already lives on the node the
/// caller holds; this type exists to say which of a directive's options the
/// *picture* is made of, not to carry them anywhere.
pub(super) struct DiagramFigure<'a> {
    /// The `PlantUML` text whose hash names the compiled SVG.
    pub content: &'a HashedContent,
    /// `:class:` — extra class names on the wrapper.
    pub classes: &'a [String],
    /// `:align:` — horizontal placement.
    pub align: Option<ImageAlign>,
    /// `:width:`, with any `:scale:` already applied by the node.
    pub width: Option<LengthOrPercentage>,
    /// `:caption:` — shown under the picture.
    pub caption: Option<DiagramCaption<'a>>,
    /// `:name:` — becomes the wrapper's `id`, so a `:ref:` lands on it.
    pub id: Option<&'a str>,
    /// `:debug:` — also show the `PlantUML` that was compiled.
    pub debug: bool,
}

/// Records this diagram's source for the build to compile, once per picture.
///
/// Two identical diagrams on one page share one compiled SVG, because the hash
/// is the filename — so they need one source file too.
pub(super) fn record_diagram_source(ctx: &mut RenderCtx, content: &HashedContent) {
    if !ctx
        .diagram_sources
        .iter()
        .any(|seen| seen.hash() == content.hash())
    {
        ctx.diagram_sources.push(content.clone());
    }
}

/// Renders one diagram as it appears on the page.
///
/// The markup for an option-free diagram is exactly what this build has always
/// produced, because the overwhelming majority of diagrams carry no options and
/// a changed wrapper would invalidate every cached page for nothing.
pub(super) fn render_diagram_figure(
    html: &mut String,
    figure: &DiagramFigure<'_>,
    ctx: &mut RenderCtx<'_>,
) {
    let classes = wrapper_classes(figure);
    let classes = html_escape::encode_double_quoted_attribute(&classes);

    let _ = write!(html, "<div class=\"{classes}\"");
    if let Some(id) = figure.id {
        let id_attr = html_escape::encode_double_quoted_attribute(id);
        let _ = write!(html, " id=\"{id_attr}\"");
    }
    let _ = writeln!(html, ">");

    match ctx.diagram_pictures {
        DiagramPictures::Compiled => {
            let src = diagram_src(figure.content, ctx);
            let src = html_escape::encode_double_quoted_attribute(&src);
            let _ = write!(html, "  <img src=\"{src}\" alt=\"{DIAGRAM_ALT}\"");
            write_width_style(html, figure);
            let _ = writeln!(html, " />");
        }
        DiagramPictures::Source => render_drawable_source(html, figure),
    }

    if let Some(caption) = figure.caption {
        html.push_str("  <p class=\"caption\">");
        match caption {
            DiagramCaption::Text(text) => html.push_str(&html_escape::encode_text(text)),
            DiagramCaption::Inline(inlines) => render_inlines(html, inlines, ctx),
        }
        let _ = writeln!(html, "</p>");
    }

    let _ = writeln!(html, "</div>");

    if figure.debug {
        render_debug_source(html, figure.content);
    }
}

/// The `style` giving the picture its `:width:`, if one was written.
fn write_width_style(html: &mut String, figure: &DiagramFigure<'_>) {
    if let Some(width) = &figure.width {
        let style = format!("width: {}", width.css());
        let style = html_escape::encode_double_quoted_attribute(&style);
        let _ = write!(html, " style=\"{style}\"");
    }
}

/// The diagram's text where its picture would be, marked for a reader that
/// draws `PlantUML` itself — the preview's webview, which replaces it with
/// the picture and carries its `style` over. Any other reader sees the text.
fn render_drawable_source(html: &mut String, figure: &DiagramFigure<'_>) {
    let source = html_escape::encode_text(figure.content.body());
    let _ = write!(html, "  <pre class=\"plantuml-source\" data-rinx-plantuml");
    write_width_style(html, figure);
    let _ = writeln!(html, "><code>{source}</code></pre>");
}

/// Shows why a diagram could not be drawn, where its picture would be — under
/// [`DiagramPictures::Source`] only: the build's page shows nothing, its
/// warning already in the log, while the preview is where the author looks.
/// `source` is what the author wrote, when the diagram has a template to
/// quote.
pub(super) fn render_diagram_failure(
    html: &mut String,
    ctx: &RenderCtx<'_>,
    message: &str,
    source: Option<&str>,
) {
    if ctx.diagram_pictures == DiagramPictures::Source {
        super::directive_error::render_error_block(html, message, source);
    }
}

/// The `src` a compiled SVG is served from, relative to the page.
///
/// The hash names the file, so two documents drawing the same diagram share one
/// compiled picture and a diagram that did not change keeps its filename across
/// builds — which is what lets Bazel skip recompiling it.
fn diagram_src(content: &HashedContent, ctx: &RenderCtx<'_>) -> String {
    relative_asset_href(
        AssetDir::Images,
        std::path::Path::new(&format!("{}.svg", content.hash())),
        ctx.doc_path,
    )
}

/// The classes on the wrapper: the diagram's own marker, its `:align:` and
/// whatever `:class:` added.
fn wrapper_classes(figure: &DiagramFigure<'_>) -> String {
    let mut classes = vec!["plantuml-diagram".to_string()];
    classes.extend(figure.align.map(ImageAlign::css_class));
    classes.extend(figure.classes.iter().cloned());
    classes.join(" ")
}

/// Renders the `:debug:` block: the `PlantUML` text that was actually compiled.
///
/// Shown *after* the picture rather than instead of it, because the option
/// exists to explain a diagram that came out wrong — an author needs to see both
/// the result and the source that produced it. It earns its place more on a
/// flowchart than on a written diagram: that text exists nowhere else.
fn render_debug_source(html: &mut String, content: &HashedContent) {
    let source = html_escape::encode_text(content.body());
    let _ = writeln!(
        html,
        "<pre class=\"plantuml-debug\"><code>{source}</code></pre>"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_diagram_with_no_options_keeps_the_markup_this_build_has_always_emitted() {
        // Given
        let content = HashedContent::new("@startuml\nA -> B\n@enduml".to_string());
        let figure = DiagramFigure {
            content: &content,
            classes: &[],
            align: None,
            width: None,
            caption: None,
            id: None,
            debug: false,
        };

        // When
        let classes = wrapper_classes(&figure);

        // Then
        assert_eq!(classes, "plantuml-diagram");
    }

    #[test]
    fn test_the_wrapper_carries_the_alignment_and_the_authors_own_classes() {
        // Given
        let content = HashedContent::new("@startuml\nA -> B\n@enduml".to_string());
        let classes = vec!["wide".to_string(), "framed".to_string()];
        let figure = DiagramFigure {
            content: &content,
            classes: &classes,
            align: Some(ImageAlign::Center),
            width: None,
            caption: None,
            id: None,
            debug: false,
        };

        // When
        let classes = wrapper_classes(&figure);

        // Then
        assert_eq!(classes, "plantuml-diagram align-center wide framed");
    }

    #[test]
    fn test_write_width_style_takes_a_number_alone_for_pixels() {
        // Given
        let content = HashedContent::new("@startuml\nA -> B\n@enduml".to_string());
        let figure = |width: Option<&str>| DiagramFigure {
            content: &content,
            classes: &[],
            align: None,
            width: width.map(|width| LengthOrPercentage::new(width).expect("a valid length")),
            caption: None,
            id: None,
            debug: false,
        };
        let cases = [
            (None, ""),
            (Some("300"), " style=\"width: 300px\""),
            (Some("50%"), " style=\"width: 50%\""),
        ];

        for (width, expected) in cases {
            // When
            let mut html = String::new();
            write_width_style(&mut html, &figure(width));

            // Then
            assert_eq!(html, expected);
        }
    }

    #[test]
    fn test_the_debug_block_shows_the_text_that_was_compiled() {
        // Given
        let content = HashedContent::new("@startuml\nA -> B\n@enduml".to_string());
        let mut html = String::new();

        // When
        render_debug_source(&mut html, &content);

        // Then
        assert!(html.contains("plantuml-debug"), "{html}");
        assert!(html.contains("A -&gt; B"), "{html}");
    }
}
