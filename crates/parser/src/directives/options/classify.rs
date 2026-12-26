//! Reading a directive's option lines as the options it declares, and
//! reporting those it does not take.

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::spec::{OptionSpec, OptionSupport, OptionValue};
use rinx_ast::{Diagnostic, DiagnosticCode, DiagnosticSubject, SourceFormat};

use super::{DirectiveOptions, OptionLine, OptionRead};

/// The option lines `O` takes, each with its option — its value read — and
/// the line it was written on, in the order written.
///
/// A value that does not read is reported and left out. An option written
/// again under the same spelling is reported each further time and still
/// handed over, as is a flag written with a value. Two spellings of one
/// option (`:noindex:` and `:no-index:`) are not a repeat: docutils keys
/// options by spelling, and a page writing both for two Sphinx versions is
/// deliberate. Every other line is reported as unsupported when `O`
/// declares it so, as `directive.unknown-option` otherwise, which includes one
/// that `O` has in another format only.
pub(in crate::directives) fn classify_options<'l, O: DirectiveOptions>(
    option_lines: &'l [OptionLine],
    directive: &str,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Vec<(O, &'l OptionLine)> {
    let mut known = Vec::new();
    let mut unknown = Vec::new();
    let mut written: Vec<&str> = Vec::new();
    for line in option_lines {
        let spec = declared_spec::<O>(&line.name);
        if spec.is_some_and(|spec| !spec.is_taken_in(ctx.format())) {
            unknown.push(line);
            continue;
        }
        if spec.is_some_and(|spec| spec.support == OptionSupport::Supported) {
            if written.contains(&line.name.as_str()) {
                report_duplicate_option(line, directive, diagnostics, ctx);
            } else {
                written.push(&line.name);
            }
        }
        match O::read(line, directive, diagnostics, ctx) {
            OptionRead::Read(option) => {
                if spec.is_some_and(|spec| matches!(spec.value, OptionValue::Flag))
                    && is_misleading_flag_value(&line.value, ctx.format())
                {
                    report_flag_with_value(line, directive, diagnostics, ctx);
                }
                known.push((option, line));
            }
            OptionRead::Refused => {}
            OptionRead::NotTaken => match spec.map(|spec| spec.support) {
                Some(OptionSupport::Unsupported { advice }) => {
                    report_unsupported_option(line, directive, advice, diagnostics, ctx);
                }
                _ => unknown.push(line),
            },
        }
    }
    report_unknown_options(&unknown, directive, diagnostics, ctx);
    known
}

/// Reports an option written again, which docutils refuses; the line is still
/// read, so which one counts stays the directive's to decide.
fn report_duplicate_option(
    line: &OptionLine,
    directive: &str,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::DirectiveDuplicateOption,
        format!("{directive}: :{}: is given more than once", line.name),
        line.span(ctx),
    ));
}

/// Whether `value`, given to a flag, makes the author expect something the
/// flag does not do.
///
/// Docutils refuses any value. `MyST-Parser` ignores it, so that `hidden: true`
/// may be written in a block of YAML; one that says no is still reported,
/// since the flag applies all the same.
fn is_misleading_flag_value(value: &str, format: SourceFormat) -> bool {
    match format {
        SourceFormat::Rst => !value.is_empty(),
        SourceFormat::Markdown => ["false", "no", "off", "n", "0"]
            .iter()
            .any(|no| value.eq_ignore_ascii_case(no)),
    }
}

/// Reports a flag written with a value that promises something else; the flag
/// still applies.
fn report_flag_with_value(
    line: &OptionLine,
    directive: &str,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::DirectiveFlagWithValue,
        format!(
            "{directive}: :{}: takes no value, so '{}' was ignored",
            line.name, line.value
        ),
        line.span(ctx),
    ));
}

/// Reports every option line `directive` does not take, as
/// `directive.unknown-option` — one code whichever directive it is written
/// in, since the mistake is the same.
pub(in crate::directives) fn report_unknown_options(
    unrecognized: &[&OptionLine],
    directive: &str,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    for line in unrecognized {
        diagnostics.push(Diagnostic::at(
            DiagnosticCode::DirectiveUnknownOption,
            format!(
                "Invalid or non-standard Sphinx {directive} option encountered: {}",
                line.raw
            ),
            line.span(ctx),
        ));
    }
}

