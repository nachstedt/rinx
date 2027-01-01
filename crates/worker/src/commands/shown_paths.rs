//! The path a message shows for a file: where Bazel has it.
//!
//! Every phase knows a file by its project path, and that of a file of another
//! module, `_external/extdocs/a.rst`, is no file to open. Bazel's own path,
//! `external/extdocs+/a.rst`, is one, but no stable name, so it may reach
//! nothing that an action writes for a later one. It is put in here, as a
//! message is worded, from what the rules say on the command line (ADR-057).

use anyhow::Result;
use std::cmp::Reverse;

use super::cli_args::flag_groups;

/// The directory in Bazel's execution root with the other repositories.
const EXTERNAL: &str = "external/";

/// How Bazel names the main repository where it names it at all.
const MAIN_REPOSITORY: &str = "external/_main/";

/// Where the repositories are whose files do not lie at their project paths.
/// None of them in a site without the libraries of another module.
#[derive(Debug, Default)]
pub(super) struct ShownPaths {
    /// The directory of each repository by where its files are in the project,
    /// both empty or ending in `/`. The longest of the latter comes first.
    repositories: Vec<(String, String)>,
}

impl ShownPaths {
    /// Reads every `--repository <project root> <directory>`.
    ///
    /// # Errors
    ///
    /// When the flag is followed by fewer than two values.
    pub(super) fn from_args(args: &[String]) -> Result<Self> {
        let mut repositories: Vec<(String, String)> = flag_groups(args, "--repository", 2)?
            .into_iter()
            .map(|group| (group[0].clone(), group[1].clone()))
            .collect();
        repositories.sort_by_key(|(root, _)| Reverse(root.len()));
        Ok(Self { repositories })
    }

    /// Where the file at `project_path` is. One that a rule generates is named
    /// as if it lay beside its source, as in the main repository.
    pub(super) fn of(&self, project_path: &str) -> String {
        let found = self.repositories.iter().find_map(|(root, directory)| {
            let path = project_path.strip_prefix(root.as_str())?;
            Some((path, directory))
        });
        match found {
            None => project_path.to_string(),
            Some((path, directory)) => in_another_repository(path)
                .map_or_else(|| format!("{directory}{path}"), str::to_string),
        }
    }

    /// `message` with each of `files`, project paths it has, where it is.
    ///
    /// Only what the finding says is a file is replaced. A path the author
    /// wrote looks the same, and has to stay what they find in the document.
    pub(super) fn in_message(&self, message: &str, files: &[&str]) -> String {
        if self.repositories.is_empty() {
            return message.to_string();
        }
        let mut shown = String::with_capacity(message.len());
        let mut before = None;
        let mut rest = message;
        while let Some(next) = rest.chars().next() {
            let file = files
                .iter()
                .filter(|file| !file.is_empty() && !before.is_some_and(is_in_path))
                .filter(|file| {
                    rest.strip_prefix(**file)
                        .is_some_and(|after| !after.starts_with(continues_name))
                })
                .max_by_key(|file| file.len());
            let taken = if let Some(file) = file {
                shown.push_str(&self.of(file));
                file.len()
            } else {
                shown.push(next);
                next.len_utf8()
            };
            before = rest[..taken].chars().next_back();
            rest = &rest[taken..];
        }
        shown
    }
}

/// The paths in `message` below `root`, which is that of another module. The
/// parser names its files nowhere but in its messages, and in a document of a
/// module no author writes a path that starts with the module's own root.
pub(super) fn paths_below<'a>(root: &str, message: &'a str) -> Vec<&'a str> {
    if root.is_empty() {
        return Vec::new();
    }
    message
        .match_indices(root)
        .map(|(start, _)| {
            let path = &message[start..];
            let end = path.find(|it: char| it.is_whitespace() || it == '\'');
            path[..end.unwrap_or(path.len())].trim_end_matches([':', ';', ',', '.'])
        })
        .collect()
}

/// `path`, from the root of a repository, where that names a file of yet another
/// one, as `path_in_project` of `rules/project_path.bzl` does: by Bazel's path.
/// Every name Bazel gives a repository but the main one has a `+`, which tells
/// it from a directory `external` in the repository.
fn in_another_repository(path: &str) -> Option<&str> {
    if let Some(in_main) = path.strip_prefix(MAIN_REPOSITORY) {
        return Some(in_main);
    }
    let (repository, _) = path.strip_prefix(EXTERNAL)?.split_once('/')?;
    repository.contains('+').then_some(path)
}

