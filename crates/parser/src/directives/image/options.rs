//! The nine options `.. image::` and `.. figure::` share.
//!
//! [`ImageOption`] declares the seven both spell the same way wherever they
//! stand. The other two depend on whether the picture stands alone or inside a
//! substitution definition, so each place has a group of its own:
//! [`BlockOnlyImageOption`] holds `:name:` and the horizontal `:align:`,
//! [`SubstitutionImageAlign`] the vertical `:align:`. Each
//! directive's spec thus offers an editor only what its parser accepts.
//! `.. figure::` layers its own `:figwidth:`/`:figclass:` on top.
//!
//! This is `directives::table_options`' shape, and exists for the same reason:
//! one shared vocabulary across sibling directives, extras per directive, and
//! wording that never offers an author an option their directive lacks.

use rinx_ast::{
    AssetUri, Diagnostic, DiagnosticCode, ImageAlign, ImageLoading, ImageOptions, ImageTarget,
    Length, LengthOrPercentage, Named, TargetName,
};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::option_value::{Classes, NonEmptyText, Percentage};
use crate::directives::options::{
    DirectiveOptions, OptionLine, OptionRead, choice_names, directive_options,
};

/// Which of the two places an image's `:align:` may be written in — the two
/// differ in which values are valid.
///
/// A block-level `.. image::`/`.. figure::` accepts only the three horizontal
/// alignments; an image inside a substitution definition
/// (`.. |name| image:: ...`) stands in a line of text and accepts only the
/// three vertical ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImageContext {
    Standalone,
    Substitution,
}

impl ImageContext {
    /// The alignments valid here.
    const fn alignments(self) -> &'static [ImageAlign] {
        match self {
            Self::Standalone => ImageAlign::HORIZONTAL,
            Self::Substitution => ImageAlign::VERTICAL,
        }
    }

    /// Reads an `:align:` value valid here.
    fn parse_align(self, value: &str) -> Option<ImageAlign> {
        match self {
            Self::Standalone => ImageAlign::parse(value),
            Self::Substitution => ImageAlign::parse_vertical(value),
        }
    }

    const fn other(self) -> Self {
        match self {
            Self::Standalone => Self::Substitution,
            Self::Substitution => Self::Standalone,
        }
    }
}

/// The nine options both image directives accept, before a URI is attached.
///
/// Separate from [`ImageOptions`] itself only because the URI comes from the
/// directive's argument rather than from an option line; [`Self::with_uri`]
/// joins the two.
pub(in crate::directives) struct CommonImageOptions {
    pub alt: Option<String>,
    pub height: Option<Length>,
    pub width: Option<LengthOrPercentage>,
    pub scale: Option<u32>,
    pub align: Option<ImageAlign>,
    pub target: Option<ImageTarget>,
    pub classes: Vec<String>,
    pub name: Option<Named<TargetName>>,
    pub loading: ImageLoading,
}

impl CommonImageOptions {
    pub(in crate::directives) fn empty() -> Self {
        Self {
            alt: None,
            height: None,
            width: None,
            scale: None,
            align: None,
            target: None,
            classes: Vec::new(),
            name: None,
            loading: ImageLoading::default(),
        }
    }

    /// These options together with the URI the directive's argument named.
    pub(in crate::directives) fn with_uri(self, uri: AssetUri) -> ImageOptions {
        ImageOptions {
            uri,
            alt: self.alt,
            title: None,
            height: self.height,
            width: self.width,
            scale: self.scale,
            align: self.align,
            target: self.target,
            classes: self.classes,
            name: self.name,
            loading: self.loading,
            span: None,
        }
    }
}