/// The option `line` is, read with nothing reported — for tests about a
/// table's spellings rather than its diagnostics.
#[cfg(test)]
pub(in crate::directives) fn read_quietly<O: DirectiveOptions>(line: &OptionLine) -> Option<O> {
    match O::read(
        line,
        "test",
        &mut Diagnostics::default(),
        &ParseCtx::with_domain(rinx_ast::Domain::Py),
    ) {
        OptionRead::Read(option) => Some(option),
        OptionRead::Refused | OptionRead::NotTaken => None,
    }
}

/// The option written as `name`, if `O` declares it at all.
fn declared_spec<O: DirectiveOptions>(name: &str) -> Option<&'static OptionSpec<'static>> {
    O::OPTIONS.iter().find(|spec| spec.is_spelled(name))
}

/// Reports an option the reference implementation takes and this build
/// does not, as `directive.unsupported-option` — not as unknown, since the
/// author wrote a valid name — with what to reach for instead, if anything.
fn report_unsupported_option(
    line: &OptionLine,
    directive: &str,
    advice: Option<&str>,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) {
    let refusal = format!(
        "{directive}: option :{}: is not supported by this build and is ignored",
        line.name
    );
    let message = match advice {
        Some(advice) => format!("{refusal}; {advice}"),
        None => refusal,
    };
    diagnostics.push(
        Diagnostic::at(
            DiagnosticCode::DirectiveUnsupportedOption,
            message,
            line.span(ctx),
        )
        .about(DiagnosticSubject::UnsupportedOption {
            directive: directive.to_string(),
            option: line.name.clone(),
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::directives::options::directive_options;
    use crate::directives::rst_block::{option_line, scan_option_lines};
    use crate::directives::spec::OptionValue;
    use rinx_ast::Domain;

    directive_options! {
        /// A group a test directive shares.
        enum SharedOption {
            /// A shared flag.
            Wide => (["wide"], Flag, "Makes it wide."),
        }
    }

    directive_options! {
        /// A test directive's options.
        enum SampleOption {
            /// One with an alias.
            LinkTypes => (["link_types", "link-types"], Text, "Which links."),
            /// One with a choice.
            Align => (["align"], Choice(|| vec!["left", "right"]), "Where it sits."),
            /// One read into a type, under a code of its own.
            Count(usize) => (["count"], TableDataIntegerInvalid, "How many."),
            /// One read into a type, under the shared code.
            Title(crate::directives::option_value::NonEmptyText) => (["title"], "Its title."),
            /// Another, which a written value can fail.
            Ratio(crate::directives::option_value::Percentage) => (["ratio"], "How much."),
            /// One of Markdown.
            Offset(usize) => (["offset"], "How far.", in Markdown),
            _ => (["class"], Classes, "Classes for the output.", "write it on a container"),
            _ => (["name"], Text, "A label for the output.");
            Shared(SharedOption),
        }
    }

    fn lines(raw: &[&str]) -> Vec<String> {
        raw.iter().map(|s| (*s).to_string()).collect()
    }

    /// The option written as `name`, with no value.
    fn named(name: &str) -> Option<SampleOption> {
        read_quietly(&option_line(name, ""))
    }

    #[test]
    fn test_read_takes_every_spelling_and_each_group() {
        // Given / When / Then
        assert_eq!(named("link-types"), Some(SampleOption::LinkTypes));
        assert_eq!(named("link_types"), Some(SampleOption::LinkTypes));
        assert_eq!(
            named("wide"),
            Some(SampleOption::Shared(SharedOption::Wide))
        );
        assert_eq!(named("other"), None);
        assert_eq!(named("class"), None);
    }

    #[test]
    fn test_options_list_the_own_options_first_then_each_group() {
        // Given / When
        let names: Vec<&str> = SampleOption::OPTIONS.iter().map(|spec| spec.name).collect();

        // Then
        assert_eq!(
            names,
            [
                "link_types",
                "align",
                "count",
                "title",
                "ratio",
                "offset",
                "class",
                "name",
                "wide"
            ]
        );
        assert_eq!(SampleOption::OWN[0].name, "link_types");
        assert_eq!(SampleOption::OWN[0].aliases, ["link-types"]);
    }

    #[test]
    fn test_a_typed_row_takes_its_value_kind_from_its_type() {
        // Given / When / Then
        assert!(matches!(SampleOption::OWN[2].value, OptionValue::Integer));
        assert!(matches!(SampleOption::OWN[3].value, OptionValue::Text));
    }

    #[test]
    fn test_classify_options_hands_over_a_typed_value_parsed() {
        // Given
        let lines: Vec<String> = [":count: 3", ":title: Hello"].map(String::from).to_vec();
        let (option_lines, _) = scan_option_lines(&lines);
        let mut diagnostics = Diagnostics::default();

        // When
        let known = classify_options::<SampleOption>(
            &option_lines,
            "sample",
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );

        // Then
        assert!(diagnostics.is_empty());
        let options: Vec<SampleOption> = known.into_iter().map(|(option, _)| option).collect();
        assert_eq!(
            options,
            [
                SampleOption::Count(3),
                SampleOption::Title(crate::directives::option_value::NonEmptyText(
                    "Hello".to_string()
                )),
            ]
        );
    }

    #[test]
    fn test_classify_options_reports_a_bad_value_and_leaves_it_out() {
        // Given — one under the row's own code, one under the shared code,
        // one missing
        let lines: Vec<String> = [":count: many", ":ratio: half", ":title:", ":align: left"]
            .map(String::from)
            .to_vec();
        let (option_lines, _) = scan_option_lines(&lines);
        let mut diagnostics = Diagnostics::default();

        // When
        let known = classify_options::<SampleOption>(
            &option_lines,
            "sample",
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );

        // Then
        assert_eq!(known.len(), 1);
        assert_eq!(known[0].0, SampleOption::Align);
        let codes: Vec<DiagnosticCode> = diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(
            codes,
            [
                DiagnosticCode::TableDataIntegerInvalid,
                DiagnosticCode::DirectiveInvalidOptionValue,
                DiagnosticCode::DirectiveEmptyOptionValue,
            ]
        );
        assert!(
            diagnostics
                .iter()
                .next()
                .is_some_and(|d| d.message.starts_with("sample: :count: "))
        );
    }

    #[test]
    fn test_classify_options_reports_a_repeated_option_and_hands_every_one_over() {
        // Given — `:link_types:` twice, and its alias once, which is no repeat
        let lines: Vec<String> = [":link_types: a", ":link-types: b", ":link_types: c"]
            .map(String::from)
            .to_vec();
        let (option_lines, _) = scan_option_lines(&lines);
        let mut diagnostics = Diagnostics::default();

        // When
        let known = classify_options::<SampleOption>(
            &option_lines,
            "sample",
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );

        // Then
        assert_eq!(known.len(), 3);
        let found: Vec<_> = diagnostics.iter().collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, DiagnosticCode::DirectiveDuplicateOption);
        assert_eq!(found[0].span.map(|span| span.start.line), Some(3));
    }

    #[test]
    fn test_classify_options_reports_a_value_written_on_a_flag_and_keeps_the_flag() {
        // Given
        let lines: Vec<String> = [":wide: yes"].map(String::from).to_vec();
        let (option_lines, _) = scan_option_lines(&lines);
        let mut diagnostics = Diagnostics::default();

        // When
        let known = classify_options::<SampleOption>(
            &option_lines,
            "sample",
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );

        // Then
        assert_eq!(known[0].0, SampleOption::Shared(SharedOption::Wide));
        let found: Vec<_> = diagnostics.iter().collect();
        assert_eq!(found[0].code, DiagnosticCode::DirectiveFlagWithValue);
        assert!(found[0].message.contains("'yes'"), "{}", found[0].message);
    }

    #[test]
    fn test_is_misleading_flag_value_depends_on_the_format() {
        // Given — a value, and whether each format reports it
        let cases = [
            ("", false, false),
            ("true", true, false),
            ("false", true, true),
            ("No", true, true),
        ];

        for (value, in_rst, in_markdown) in cases {
            // When / Then
            let is_reported = |format| is_misleading_flag_value(value, format);
            assert_eq!(is_reported(SourceFormat::Rst), in_rst, "{value}");
            assert_eq!(is_reported(SourceFormat::Markdown), in_markdown, "{value}");
        }
    }

    #[test]
    fn test_read_answers_not_taken_for_a_name_of_no_row() {
        // Given
        let line = option_line("bogus", "");

        // When
        let read = SampleOption::read(
            &line,
            "sample",
            &mut Diagnostics::default(),
            &ParseCtx::with_domain(Domain::Py),
        );

        // Then
        assert_eq!(read, OptionRead::NotTaken);
    }

    #[test]
    fn test_classify_options_keeps_the_known_and_reports_the_rest() {
        // Given
        let lines: Vec<String> = [":align: left", ":bogus: x"].map(String::from).to_vec();
        let (option_lines, _) = scan_option_lines(&lines);
        let mut diagnostics = Diagnostics::default();

        // When
        let known = classify_options::<SampleOption>(
            &option_lines,
            "sample",
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );

        // Then
        assert_eq!(known.len(), 1);
        assert_eq!(known[0].0, SampleOption::Align);
        let codes: Vec<DiagnosticCode> = diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(codes, [DiagnosticCode::DirectiveUnknownOption]);
    }

    #[test]
    fn test_classify_options_takes_an_option_of_markdown_in_that_alone() {
        // Given
        let (options, _) = scan_option_lines(&lines(&[":offset: 2"]));
        let rst = ParseCtx::default();
        let markdown = rst.with_format(SourceFormat::Markdown);

        for (ctx, taken, code) in [
            (rst, None, Some(DiagnosticCode::DirectiveUnknownOption)),
            (markdown, Some(SampleOption::Offset(2)), None),
        ] {
            // When
            let mut diagnostics = Diagnostics::default();
            let known = classify_options::<SampleOption>(&options, "x", &mut diagnostics, &ctx);

            // Then
            assert_eq!(known.into_iter().map(|(option, _)| option).next(), taken);
            let codes = diagnostics.iter().map(|found| found.code);
            assert_eq!(codes.collect::<Vec<_>>(), Vec::from_iter(code));
        }
    }

    #[test]
    fn test_classify_options_reports_an_unsupported_option_with_its_advice() {
        // Given
        let lines: Vec<String> = [":class: wide"].map(String::from).to_vec();
        let (option_lines, _) = scan_option_lines(&lines);
        let mut diagnostics = Diagnostics::default();

        // When
        let known = classify_options::<SampleOption>(
            &option_lines,
            "sample",
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );

        // Then
        assert!(known.is_empty());
        let found: Vec<_> = diagnostics.iter().collect();
        assert_eq!(found[0].code, DiagnosticCode::DirectiveUnsupportedOption);
        assert!(found[0].message.ends_with("; write it on a container"));
    }

    #[test]
    fn test_declared_spec_tells_supported_unsupported_and_undeclared_apart() {
        // Given / When / Then
        assert_eq!(
            declared_spec::<SampleOption>("wide").map(|spec| spec.support),
            Some(OptionSupport::Supported)
        );
        assert_eq!(
            declared_spec::<SampleOption>("class").map(|spec| spec.support),
            Some(OptionSupport::Unsupported {
                advice: Some("write it on a container")
            })
        );
        assert_eq!(
            declared_spec::<SampleOption>("name").map(|spec| spec.support),
            Some(OptionSupport::Unsupported { advice: None })
        );
        assert_eq!(
            declared_spec::<SampleOption>("bogus").map(|spec| spec.support),
            None
        );
    }

    #[test]
    fn test_report_unsupported_option_names_the_option() {
        // Given
        let lines: Vec<String> = vec![":class: wide".to_string()];
        let (option_lines, _) = scan_option_lines(&lines);
        let mut diagnostics = Diagnostics::default();

        // When
        report_unsupported_option(
            &option_lines[0],
            "note",
            Some("write it on a container instead"),
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );

        // Then
        let found: Vec<_> = diagnostics.iter().collect();
        assert_eq!(found[0].code, DiagnosticCode::DirectiveUnsupportedOption);
        assert!(found[0].message.contains(":class:"));
        assert!(
            found[0]
                .message
                .ends_with("; write it on a container instead")
        );
    }

    #[test]
    fn test_report_unknown_options_quotes_the_source_line() {
        // Given
        let body = lines(&[":bogus: value"]);
        let (option_lines, _) = scan_option_lines(&body);
        let unrecognized: Vec<&OptionLine> = option_lines.iter().collect();
        let mut diagnostics = Diagnostics::default();

        // When
        report_unknown_options(
            &unrecognized,
            "list-table",
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics[0].message.contains(
                "Invalid or non-standard Sphinx list-table option encountered: :bogus: value"
            ),
            "{}",
            diagnostics[0].message
        );
    }

    #[test]
    fn test_report_unknown_options_uses_one_code_for_every_directive() {
        // Given
        let body = lines(&[":bogus:"]);
        let (option_lines, _) = scan_option_lines(&body);
        let unrecognized: Vec<&OptionLine> = option_lines.iter().collect();
        let mut diagnostics = Diagnostics::default();

        // When
        report_unknown_options(
            &unrecognized,
            "toctree",
            &mut diagnostics,
            &ParseCtx::with_domain(Domain::Py),
        );

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, DiagnosticCode::DirectiveUnknownOption);
    }
}
