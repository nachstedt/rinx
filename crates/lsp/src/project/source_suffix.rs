//! Which files are documents by how their names end, and in what they are
//! written: Sphinx's `source_suffix`.

use rinx_ast::SourceFormat;
use rinx_pyconf::{Value, ValueKind};

use super::myst_conf::{MARKDOWN_FILETYPES, MYST_PARSER, NOTEBOOK_SUFFIX};

/// Sphinx's name for reStructuredText, and for what has no name of its own.
const RST_FILETYPE: &str = "restructuredtext";

/// The end of the names of documents in one format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSuffix {
    /// The end, its dot included.
    pub suffix: String,
    /// What a file whose name ends so is written in.
    pub format: SourceFormat,
}

impl SourceSuffix {
    /// The suffix that a document in `format` has under Bazel.
    #[must_use]
    pub fn canonical(format: SourceFormat) -> Self {
        Self {
            suffix: format.suffix().to_string(),
            format,
        }
    }

    /// How the name of a document in `format` that is not found would end: in
    /// the first of `suffixes` for the format, or in the canonical one.
    #[must_use]
    pub fn first_of(suffixes: &[Self], format: SourceFormat) -> &str {
        suffixes
            .iter()
            .find(|suffix| suffix.format == format)
            .map_or(format.suffix(), |suffix| &suffix.suffix)
    }
}

/// The suffixes of a project that sets no `source_suffix`, `reads_markdown`
/// being whether it uses MyST-Parser.
#[must_use]
pub(super) fn default_suffixes(reads_markdown: bool) -> Vec<SourceSuffix> {
    let formats = [SourceFormat::Rst, SourceFormat::Markdown];
    formats
        .into_iter()
        .filter(|format| *format == SourceFormat::Rst || reads_markdown)
        .map(SourceSuffix::canonical)
        .collect()
}

/// The suffixes `value`, a project's `source_suffix`, lists: a string, a list
/// of them, or a dict from a suffix to the name of what it is written in, as
/// Sphinx's `convert_source_suffix` takes it. `None` when it is none of these.
///
/// Those rinx cannot read are left out. What is wrong goes to `report`, with
/// the part it is about.
///
/// `MyST-Parser` adds `.md`, and reads it also where a list leaves open what it is
/// (`merge_source_suffix`).
pub(super) fn read_source_suffixes<'v>(
    value: &'v Value,
    reads_markdown: bool,
    report: &mut impl FnMut(&'v Value, String),
) -> Option<Vec<SourceSuffix>> {
    let entries: Vec<(&Value, Option<&Value>)> = match &value.kind {
        ValueKind::Str(_) => vec![(value, None)],
        ValueKind::List(items) | ValueKind::Tuple(items) => {
            items.iter().map(|item| (item, None)).collect()
        }
        ValueKind::Dict(entries) => entries
            .iter()
            .map(|(suffix, filetype)| (suffix, Some(filetype)))
            .collect(),
        _ => {
            let takes = "`source_suffix` must be a string, a list of strings or a dict";
            report(value, takes.to_string());
            return None;
        }
    };
    let markdown = SourceFormat::Markdown.suffix();
    let mut suffixes = Vec::new();
    let mut names_markdown = false;
    for (key, filetype) in entries {
        let Some(suffix) = key.as_str() else {
            let takes = "a suffix in `source_suffix` must be a string; this entry is left out";
            report(key, takes.to_string());
            continue;
        };
        names_markdown |= suffix == markdown;
        let filetype = match filetype.map(|value| (&value.kind, value)) {
            None | Some((ValueKind::None, _)) => RST_FILETYPE,
            Some((ValueKind::Str(name), _)) => name,
            Some((_, value)) => {
                let takes = "a `source_suffix` value must name a parser";
                report(value, takes.to_string());
                continue;
            }
        };
        match format_of(suffix, filetype, reads_markdown) {
            Ok(format) => suffixes.push(SourceSuffix {
                suffix: suffix.to_string(),
                format,
            }),
            Err(message) => report(key, message),
        }
    }
    if reads_markdown && !names_markdown {
        suffixes.push(SourceSuffix::canonical(SourceFormat::Markdown));
    }
    Some(suffixes)
}