directive_options! {
    /// The options every image directive takes: docutils' nine but
    /// `:align:` and `:name:`, which depend on where the picture stands.
    pub(in crate::directives) enum ImageOption {
        /// `:alt:`.
        Alt(String) => (["alt"], "Text describing the picture, for readers who cannot see it."),
        /// `:height:`.
        Height(Length) => (["height"], ImageInvalidLength, "The picture's height."),
        /// `:width:`.
        Width(LengthOrPercentage) => (["width"], ImageInvalidLength, "The picture's width, or a percentage of the line."),
        /// `:scale:`.
        Scale(Percentage) => (["scale"], ImageInvalidScale, "The picture's size, as a percentage."),
        /// `:target:`.
        Target(NonEmptyText) => (["target"], "Where clicking the picture leads."),
        /// `:class:`.
        Class(Classes) => (["class"], "Classes for the picture."),
        /// `:loading:`.
        Loading(ImageLoading) => (["loading"], ImageInvalidLoading, "How the page loads the picture."),
    }
}

directive_options! {
    /// What only a block-level picture takes: an `:align:` of the horizontal
    /// three, and a `:name:`, which must be unique while a substitution may
    /// be referenced more than once.
    pub(in crate::directives) enum BlockOnlyImageOption {
        /// `:align:`.
        Align => (["align"], Choice(|| choice_names(ImageAlign::HORIZONTAL, ImageAlign::as_str)), "Where the picture sits."),
        /// `:name:`.
        Name(Named<TargetName>) => (["name"], "A label to reference the picture by."),
    }
}

directive_options! {
    /// The `:align:` of a picture inside a substitution definition, which
    /// takes the vertical three: only there is there a text baseline to align
    /// to.
    pub(in crate::directives) enum SubstitutionImageAlign {
        /// `:align:`.
        Align => (["align"], Choice(|| choice_names(ImageAlign::VERTICAL, ImageAlign::as_str)), "How the picture aligns with the line's text."),
    }
}

directive_options! {
    /// The options a block-level `.. image::` takes: docutils' nine.
    pub(in crate::directives) enum BlockImageOption {
        ;
        Image(ImageOption),
        BlockOnly(BlockOnlyImageOption),
    }
}

directive_options! {
    /// The options an image inside a substitution definition takes:
    /// docutils' nine but `:name:`, `:align:` with the vertical values.
    pub(in crate::directives) enum SubstitutionImageOption {
        ;
        Image(ImageOption),
        Align(SubstitutionImageAlign),
    }
}

/// Records one of the options every image directive takes.
pub(in crate::directives) fn read_image_option(
    option: ImageOption,
    options: &mut CommonImageOptions,
) {
    match option {
        // docutils' `unchanged`, so an empty `:alt:` is a deliberate
        // empty alt attribute — the accessible spelling for a purely
        // decorative image — rather than a mistake to report.
        ImageOption::Alt(alt) => options.alt = Some(alt),
        ImageOption::Height(height) => options.height = Some(height),
        ImageOption::Width(width) => options.width = Some(width),
        ImageOption::Scale(scale) => options.scale = Some(scale.0),
        ImageOption::Target(target) => options.target = Some(ImageTarget::new(&target.0)),
        ImageOption::Class(classes) => options.classes = classes.0,
        ImageOption::Loading(loading) => options.loading = loading,
    }
}

/// Records one of the options only a block-level picture takes.
///
/// `directive` only shapes the diagnostics' wording.
pub(in crate::directives) fn read_block_only_image_option(
    option: BlockOnlyImageOption,
    line: &OptionLine,
    options: &mut CommonImageOptions,
    directive: &str,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    match option {
        BlockOnlyImageOption::Align => {
            let image = ImageSite {
                directive,
                context: ImageContext::Standalone,
            };
            read_image_align(line, options, image, diagnostics, ctx);
        }
        BlockOnlyImageOption::Name(name) => options.name = Some(name),
    }
}

/// Records an image's `:align:`, reporting a value not valid where the
/// picture stands.
///
/// Read here rather than into a typed value, so a value valid only in the
/// other place gets its own explanation.
fn read_image_align(
    line: &OptionLine,
    options: &mut CommonImageOptions,
    image: ImageSite<'_>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    let ImageSite { directive, context } = image;
    match context.parse_align(&line.value) {
        Some(align) => options.align = Some(align),
        None => report_invalid_align(line, directive, context, diagnostics, ctx),
    }
}