/// Whether a path may have `character` before its end, so that what follows it
/// is no path of its own.
fn is_in_path(character: char) -> bool {
    continues_name(character) || matches!(character, '.' | '/' | '+')
}

/// Whether `character` after the name of a file makes it another name.
fn continues_name(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '-' | '/')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(repositories: &[[&str; 2]]) -> ShownPaths {
        let args: Vec<String> = repositories
            .iter()
            .flat_map(|[root, directory]| ["--repository", root, directory])
            .map(str::to_string)
            .collect();
        ShownPaths::from_args(&args).unwrap()
    }

    /// A site of the main repository with a library of `extdocs`.
    fn in_main() -> ShownPaths {
        paths(&[["_external/extdocs/", "external/extdocs+/"]])
    }

    /// The site of `extdocs` with a library of the main repository.
    fn in_extdocs() -> ShownPaths {
        paths(&[["", "external/extdocs+/"], ["_external/main/", ""]])
    }

    #[test]
    fn test_from_args_refuses_a_root_without_its_directory() {
        // Given
        let args = ["--repository".to_string(), "_external/a/".to_string()];

        // When / Then
        assert!(ShownPaths::from_args(&args).is_err());
    }

    #[test]
    fn test_of_is_the_path_of_bazel() {
        // Given
        let cases = [
            (
                ShownPaths::default(),
                "_external/a/b.rst",
                "_external/a/b.rst",
            ),
            (in_main(), "guide/a.rst", "guide/a.rst"),
            (
                in_main(),
                "_external/extdocs/a.rst",
                "external/extdocs+/a.rst",
            ),
            (
                in_main(),
                "_external/extdocs2/a.rst",
                "_external/extdocs2/a.rst",
            ),
            (in_extdocs(), "guide/a.rst", "external/extdocs+/guide/a.rst"),
            (in_extdocs(), "_external/main/a.rst", "a.rst"),
        ];

        for (paths, project_path, expected) in cases {
            // When / Then
            assert_eq!(paths.of(project_path), expected);
        }
    }

    #[test]
    fn test_of_names_a_file_of_a_third_repository_by_its_own_path() {
        // Given
        let cases = [
            ("external/+http+x/a.rst", "external/+http+x/a.rst"),
            ("external/_main/a.rst", "a.rst"),
            // A directory of extdocs itself.
            ("external/a.rst", "external/extdocs+/external/a.rst"),
            ("external/x/a.rst", "external/extdocs+/external/x/a.rst"),
        ];

        for (path, expected) in cases {
            // When / Then
            assert_eq!(in_extdocs().of(path), expected);
            assert_eq!(in_main().of(&format!("_external/extdocs/{path}")), expected);
        }
    }

    #[test]
    fn test_paths_below_finds_each_path_in_a_message() {
        // Given
        let root = "_external/extdocs/";
        let message = "'/a.rst' includes itself: _external/extdocs/a.rst -> \
                       _external/extdocs/b.rst; see '_external/extdocs/c d.rst'";

        // When
        let files = paths_below(root, message);

        // Then
        assert_eq!(
            in_main().in_message(message, &files),
            "'/a.rst' includes itself: external/extdocs+/a.rst -> \
             external/extdocs+/b.rst; see 'external/extdocs+/c d.rst'"
        );
        assert!(paths_below("", message).is_empty());
    }

    #[test]
    fn test_in_message_replaces_the_files_alone() {
        // Given
        let files = ["a.rst", "guide/a.rst"];
        let cases = [
            (
                "in 'guide/a.rst' and 'a.rst'",
                "in 'external/extdocs+/guide/a.rst' and 'external/extdocs+/a.rst'",
            ),
            ("in a.rst.", "in external/extdocs+/a.rst."),
            // Other paths, which end or start like one of them.
            ("'/a.rst' and 'b/a.rst'", "'/a.rst' and 'b/a.rst'"),
            ("'a.rst-old', 'über-a.rst'", "'a.rst-old', 'über-a.rst'"),
            ("ä → b.rst", "ä → b.rst"),
        ];

        for (message, expected) in cases {
            // When / Then
            assert_eq!(in_extdocs().in_message(message, &files), expected);
            assert_eq!(ShownPaths::default().in_message(message, &files), message);
        }
    }
}
