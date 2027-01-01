//! A warning a build phase prints, as data: the line on the terminal and the
//! sidecar the site's `warnings` report is merged from are written from the
//! same value, so the two cannot differ.
//!
//! The sidecar is a file of its own because its lines and columns move with
//! every edit above them. Only `merge_warnings` reads it; no action whose
//! result is worth caching may have it as an input
//! (`docs/decisions/056-warnings-report.md`).

use anyhow::{Context, Result};
use rinx_ast::DiagnosticCode;
use serde::{Deserialize, Serialize};
use std::fmt::{self, Write as _};
use std::fs;

use super::artifact_json::read_artifact;
use super::cli_args::flag_value_opt;

/// A place in a file, as far as it is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(super) struct WarningPosition {
    pub line: usize,
    /// `None` for a file that is read by lines, such as an inventory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
}

/// The file a reader has to open, and where in it.
///
/// Ordered by file first and then by position, lines as numbers: the order of
/// the report.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(super) struct WarningLocation {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<WarningPosition>,
    /// The document that included `path`, when it is a fragment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub included_from: Option<String>,
}

impl WarningLocation {
    /// The whole of a file.
    pub(super) fn file(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            position: None,
            included_from: None,
        }
    }
}

impl fmt::Display for WarningLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.path)?;
        if let Some(WarningPosition { line, column }) = self.position {
            write!(f, ":{line}")?;
            if let Some(column) = column {
                write!(f, ":{column}")?;
            }
        }
        if let Some(document) = &self.included_from {
            write!(f, " (included from {document})")?;
        }
        write!(f, ":")
    }
}

/// One warning, already past the `.. noqa:` comments of its document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct BuildWarning {
    pub location: WarningLocation,
    /// `None` for a warning about the site's configuration, which no
    /// document's `.. noqa:` could name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<DiagnosticCode>,
    pub message: String,
}

impl BuildWarning {
    /// What the report is sorted by. Everything in the warning takes part, so
    /// that the order never depends on that of the sidecars.
    fn sort_key(&self) -> (&WarningLocation, Option<&str>, &str) {
        (
            &self.location,
            self.code.map(DiagnosticCode::as_str),
            &self.message,
        )
    }
}

impl fmt::Display for BuildWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "warning: {} ", self.location)?;
        if let Some(code) = self.code {
            write!(f, "{code}: ")?;
        }
        write!(f, "{}", self.message)
    }
}

/// Prints every warning to stderr, a line for each.
pub(super) fn print_warnings(warnings: &[BuildWarning]) {
    for warning in warnings {
        eprintln!("{warning}");
    }
}

/// Writes `warnings` to the file `--warnings-sidecar` names, if it is given.
/// Without any warning too: Bazel expects every file it declared.
///
/// # Errors
///
/// Fails when the file cannot be written.
pub(super) fn write_warnings_sidecar(args: &[String], warnings: &[BuildWarning]) -> Result<()> {
    let Some(path) = flag_value_opt(args, "--warnings-sidecar") else {
        return Ok(());
    };
    let json = serde_json::to_string(warnings).context("Serialization error")?;
    fs::write(&path, json).with_context(|| format!("Error writing '{path}'"))
}

/// The report over the warnings of `sidecars`: sorted, each as the build
/// printed it, and empty when there is none.
///
/// # Errors
///
/// Fails when one of `sidecars` is not what [`write_warnings_sidecar`] writes.
pub(super) fn merged_report(sidecars: &[String]) -> Result<String> {
    let mut warnings: Vec<BuildWarning> = Vec::new();
    for json in sidecars {
        warnings.extend(read_artifact::<Vec<BuildWarning>>(json, "warnings")?);
    }
    warnings.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
    let mut report = String::new();
    for warning in &warnings {
        writeln!(report, "{warning}")?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(path: &str, line: usize, column: usize) -> WarningLocation {
        WarningLocation {
            path: path.to_string(),
            position: Some(WarningPosition {
                line,
                column: Some(column),
            }),
            included_from: None,
        }
    }

    fn no_data(location: WarningLocation) -> BuildWarning {
        BuildWarning {
            location,
            code: Some(DiagnosticCode::CsvNoData),
            message: "no data".to_string(),
        }
    }

    fn sidecar(warnings: &[BuildWarning]) -> String {
        serde_json::to_string(warnings).unwrap()
    }

    #[test]
    fn test_a_location_shows_as_much_as_is_known() {
        // Given
        let line_only = WarningLocation {
            position: Some(WarningPosition {
                line: 7,
                column: None,
            }),
            ..WarningLocation::file("python.inv")
        };
        let included = WarningLocation {
            included_from: Some("guide.rst".to_string()),
            ..at("part.rst", 7, 3)
        };

        // When / Then
        assert_eq!(WarningLocation::file("a.rst").to_string(), "a.rst:");
        assert_eq!(at("a.rst", 7, 3).to_string(), "a.rst:7:3:");
        assert_eq!(line_only.to_string(), "python.inv:7:");
        assert_eq!(
            included.to_string(),
            "part.rst:7:3 (included from guide.rst):"
        );
    }

    #[test]
    fn test_a_warning_shows_its_code_only_if_it_has_one() {
        // Given
        let coded = no_data(at("a.rst", 1, 1));
        let uncoded = BuildWarning {
            code: None,
            ..coded.clone()
        };

        // When / Then
        assert_eq!(
            coded.to_string(),
            "warning: a.rst:1:1: csv.no-data: no data"
        );
        assert_eq!(uncoded.to_string(), "warning: a.rst:1:1: no data");
    }

    #[test]
    fn test_merged_report_sorts_by_file_and_then_by_line_as_a_number() {
        // Given
        let first = sidecar(&[no_data(at("b.rst", 10, 1)), no_data(at("b.rst", 9, 1))]);
        let second = sidecar(&[
            no_data(at("a.md", 20, 1)),
            no_data(WarningLocation::file("b.rst")),
        ]);

        // When
        let report = merged_report(&[first.clone(), second.clone()]).unwrap();

        // Then — and whatever the order of the sidecars
        assert_eq!(
            report,
            "warning: a.md:20:1: csv.no-data: no data\n\
             warning: b.rst: csv.no-data: no data\n\
             warning: b.rst:9:1: csv.no-data: no data\n\
             warning: b.rst:10:1: csv.no-data: no data\n"
        );
        assert_eq!(merged_report(&[second, first]).unwrap(), report);
    }

    #[test]
    fn test_merged_report_is_empty_without_a_warning() {
        // Given / When / Then
        assert_eq!(merged_report(&[sidecar(&[]), sidecar(&[])]).unwrap(), "");
    }

    #[test]
    fn test_merged_report_refuses_a_file_that_is_no_sidecar() {
        // Given / When / Then
        assert!(merged_report(&["{}".to_string()]).is_err());
    }

    #[test]
    fn test_write_warnings_sidecar_writes_an_empty_list_and_nothing_without_the_flag() {
        // Given
        let path =
            std::env::temp_dir().join(format!("rinx_warnings_sidecar_{}.json", std::process::id()));
        let args = [
            "--warnings-sidecar".to_string(),
            path.to_string_lossy().into_owned(),
        ];

        // When
        write_warnings_sidecar(&[], &[]).unwrap();
        let written_without_flag = path.exists();
        write_warnings_sidecar(&args, &[]).unwrap();
        let written = fs::read_to_string(&path).unwrap();
        fs::remove_file(&path).unwrap();

        // Then
        assert!(!written_without_flag);
        assert_eq!(written, "[]");
    }
}