/// What the files that end in `suffix` are written in, `filetype` being
/// Sphinx's name for it, or why they are no documents.
fn format_of(suffix: &str, filetype: &str, reads_markdown: bool) -> Result<SourceFormat, String> {
    let is_rst = filetype == RST_FILETYPE;
    if is_rst && suffix != SourceFormat::Markdown.suffix() {
        return Ok(SourceFormat::Rst);
    }
    if suffix == NOTEBOOK_SUFFIX {
        return Err(format!(
            "rinx reads no notebooks, so `{suffix}` files are not documents"
        ));
    }
    // Sphinx would read `.md` as reStructuredText in a project without a parser
    // for it, which nobody means.
    if !is_rst && !MARKDOWN_FILETYPES.contains(&filetype) {
        return Err(format!(
            "rinx reads reStructuredText and MyST Markdown only, so `{suffix}` files ({filetype}) \
             are not documents"
        ));
    }
    if reads_markdown {
        Ok(SourceFormat::Markdown)
    } else {
        Err(format!(
            "`{suffix}` files are not documents, since rinx does not see `{MYST_PARSER}`, which \
             reads Markdown, in `extensions`"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_pyconf::{BoundValue, read_module};

    /// The suffixes of `source_suffix = {text}`, a Markdown one marked by
    /// `=md`, and what is reported, each behind the column it starts at.
    fn read(text: &str, reads_markdown: bool) -> (Option<Vec<String>>, Vec<String>) {
        let module = read_module(&format!("s = {text}\n"));
        let BoundValue::Literal(value) = &module.binding("s").expect("a binding").value else {
            panic!("no literal: {text}");
        };
        let mut reports = Vec::new();
        let suffixes = read_source_suffixes(value, reads_markdown, &mut |at, message| {
            reports.push(format!("{} {message}", at.span.start.column));
        });
        (suffixes.map(|it| marked(&it)), reports)
    }

    /// Each of `suffixes`, a Markdown one marked by `=md`.
    fn marked(suffixes: &[SourceSuffix]) -> Vec<String> {
        let mark = |it: &SourceSuffix| match it.format {
            SourceFormat::Rst => it.suffix.clone(),
            SourceFormat::Markdown => format!("{}=md", it.suffix),
        };
        suffixes.iter().map(mark).collect()
    }

    #[test]
    fn test_every_form_gives_each_suffix_its_format() {
        // Given
        let cases: [(&str, &[&str]); 11] = [
            ("'.txt'", &[".txt", ".md=md"]),
            ("'.md'", &[".md=md"]),
            ("['.rst', '.md']", &[".rst", ".md=md"]),
            ("('.txt', '.rst')", &[".txt", ".rst", ".md=md"]),
            ("{'.rst': 'restructuredtext'}", &[".rst", ".md=md"]),
            ("{'.md': 'markdown'}", &[".md=md"]),
            ("{'.md': 'restructuredtext'}", &[".md=md"]),
            ("{'.md': None, '.x': None}", &[".md=md", ".x"]),
            (
                "{'.txt': 'markdown', '.a': 'md', '.b': 'myst'}",
                &[".txt=md", ".a=md", ".b=md", ".md=md"],
            ),
            ("[]", &[".md=md"]),
            ("{}", &[".md=md"]),
        ];

        for (text, expected) in cases {
            // When
            let (suffixes, reports) = read(text, true);

            // Then
            assert_eq!(suffixes.expect("suffixes"), expected, "{text}");
            assert_eq!(reports, Vec::<String>::new(), "{text}");
        }
    }

    #[test]
    fn test_markdown_is_no_document_without_myst_parser() {
        // Given
        let cases = ["['.rst', '.md']", "{'.rst': None, '.md': 'markdown'}"];

        for text in cases {
            // When
            let (suffixes, reports) = read(text, false);

            // Then
            assert_eq!(suffixes.expect("suffixes"), [".rst"], "{text}");
            assert_eq!(reports.len(), 1);
            assert!(reports[0].contains("`.md` files are not documents, since"));
        }
    }

    #[test]
    fn test_what_rinx_cannot_read_is_reported_and_left_out() {
        // Given
        let text = "{'.md': 'xml', '.ipynb': 'myst-nb', 1: None, '.x': 2, '.rst': None}";

        // When
        let (suffixes, reports) = read(text, true);
        let (none, wrong) = read("3", true);

        // Then
        assert_eq!(suffixes.expect("suffixes"), [".rst"]);
        let starts = [
            "6 rinx reads reStructuredText and MyST Markdown only, so `.md` files (xml)",
            "20 rinx reads no notebooks, so `.ipynb` files",
            "41 a suffix in `source_suffix` must be a string",
            "56 a `source_suffix` value must name a parser",
        ];
        assert_eq!(reports.len(), starts.len(), "{reports:?}");
        for (report, start) in reports.iter().zip(starts) {
            assert!(report.starts_with(start), "{report}");
        }
        assert_eq!((none, wrong.len()), (None, 1));
    }

    #[test]
    fn test_default_suffixes_have_markdown_where_it_is_read() {
        // Given / When / Then
        assert_eq!(marked(&default_suffixes(false)), [".rst"]);
        assert_eq!(marked(&default_suffixes(true)), [".rst", ".md=md"]);
    }

    #[test]
    fn test_first_of_is_the_canonical_suffix_without_one() {
        // Given
        let suffixes = ["'.txt'", "'.rst'"].map(|text| {
            let (suffixes, _) = read(text, false);
            suffixes.expect("suffixes").concat()
        });
        let suffixes = suffixes.map(|suffix| SourceSuffix {
            suffix,
            format: SourceFormat::Rst,
        });

        // When / Then
        let first = |format| SourceSuffix::first_of(&suffixes, format);
        assert_eq!(first(SourceFormat::Rst), ".txt");
        assert_eq!(first(SourceFormat::Markdown), ".md");
    }
}
