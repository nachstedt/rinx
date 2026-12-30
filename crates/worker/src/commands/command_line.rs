//! Refuses a command line a subcommand would read only a part of.

use anyhow::{Result, anyhow};
use rinx_ast::did_you_mean;
use std::collections::BTreeSet;

use super::subcommands::{Flag, Subcommand};

/// Checks that `args` holds nothing but flags of `subcommand`, each followed
/// by its values.
///
/// # Errors
///
/// Names the first unknown flag (with the known one it may have been meant
/// for), the first argument no flag takes, the first flag without its value
/// or the first given twice that may be given only once.
pub(crate) fn check_command_line(subcommand: &Subcommand, args: &[String]) -> Result<()> {
    let name = subcommand.name;
    let mut rest = args;
    let mut given = BTreeSet::new();
    while let [arg, after @ ..] = rest {
        if !arg.starts_with('-') {
            return Err(anyhow!("{name}: unexpected argument '{arg}'"));
        }
        let Some(flag) = subcommand.flags.iter().find(|flag| flag.name == arg) else {
            let meant: Vec<String> = closest_flag(arg, subcommand.flags)
                .map(str::to_string)
                .into_iter()
                .collect();
            return Err(anyhow!(
                "{name}: unknown flag '{arg}'{}",
                did_you_mean(&meant, "; ")
            ));
        };
        if !given.insert(flag.name) && !flag.repeatable {
            return Err(anyhow!("{name}: {arg} is given twice"));
        }
        let present = after
            .iter()
            .take_while(|value| !value.starts_with("--"))
            .count();
        let taken = if flag.value.ends_with("...") {
            present
        } else {
            let needed = flag.value.split_whitespace().count();
            if present < needed {
                return Err(anyhow!("{name}: {arg} needs {}", flag.value));
            }
            needed
        };
        rest = &after[taken..];
    }
    Ok(())
}

/// The flag of `flags` that `written` is at most two edits away from, the
/// nearest of them. A value joined by `=` is left aside.
fn closest_flag(written: &str, flags: &[Flag]) -> Option<&'static str> {
    let written = written.split_once('=').map_or(written, |(name, _)| name);
    flags
        .iter()
        .map(|flag| (edit_distance(written, flag.name), flag.name))
        .filter(|&(distance, _)| distance <= 2)
        .min_by_key(|&(distance, _)| distance)
        .map(|(_, name)| name)
}

/// How many characters must be inserted, removed or replaced to turn `from`
/// into `to`.
fn edit_distance(from: &str, to: &str) -> usize {
    let to: Vec<char> = to.chars().collect();
    let mut row: Vec<usize> = (0..=to.len()).collect();
    for (i, a) in from.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, &b) in to.iter().enumerate() {
            let replaced = diagonal + usize::from(a != b);
            diagonal = row[j + 1];
            row[j + 1] = replaced.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[to.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::SUBCOMMANDS;

    fn refusal(line: &[&str]) -> Option<String> {
        let subcommand = SUBCOMMANDS
            .iter()
            .find(|subcommand| subcommand.name == line[0])
            .unwrap();
        let args: Vec<String> = line[1..].iter().map(ToString::to_string).collect();
        check_command_line(subcommand, &args)
            .err()
            .map(|error| error.to_string())
    }

    #[test]
    fn test_check_command_line_accepts_known_flags_with_their_values() {
        // Given / When / Then
        let line = [
            "index",
            "--search",
            "--inventory",
            "py",
            "https://p.org",
            "o.inv",
            "--inputs",
            "a.ast",
            "b.ast",
            "--output",
            "p.index",
        ];
        assert_eq!(refusal(&line), None);
    }

    #[test]
    fn test_check_command_line_names_an_unknown_flag_and_the_closest() {
        // Given / When / Then
        assert_eq!(
            refusal(&["render", "--strict-link"]).as_deref(),
            Some("render: unknown flag '--strict-link'; did you mean '--strict-links'?")
        );
        assert_eq!(
            refusal(&["render", "--inptu=a.ast"]).as_deref(),
            Some("render: unknown flag '--inptu=a.ast'; did you mean '--input'?")
        );
    }

    #[test]
    fn test_check_command_line_suggests_nothing_for_a_flag_unlike_any() {
        // Given / When / Then
        assert_eq!(
            refusal(&["inventory", "--verbose"]).as_deref(),
            Some("inventory: unknown flag '--verbose'")
        );
    }

    #[test]
    fn test_check_command_line_names_a_stray_argument() {
        // Given / When / Then
        assert_eq!(
            refusal(&["render", "--strict-links", "true"]).as_deref(),
            Some("render: unexpected argument 'true'")
        );
        assert_eq!(
            refusal(&["diagnostic_codes_rst", "out.rst"]).as_deref(),
            Some("diagnostic_codes_rst: unexpected argument 'out.rst'")
        );
    }

    #[test]
    fn test_check_command_line_names_a_flag_without_its_value() {
        // Given / When / Then
        assert_eq!(
            refusal(&["render", "--input"]).as_deref(),
            Some("render: --input needs <file>")
        );
        assert_eq!(
            refusal(&["render", "--input", "--strict-links"]).as_deref(),
            Some("render: --input needs <file>")
        );
        assert_eq!(
            refusal(&["embed_assets", "--image", "a.svg"]).as_deref(),
            Some("embed_assets: --image needs <project_path> <file>")
        );
    }

    #[test]
    fn test_check_command_line_refuses_every_value_flag_left_without_one() {
        // Given every flag of every subcommand that takes a fixed number of values
        let flags = SUBCOMMANDS.iter().flat_map(|subcommand| {
            subcommand
                .flags
                .iter()
                .filter(|flag| !flag.value.is_empty() && !flag.value.ends_with("..."))
                .map(move |flag| (subcommand, flag))
        });

        for (subcommand, flag) in flags {
            // When
            let refused = refusal(&[subcommand.name, flag.name]);

            // Then
            let expected = format!("{}: {} needs {}", subcommand.name, flag.name, flag.value);
            assert_eq!(refused, Some(expected));
        }
    }

    #[test]
    fn test_check_command_line_refuses_a_flag_given_twice_unless_it_repeats() {
        // Given / When / Then
        assert_eq!(
            refusal(&["index", "--output", "a", "--output", "b"]).as_deref(),
            Some("index: --output is given twice")
        );
        assert_eq!(
            refusal(&["index", "--inputs", "a.ast", "--inputs", "b.ast"]).as_deref(),
            Some("index: --inputs is given twice")
        );
        assert_eq!(
            refusal(&["index", "--search", "--search"]).as_deref(),
            Some("index: --search is given twice")
        );
        assert_eq!(
            refusal(&["index", "--download", "a", "--download", "b"]),
            None
        );
    }

    #[test]
    fn test_edit_distance_counts_insertions_removals_and_replacements() {
        // Given / When / Then
        assert_eq!(edit_distance("kitten", "sitting"), 3);
        assert_eq!(edit_distance("", "ab"), 2);
    }
}
