use rinx_ast::{Diagnostic, DiagnosticCode, Domain, ImageAlign};

use super::*;
use crate::directives::options::{DirectiveOptions, OptionRead};

/// Distinct codes per failure, so each test can tell which one fired.
const CODES: ChartCodes = ChartCodes {
    invalid_color: DiagnosticCode::EntityBarInvalidColor,
    invalid_align: DiagnosticCode::EntityBarInvalidAlign,
    invalid_scale: DiagnosticCode::EntityBarInvalidScale,
    invalid_width: DiagnosticCode::EntityBarInvalidWidth,
    unusable_scale: DiagnosticCode::EntityBarUnusableScale,
};

const OWNER: ChartOwner<'static> = ChartOwner {
    directive: "needbar",
    codes: CODES,
};

fn option(name: &str, value: &str) -> OptionLine {
    crate::directives::rst_block::option_line(name, value)
}

/// Runs `read` against a fresh collector, returning its result and what it
/// reported.
fn run<T>(read: impl FnOnce(&mut Diagnostics, &ParseCtx<'_>) -> T) -> (T, Vec<Diagnostic>) {
    let ctx = ParseCtx::with_domain(Domain::Py);
    let mut diagnostics = Diagnostics::default();
    let result = read(&mut diagnostics, &ctx);
    (result, diagnostics.iter().cloned().collect())
}

#[test]
fn test_a_figure_option_is_read_into_its_value() {
    // Given
    let line = option("align", "center");

    // When
    let (read, reported) =
        run(|d, ctx| read_figure_option(&ChartFigureOption::Align, &line, OWNER, d, ctx));

    // Then
    assert_eq!(read, Some(FigureOption::Align(ImageAlign::Center)));
    assert!(reported.is_empty());
}

#[test]
fn test_classes_are_handed_over_as_read() {
    // Given
    let line = option("class", "Wide  framed");

    // When
    let (read, _) = run(
        |d, ctx| match ChartFigureOption::read(&line, "needbar", d, ctx) {
            OptionRead::Read(option) => read_figure_option(&option, &line, OWNER, d, ctx),
            _ => None,
        },
    );

    // Then
    let classes = ["wide", "framed"].map(str::to_string).to_vec();
    assert_eq!(read, Some(FigureOption::Classes(classes)));
}

#[test]
fn test_a_bad_figure_value_is_reported_under_the_callers_code() {
    // Given
    let line = option("scale", "big");

    // When
    let (read, reported) =
        run(|d, ctx| read_figure_option(&ChartFigureOption::Scale, &line, OWNER, d, ctx));

    // Then
    assert_eq!(read, None);
    assert_eq!(reported[0].code, DiagnosticCode::EntityBarInvalidScale);
    assert!(reported[0].message.starts_with("needbar: :scale:"));
}

#[test]
fn test_an_empty_name_is_reported_rather_than_registered() {
    // Given
    let line = option("name", "");

    // When
    let (read, reported) =
        run(|d, ctx| read_figure_option(&ChartFigureOption::Name, &line, OWNER, d, ctx));

    // Then
    assert_eq!(read, None);
    assert_eq!(reported[0].code, DiagnosticCode::DirectiveEmptyOptionValue);
}

#[test]
fn test_a_bad_colour_is_dropped_and_the_rest_kept() {
    // Given
    let line = option("colors", "red, mauve, #00f");

    // When
    let (colors, reported) = run(|d, ctx| read_colors(&line, OWNER, d, ctx));

    // Then
    assert_eq!(colors.len(), 2);
    assert_eq!(reported.len(), 1);
    assert_eq!(reported[0].code, DiagnosticCode::EntityBarInvalidColor);
    assert!(
        reported[0].message.contains("'mauve'"),
        "{}",
        reported[0].message
    );
}

#[test]
fn test_an_unusable_scale_is_reported_under_the_callers_code() {
    // Given
    let lines = [option("scale", "50")];

    // When
    let ((), reported) = run(|d, ctx| report_unusable_scale(&lines, OWNER, d, ctx));

    // Then
    assert_eq!(reported[0].code, DiagnosticCode::EntityBarUnusableScale);
}

#[test]
fn test_align_offers_only_the_values_it_reads() {
    // Given
    let spec = <ChartFigureOption as crate::directives::options::DirectiveOptions>::OWN
        .iter()
        .find(|option| option.name == "align")
        .expect("an :align: row");
    let crate::directives::spec::OptionValue::Choice(choices) = spec.value else {
        panic!("a choice");
    };

    // When
    let offered = choices();

    // Then — a chart is a block, which docutils aligns horizontally only
    assert_eq!(offered, ["left", "center", "right"]);
    for value in offered {
        let line = option("align", value);
        let (read, _) =
            run(|d, ctx| read_figure_option(&ChartFigureOption::Align, &line, OWNER, d, ctx));
        assert!(read.is_some(), "{value}");
    }
}
