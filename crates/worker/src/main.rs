//! Rinx Application Entry Point
//!
//! Supports a subcommand-based CLI for Bazel phase integration as well as a
//! legacy single-file mode for quick manual testing.
//!
//! The subcommands and their flags are listed once, in
//! `commands/subcommands.rs`; `rinx --help` prints them.
//!
//! # Legacy mode (quick preview)
//!
//! ```text
//! rinx <file.rst|md> # prints HTML to stdout
//! ```

mod commands;
#[cfg(test)]
mod test_support;

use anyhow::{Context, Result, anyhow};
use rinx::process_rst;
use std::env;
use std::fs;

use commands::{SUBCOMMANDS, check_command_line};

fn cmd_legacy(path: &str) -> Result<()> {
    let rst = fs::read_to_string(path).with_context(|| format!("Error reading '{path}'"))?;
    let html = process_rst(path, &rst);
    print!("{html}");
    Ok(())
}

/// How every way of calling `rinx` is written.
fn usage(program: &str) -> String {
    std::iter::once(format!("Usage:\n{program} <file.rst|md> (legacy preview)"))
        .chain(
            SUBCOMMANDS
                .iter()
                .map(|subcommand| subcommand.usage(program)),
        )
        .collect::<Vec<_>>()
        .join("\n")
}

fn run(args: &[String]) -> Result<()> {
    let program = args.first().map_or("rinx", String::as_str);
    let Some(first) = args.get(1) else {
        return Err(anyhow!(usage(program)));
    };
    let rest = &args[2..];
    if let Some(subcommand) = SUBCOMMANDS.iter().find(|s| s.name == first) {
        if matches!(rest.first().map(String::as_str), Some("--help" | "-h")) {
            return Err(anyhow!("Usage: {}", subcommand.usage(program)));
        }
        check_command_line(subcommand, rest)
            .map_err(|error| anyhow!("{error}\nUsage: {}", subcommand.usage(program)))?;
        return (subcommand.run)(rest);
    }
    match first.as_str() {
        "--help" | "-h" => Err(anyhow!(usage(program))),
        flag if flag.starts_with('-') => Err(anyhow!("unknown flag '{flag}'\n{}", usage(program))),
        path => match rest.first() {
            Some(extra) => Err(anyhow!("unexpected argument '{extra}'\n{}", usage(program))),
            None => cmd_legacy(path),
        },
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if let Err(err) = run(&args) {
        eprintln!("{err:?}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(line: &[&str]) -> String {
        let args: Vec<String> = line.iter().map(ToString::to_string).collect();
        run(&args).unwrap_err().to_string()
    }

    #[test]
    fn test_run_answers_a_subcommand_asked_for_help_with_its_usage() {
        for help in ["--help", "-h"] {
            // Given / When
            let said = refusal(&["rinx", "extract_doctests", help]);

            // Then
            assert_eq!(
                said,
                "Usage: rinx extract_doctests --input <file> --output <file>"
            );
        }
    }
}