/// Which image directive an `:align:` is read for, and where it stands.
#[derive(Clone, Copy)]
struct ImageSite<'a> {
    /// The directive's name, for the diagnostics' wording.
    directive: &'a str,
    /// Whether it stands alone or in a substitution definition.
    context: ImageContext,
}

/// Consumes the options of an image inside a substitution definition out of
/// `option_lines`, returning them together with the lines it did not
/// recognize, in source order, for the caller to report.
///
/// `:name:` is no option there, so an editor is not offered it, but it is
/// reported here with the reason, rather than handed back as unknown.
pub(in crate::directives) fn parse_substitution_image_options<'a>(
    option_lines: &[&'a OptionLine],
    directive: &str,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> (CommonImageOptions, Vec<&'a OptionLine>) {
    let mut options = CommonImageOptions::empty();
    let mut unrecognized = Vec::new();
    let image = ImageSite {
        directive,
        context: ImageContext::Substitution,
    };
    for line in option_lines {
        match SubstitutionImageOption::read(line, directive, diagnostics, ctx) {
            OptionRead::Read(SubstitutionImageOption::Image(option)) => {
                read_image_option(option, &mut options);
            }
            OptionRead::Read(SubstitutionImageOption::Align(SubstitutionImageAlign::Align)) => {
                read_image_align(line, &mut options, image, diagnostics, ctx);
            }
            OptionRead::Refused => {}
            OptionRead::NotTaken if line.name == "name" => {
                report_name_not_allowed(line, directive, diagnostics, ctx);
            }
            OptionRead::NotTaken => unrecognized.push(*line),
        }
    }
    (options, unrecognized)
}

/// Reports an `:align:` value that is not valid in `context`.
///
/// A value valid in the other context gets its own sentence: it is a real
/// docutils value rather than a typo, and listing the three valid ones alone
/// would not explain why it is refused.
fn report_invalid_align(
    line: &OptionLine,
    directive: &str,
    context: ImageContext,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    let valid = choice_names(context.alignments(), ImageAlign::as_str).join(", ");
    let value = &line.value;
    let message = if context.other().parse_align(value).is_none() {
        format!("{directive}: :align: expects one of {valid}, found '{value}'")
    } else {
        let reason = match context {
            ImageContext::Standalone => {
                "aligns an image to the surrounding text baseline, \
                 which is only meaningful inside a substitution definition"
            }
            ImageContext::Substitution => {
                "places an image standing on its own, \
                 which one inside a substitution definition does not"
            }
        };
        format!("{directive}: :align: '{value}' {reason}; expected one of {valid}")
    };
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::ImageInvalidAlign,
        message,
        line.span(ctx),
    ));
}

