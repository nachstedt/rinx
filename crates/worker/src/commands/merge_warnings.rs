//! The `merge_warnings` subcommand: the sidecars every phase wrote its
//! warnings to, as the one report of the site.

use anyhow::{Context, Result};
use std::collections::BTreeSet;
use std::fs;

use super::build_warning::merged_report;
use super::cli_args::{flag_value, flag_values};

pub(crate) fn cmd_merge_warnings(args: &[String]) -> Result<()> {
    let output = flag_value(args, "--output")?;
    // A set, as a site may bring in one document through two libraries.
    let inputs: BTreeSet<String> = flag_values(args, "--inputs")?.into_iter().collect();
    let sidecars = inputs
        .iter()
        .map(|path| fs::read_to_string(path).with_context(|| format!("Error reading '{path}'")))
        .collect::<Result<Vec<_>>>()?;
    let report = merged_report(&sidecars)?;
    fs::write(&output, report).with_context(|| format!("Error writing '{output}'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cmd_merge_warnings_reads_a_file_named_twice_once() {
        // Given
        let dir = std::env::temp_dir().join(format!("rinx_merge_warnings_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
        fs::write(
            path("a.json"),
            r#"[{"location":{"path":"a.rst"},"message":"odd"}]"#,
        )
        .unwrap();
        let args: Vec<String> = vec![
            "--output".to_string(),
            path("report.txt"),
            "--inputs".to_string(),
            path("a.json"),
            path("a.json"),
        ];

        // When
        cmd_merge_warnings(&args).unwrap();
        let report = fs::read_to_string(path("report.txt")).unwrap();
        fs::remove_dir_all(&dir).unwrap();

        // Then
        assert_eq!(report, "warning: a.rst: odd\n");
    }
}
