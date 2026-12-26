//! What `:parser:` names.

use rinx_ast::SourceFormat;

use crate::context::ParseCtx;
use crate::directives::option_value::OptionValueType;
use crate::directives::options::OptionLine;
use crate::directives::spec::OptionValue;

/// The names docutils' `get_parser_class` finds a parser of a format by, in
/// lower case: its aliases, and the modules of the parsers themselves.
///
/// Every parser of Markdown there is `MyST` Markdown here. docutils' `markdown`
/// and `commonmark` take whichever package is installed.
const PARSERS: &[(&str, SourceFormat)] = &[
    ("rst", SourceFormat::Rst),
    ("myst", SourceFormat::Markdown),
    ("restructuredtext", SourceFormat::Rst),
    ("rest", SourceFormat::Rst),
    ("restx", SourceFormat::Rst),
    ("rtxt", SourceFormat::Rst),
    ("docutils.parsers.rst", SourceFormat::Rst),
    ("markdown", SourceFormat::Markdown),
    ("commonmark", SourceFormat::Markdown),
    ("recommonmark", SourceFormat::Markdown),
    (
        "docutils.parsers.commonmark_wrapper",
        SourceFormat::Markdown,
    ),
    (
        "docutils.parsers.recommonmark_wrapper",
        SourceFormat::Markdown,
    ),
    ("myst_parser.docutils_", SourceFormat::Markdown),
    ("myst_parser.sphinx_", SourceFormat::Markdown),
];

/// The format of the parser an include names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ParserName(pub(super) SourceFormat);

impl OptionValueType for ParserName {
    const VALUE: OptionValue<'static> = OptionValue::Choice(|| vec!["rst", "myst"]);

    fn read(line: &OptionLine, _ctx: &ParseCtx<'_>) -> Result<Self, String> {
        let written = line.value.trim();
        PARSERS
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(written))
            .map(|&(_, format)| Self(format))
            .ok_or_else(|| {
                format!(
                    "'{written}' names no parser of this build, so the option was ignored; \
                     'rst' reads reStructuredText, 'myst' reads MyST Markdown"
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::directives::rst_block::option_line;

    /// What the option with the value `value` is read as.
    fn read(value: &str) -> Result<ParserName, String> {
        ParserName::read(&option_line("parser", value), &ParseCtx::default())
    }

    #[test]
    fn test_read_knows_the_names_of_docutils_in_any_case() {
        // Given
        let cases = [
            ("rst", SourceFormat::Rst),
            ("reStructuredText", SourceFormat::Rst),
            ("docutils.parsers.rst", SourceFormat::Rst),
            ("myst", SourceFormat::Markdown),
            ("Markdown", SourceFormat::Markdown),
            ("myst_parser.sphinx_", SourceFormat::Markdown),
            (" myst_parser.docutils_ ", SourceFormat::Markdown),
        ];

        for (name, format) in cases {
            // When / Then
            assert_eq!(read(name), Ok(ParserName(format)), "{name}");
        }
    }

    #[test]
    fn test_read_refuses_any_other_parser_and_says_which_there_are() {
        for name in ["xml", "null", "myst_parser", "nonsense"] {
            // Given / When
            let problem = read(name).expect_err(name);

            // Then
            assert!(problem.contains(&format!("'{name}'")), "{problem}");
            assert!(problem.contains("'rst'") && problem.contains("'myst'"));
        }
    }
}