/// Reports a `:name:` written on an image inside a substitution definition,
/// where docutils refuses it: a substitution may be referenced more than
/// once, but a name must be unique, so the two cannot be reconciled.
fn report_name_not_allowed(
    line: &OptionLine,
    directive: &str,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::SubstitutionImageNameNotAllowed,
        format!(
            "{directive}: :name: cannot be used on an image inside a substitution definition, \
             since a substitution may be referenced more than once but a name must be unique"
        ),
        line.span(ctx),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::directives::options::classify_options;
    use crate::directives::rst_block::scan_option_lines;
    use crate::directives::spec::OptionValue;
    use rinx_ast::Domain;

    const DIRECTIVE: &str = "image";

    /// Scans `body` into option lines and reads them as a block-level
    /// `.. image::` does.
    fn parse(body: &[&str]) -> (CommonImageOptions, Diagnostics) {
        let lines: Vec<String> = body.iter().map(|line| (*line).to_string()).collect();
        let (option_lines, _) = scan_option_lines(&lines);
        let mut diagnostics = Diagnostics::default();
        let ctx = ParseCtx::with_domain(Domain::Py);
        let mut options = CommonImageOptions::empty();
        for (option, line) in
            classify_options::<BlockImageOption>(&option_lines, DIRECTIVE, &mut diagnostics, &ctx)
        {
            match option {
                BlockImageOption::Image(option) => read_image_option(option, &mut options),
                BlockImageOption::BlockOnly(option) => read_block_only_image_option(
                    option,
                    line,
                    &mut options,
                    DIRECTIVE,
                    &mut diagnostics,
                    &ctx,
                ),
            }
        }
        (options, diagnostics)
    }

    /// The words the `:align:` row of `O` offers an editor.
    fn align_choices<O: DirectiveOptions>() -> Vec<&'static str> {
        let align = O::OPTIONS
            .iter()
            .find(|option| option.name == "align")
            .expect("an :align: row");
        let OptionValue::Choice(choices) = align.value else {
            panic!("a choice");
        };
        choices()
    }

    fn codes(diagnostics: &Diagnostics) -> Vec<DiagnosticCode> {
        diagnostics
            .entries()
            .iter()
            .map(|diagnostic| diagnostic.code)
            .collect()
    }

    #[test]
    fn test_parses_an_alt_text() {
        // Given
        let body = [":alt: A red circle"];

        // When
        let (options, diagnostics) = parse(&body);

        // Then
        assert_eq!(options.alt.as_deref(), Some("A red circle"));
        assert!(diagnostics.entries().is_empty());
    }

    #[test]
    fn test_keeps_an_empty_alt_as_a_deliberate_empty_attribute() {
        // Given — the accessible spelling for a decorative image
        let body = [":alt:"];

        // When
        let (options, diagnostics) = parse(&body);

        // Then
        assert_eq!(options.alt.as_deref(), Some(""));
        assert!(diagnostics.entries().is_empty());
    }

    #[test]
    fn test_parses_a_height_and_width() {
        // Given
        let body = [":height: 3cm", ":width: 50%"];

        // When
        let (options, diagnostics) = parse(&body);

        // Then
        assert_eq!(
            options.height.map(|height| height.to_string()),
            Some("3cm".to_string())
        );
        assert_eq!(
            options.width.map(|width| width.to_string()),
            Some("50%".to_string())
        );
        assert!(diagnostics.entries().is_empty());
    }

    #[test]
    fn test_reports_an_invalid_height() {
        // Given
        let body = [":height: 3rem"];

        // When
        let (options, diagnostics) = parse(&body);

        // Then
        assert_eq!(options.height, None);
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::ImageInvalidLength]
        );
    }

    #[test]
    fn test_reports_a_percentage_height() {
        // Given — docutils accepts a percentage for :width: but not :height:
        let body = [":height: 50%"];

        // When
        let (options, diagnostics) = parse(&body);

        // Then
        assert_eq!(options.height, None);
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::ImageInvalidLength]
        );
    }

    #[test]
    fn test_parses_a_scale_with_and_without_a_percent_sign() {
        for raw in [":scale: 50", ":scale: 50%"] {
            // Given / When
            let (options, diagnostics) = parse(&[raw]);

            // Then
            assert_eq!(options.scale, Some(50));
            assert!(diagnostics.entries().is_empty());
        }
    }

    #[test]
    fn test_reports_a_negative_scale() {
        // Given
        let body = [":scale: -50"];

        // When
        let (options, diagnostics) = parse(&body);

        // Then
        assert_eq!(options.scale, None);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::ImageInvalidScale]);
    }

    #[test]
    fn test_reports_a_non_numeric_scale() {
        // Given
        let body = [":scale: half"];

        // When
        let (_, diagnostics) = parse(&body);

        // Then
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::ImageInvalidScale]);
    }

    #[test]
    fn test_parses_every_horizontal_alignment() {
        for align in ImageAlign::HORIZONTAL {
            // Given
            let body = format!(":align: {}", align.as_str());

            // When
            let (options, diagnostics) = parse(&[&body]);

            // Then
            assert_eq!(options.align, Some(*align));
            assert!(diagnostics.entries().is_empty());
        }
    }

    #[test]
    fn test_reports_a_vertical_alignment_with_its_own_explanation() {
        // Given
        let body = [":align: middle"];

        // When
        let (options, diagnostics) = parse(&body);

        // Then
        assert_eq!(options.align, None);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::ImageInvalidAlign]);
        assert!(
            diagnostics.entries()[0]
                .message
                .contains("substitution definition"),
            "expected the substitution-definition explanation, got: {}",
            diagnostics.entries()[0].message
        );
    }

    #[test]
    fn test_reports_an_unknown_alignment_with_the_valid_list() {
        // Given
        let body = [":align: sideways"];

        // When
        let (_, diagnostics) = parse(&body);

        // Then
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::ImageInvalidAlign]);
        assert!(
            diagnostics.entries()[0]
                .message
                .contains("left, center, right")
        );
    }

    #[test]
    fn test_parses_a_url_target() {
        // Given
        let body = [":target: https://example.com/"];

        // When
        let (options, diagnostics) = parse(&body);

        // Then
        assert_eq!(
            options.target,
            Some(ImageTarget::Uri("https://example.com/".to_string()))
        );
        assert!(diagnostics.entries().is_empty());
    }

    #[test]
    fn test_parses_a_reference_target() {
        // Given
        let body = [":target: some label_"];

        // When
        let (options, _) = parse(&body);

        // Then
        assert_eq!(
            options.target,
            Some(ImageTarget::Reference(TargetName::new("some label")))
        );
    }

    #[test]
    fn test_reports_an_empty_target() {
        // Given
        let body = [":target:"];

        // When
        let (options, diagnostics) = parse(&body);

        // Then
        assert_eq!(options.target, None);
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::DirectiveEmptyOptionValue]
        );
    }

    #[test]
    fn test_splits_the_class_option() {
        // Given
        let body = [":class: one two"];

        // When
        let (options, _) = parse(&body);

        // Then
        assert_eq!(options.classes, vec!["one".to_string(), "two".to_string()]);
    }

    #[test]
    fn test_normalizes_the_name_option() {
        // Given
        let body = [":name: My  Logo"];

        // When
        let (options, _) = parse(&body);

        // Then
        assert_eq!(options.name, Some(TargetName::new("my logo").into()));
    }

    #[test]
    fn test_reports_an_empty_name() {
        // Given
        let body = [":name:"];

        // When
        let (options, diagnostics) = parse(&body);

        // Then
        assert_eq!(options.name, None);
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::DirectiveEmptyOptionValue]
        );
    }

    #[test]
    fn test_parses_every_loading_value() {
        for loading in ImageLoading::ALL {
            // Given
            let body = format!(":loading: {}", loading.as_str());

            // When
            let (options, diagnostics) = parse(&[&body]);

            // Then
            assert_eq!(options.loading, *loading);
            assert!(diagnostics.entries().is_empty());
        }
    }

    #[test]
    fn test_reports_an_unknown_loading_value() {
        // Given
        let body = [":loading: eager"];

        // When
        let (options, diagnostics) = parse(&body);

        // Then
        assert_eq!(options.loading, ImageLoading::Link);
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::ImageInvalidLoading]
        );
    }

    #[test]
    fn test_substitution_context_hands_back_options_it_does_not_know() {
        // Given — `.. figure::`'s own two
        let body = [":figwidth: image", ":figclass: framed", ":alt: x"];

        // When
        let (options, leftovers, diagnostics) = parse_in_substitution(&body);

        // Then
        assert_eq!(
            leftovers,
            vec!["figwidth".to_string(), "figclass".to_string()]
        );
        assert_eq!(options.alt.as_deref(), Some("x"));
        assert!(diagnostics.entries().is_empty());
    }

    #[test]
    fn test_a_block_picture_offers_the_horizontal_alignments_only() {
        // When / Then — the values `read_image_align` takes there
        assert_eq!(
            align_choices::<BlockImageOption>(),
            ["left", "center", "right"]
        );
    }

    #[test]
    fn test_a_substitution_picture_offers_the_vertical_alignments_only() {
        // When / Then
        assert_eq!(
            align_choices::<SubstitutionImageOption>(),
            ["top", "middle", "bottom"]
        );
    }

    #[test]
    fn test_image_context_reads_the_alignments_it_lists() {
        for context in [ImageContext::Standalone, ImageContext::Substitution] {
            // Given / When / Then — none of them valid in the other context
            assert_ne!(context.other(), context);
            for align in context.alignments() {
                assert_eq!(context.parse_align(align.as_str()), Some(*align));
                assert_eq!(context.other().parse_align(align.as_str()), None);
            }
        }
    }

    #[test]
    fn test_a_later_option_line_wins() {
        // Given
        let body = [":width: 10px", ":width: 20px"];

        // When
        let (options, _) = parse(&body);

        // Then
        assert_eq!(
            options.width.map(|width| width.to_string()),
            Some("20px".to_string())
        );
    }

    /// Scans `body` into option lines and runs the shared parser over them in
    /// the substitution-definition context.
    fn parse_in_substitution(body: &[&str]) -> (CommonImageOptions, Vec<String>, Diagnostics) {
        let lines: Vec<String> = body.iter().map(|line| (*line).to_string()).collect();
        let (option_lines, _) = scan_option_lines(&lines);
        let refs: Vec<&OptionLine> = option_lines.iter().collect();
        let mut diagnostics = Diagnostics::default();
        let ctx = ParseCtx::with_domain(Domain::Py);
        let (options, unrecognized) =
            parse_substitution_image_options(&refs, DIRECTIVE, &mut diagnostics, &ctx);
        let leftovers = unrecognized
            .iter()
            .map(|line| line.name.clone())
            .collect::<Vec<_>>();
        (options, leftovers, diagnostics)
    }

    #[test]
    fn test_substitution_context_accepts_every_vertical_alignment() {
        for align in ImageAlign::VERTICAL {
            // Given
            let body = format!(":align: {}", align.as_str());

            // When
            let (options, _, diagnostics) = parse_in_substitution(&[&body]);

            // Then
            assert_eq!(options.align, Some(*align));
            assert!(diagnostics.entries().is_empty());
        }
    }

    #[test]
    fn test_substitution_context_refuses_a_horizontal_alignment_saying_why() {
        for align in ImageAlign::HORIZONTAL {
            // Given
            let body = format!(":align: {align}");

            // When
            let (options, _, diagnostics) = parse_in_substitution(&[&body]);

            // Then
            assert_eq!(options.align, None);
            assert_eq!(codes(&diagnostics), [DiagnosticCode::ImageInvalidAlign]);
            let message = &diagnostics.entries()[0].message;
            assert!(message.contains("substitution definition"), "{message}");
            assert!(message.contains("top, middle, bottom"), "{message}");
        }
    }

    #[test]
    fn test_substitution_context_rejects_an_unknown_alignment_listing_the_vertical_three() {
        // Given
        let body = [":align: sideways"];

        // When
        let (_, _, diagnostics) = parse_in_substitution(&body);

        // Then
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::ImageInvalidAlign]);
        assert_eq!(
            diagnostics.entries()[0].message,
            "image: :align: expects one of top, middle, bottom, found 'sideways'"
        );
    }

    #[test]
    fn test_substitution_context_rejects_a_name_option() {
        // Given — with and without a value, which docutils refuses alike
        for line in [":name: My Logo", ":name:"] {
            // When
            let (options, leftovers, diagnostics) = parse_in_substitution(&[line]);

            // Then — reported once, not as an unknown option as well
            assert_eq!(options.name, None);
            assert!(leftovers.is_empty(), "{line}");
            assert_eq!(
                codes(&diagnostics),
                vec![DiagnosticCode::SubstitutionImageNameNotAllowed],
                "{line}"
            );
        }
    }

    #[test]
    fn test_with_uri_attaches_the_argument() {
        // Given
        let (options, _) = parse(&[":alt: A logo"]);
        let uri = AssetUri::new("logo.png");

        // When
        let image = options.with_uri(uri.clone());

        // Then
        assert_eq!(image.uri, uri);
        assert_eq!(image.alt.as_deref(), Some("A logo"));
    }
}
