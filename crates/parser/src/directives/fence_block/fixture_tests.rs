//! MyST-Parser's own tests of option blocks and of what a fence is split into
//! (`tests/myst/README.md` says where they are from).

use rinx_ast::{DiagnosticCode, Domain};
use rinx_markdown::{BlockKind, Options, parse};

use super::marker::read_fence_marker;
use super::reader::FenceBlock;
use super::yaml::{YamlLine, YamlOption, read_options};
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::spec::directive_spec;

/// The title, `content` and `expected` of each case of `file`: YAML, of which
/// this reads just what these files hold.
fn yaml_cases(file: &str) -> Vec<(&str, String, String)> {
    let mut cases = Vec::new();
    let mut lines = file.lines().peekable();
    while let Some(title) = lines.next() {
        let mut texts = [String::new(), String::new()];
        for text in &mut texts {
            let header = lines.next().expect("a key");
            while let Some(line) = lines.next_if(|line| line.is_empty() || line.starts_with("    "))
            {
                text.push_str(line.strip_prefix("    ").unwrap_or(line));
                text.push('\n');
            }
            let kept = text.trim_end_matches('\n').len();
            text.truncate(if header.ends_with('-') {
                kept
            } else {
                kept + 1
            });
        }
        let [content, expected] = texts;
        cases.push((title, content, expected));
    }
    cases
}

/// The lines of `text` as those of an option block.
fn yaml_lines(text: &str) -> Vec<YamlLine<'_>> {
    text.split('\n')
        .enumerate()
        .map(|(line_index, text)| YamlLine {
            text,
            line_index,
            column: 0,
        })
        .collect()
}

/// What `option_parsing.yaml` expects of a case.
#[derive(serde::Deserialize)]
struct Expected {
    dict: Vec<(String, String)>,
    comments: bool,
}

#[test]
fn test_option_blocks_hold_what_myst_parser_finds_in_them() {
    let cases = yaml_cases(include_str!("../../../tests/myst/option_parsing.yaml"));
    assert_eq!(cases.len(), 6);
    for (title, content, expected) in cases {
        // Given
        let expected: Expected = serde_json::from_str(&expected).expect("JSON");

        // When
        let read = read_options(&yaml_lines(&content)).expect(title);

        // Then — but for the line ending of a block's last line, which
        // `scan_block_scalar` leaves out
        let text = |option: &YamlOption| {
            let lines: Vec<_> = option.value.iter().map(|line| line.text.as_str()).collect();
            lines.join("\n").trim_end_matches('\n').to_string()
        };
        let options = read.options.iter();
        let options: Vec<_> = options
            .map(|option| (option.key.clone(), text(option)))
            .collect();
        let in_reference = expected.dict.into_iter();
        let in_reference: Vec<_> = in_reference
            .map(|(key, value)| (key, value.trim_end_matches('\n').to_string()))
            .collect();
        assert_eq!(options, in_reference, "{title}");
        assert_eq!(!read.comments.is_empty(), expected.comments, "{title}");
    }
}

#[test]
fn test_option_blocks_are_refused_as_myst_parser_refuses_them() {
    let cases = yaml_cases(include_str!(
        "../../../tests/myst/option_parsing_errors.yaml"
    ));
    assert_eq!(cases.len(), 5);
    for (title, content, expected) in cases {
        // When
        let error = read_options(&yaml_lines(&content)).expect_err(title);

        // Then — what is wrong comes last, with its place below it
        let mut last = expected.trim_end().lines().rev();
        let place = format!("at line {}, column {}", error.line_index, error.column);
        assert_eq!(last.next(), Some(place.as_str()), "{title}");
        assert_eq!(last.next(), Some(error.problem.as_str()), "{title}");
    }
}

/// The first name between quotes in `item`, however YAML doubles or escapes
/// them.
fn quoted(item: &str) -> Option<String> {
    let (_, after) = item
        .split_once("key: ")
        .or_else(|| item.split_once("for "))?;
    let name = after.trim_start_matches(['\\', '\'']);
    name.split(['\\', '\'']).next().map(str::to_string)
}

/// What a fence is split into, as `directive_parsing.txt` writes it: the
/// arguments, the content, the keys of the options and the number of warnings.
#[derive(Debug, Default, PartialEq, Eq)]
struct Split {
    arguments: Vec<String>,
    body: Vec<String>,
    options: Vec<String>,
    warnings: usize,
}

impl Split {
    /// Reads the YAML `expected`, or the error in its place.
    fn expected(expected: &str) -> Self {
        let mut split = Self::default();
        let mut section = "";
        for line in expected.lines() {
            if let Some((key, _)) = line
                .split_once(':')
                .filter(|_| line.starts_with(|c: char| c.is_lowercase()))
            {
                section = key;
                split.warnings += usize::from(key == "error");
                continue;
            }
            let item = line.strip_prefix("- ").map(|item| item.trim_matches('\''));
            match (section, item) {
                ("arguments", Some(item)) => split.arguments.push(item.to_string()),
                ("body", Some(item)) => split.body.push(item.to_string()),
                // Not recommending something is no business of a build.
                ("warnings", Some(item)) if item.contains("Splitting content across") => {}
                // The options are kept until they are interpreted.
                ("warnings", Some(item)) if item.contains("option key") => {
                    split.options.extend(quoted(item));
                }
                ("warnings", Some(item)) if item.contains("option value") => {
                    split.options.extend(quoted(item));
                }
                ("warnings", Some(_)) => split.warnings += 1,
                ("options", None) => {
                    let key = line
                        .trim_start()
                        .split_once(':')
                        .filter(|_| !line.starts_with("  -"));
                    split.options.extend(key.map(|(key, _)| key.to_string()));
                }
                _ => {}
            }
        }
        split
    }

    /// What rinx splits the fence `text` into.
    fn of(text: &str) -> Self {
        let document = parse(text, &Options::myst(1));
        let BlockKind::Fence(fence) = &document.blocks[0].kind else {
            panic!("a fence: {document:?}");
        };
        let marker = read_fence_marker(&fence.info).expect("a directive");
        let spec = directive_spec(marker.name, Domain::Py);
        let mut diagnostics = Diagnostics::default();
        let ctx = ParseCtx::default();
        let invocation = FenceBlock::split(fence, marker, None, spec).invoke(
            marker.name,
            spec,
            &mut diagnostics,
            &ctx,
        );
        // An option between lines of the content is a blank line there, and
        // several of these read as one.
        let mut body = invocation.content().lines;
        body.dedup_by(|line, above| line.is_empty() && above.is_empty());
        let argument = invocation.argument(0);
        let mut options: Vec<_> = invocation
            .options
            .iter()
            .map(|line| line.name.clone())
            .collect();
        options.sort_unstable();
        Self {
            arguments: (!argument.is_empty())
                .then(|| argument.to_string())
                .into_iter()
                .collect(),
            body,
            options,
            // Missing content is `run`'s to report, not the split's.
            warnings: diagnostics
                .iter()
                .filter(|found| found.code != DiagnosticCode::DirectiveMissingContent)
                .count(),
        }
    }
}

#[test]
fn test_fences_are_split_as_myst_parser_splits_them() {
    let file = include_str!("../../../tests/myst/directive_parsing.txt");
    let parts: Vec<_> = file.trim_end().split("\n.\n").collect();
    let (cases, _) = parts.as_chunks::<3>();
    assert_eq!(cases.len(), 19);
    for [title, text, expected] in cases {
        // Given
        let expected = Split::expected(expected.trim_end_matches("\n."));

        // When
        let split = Split::of(text);

        // Then
        assert_eq!(split, expected, "{title}");
    }
}
