//! Where Bazel put the files a document names, when not where it names them.
//!
//! A document names a file by its project path. An authored file of the main
//! repository lies there in an action's sandbox, but one a Bazel rule generates
//! lies below `bazel-out/<configuration>/bin/`, and one of another module below
//! `external/`, so the build says where. Only a project
//! path may enter what an action writes: the output directory's name must not
//! reach a file other actions are keyed on.

use anyhow::Result;
use rinx_ast::module_root;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::cli_args::flag_groups;

/// The files lying elsewhere than at their project path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct RelocatedFiles {
    /// Where each lies, by its project path.
    locations: BTreeMap<PathBuf, PathBuf>,
}

impl RelocatedFiles {
    /// Reads every `<flag> <project path> <file>` the build passed — once
    /// per file not lying at its project path.
    ///
    /// # Errors
    ///
    /// When a flag is followed by fewer than two values.
    pub(super) fn from_args(args: &[String], flag: &str) -> Result<Self> {
        let locations = flag_groups(args, flag, 2)?
            .into_iter()
            .map(|group| (PathBuf::from(&group[0]), PathBuf::from(&group[1])))
            .collect();
        Ok(Self { locations })
    }

    /// Where the file at `project_path` lies, which the build may have named as
    /// one in a directory.
    pub(super) fn locate(&self, project_path: &Path) -> PathBuf {
        project_path
            .ancestors()
            .find_map(|named| {
                let location = self.locations.get(named)?;
                let inside = project_path.strip_prefix(named).ok()?;
                Some(location.components().chain(inside.components()).collect())
            })
            .unwrap_or_else(|| project_path.to_path_buf())
    }

    /// Whether any of the files is of the module `name`, whose own are not at the
    /// source root.
    pub(super) fn has_module(&self, name: &str) -> bool {
        let root = module_root(name);
        self.locations.keys().any(|path| path.starts_with(&root))
    }

    /// The project path of the file lying at `location` — what the paths
    /// written in it resolve against.
    pub(super) fn project_path_of<'a>(&'a self, location: &'a Path) -> &'a Path {
        self.locations
            .iter()
            .find(|(_, file)| *file == location)
            .map_or(location, |(project_path, _)| project_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    /// `docs/a.svg` and `docs/b.svg`, both generated.
    fn two_generated() -> RelocatedFiles {
        let args = strings(&[
            "--input",
            "docs/index.ast",
            "--image",
            "docs/a.svg",
            "bazel-out/bin/docs/a.svg",
            "--image",
            "docs/b.svg",
            "bazel-out/bin/docs/b.svg",
        ]);
        RelocatedFiles::from_args(&args, "--image").expect("should read")
    }

    #[test]
    fn test_has_module_knows_the_modules_of_the_files() {
        // Given
        let args = [
            "--image",
            "_external/extdocs/a.svg",
            "external/extdocs+/a.svg",
        ];
        let files = RelocatedFiles::from_args(&strings(&args), "--image").unwrap();

        // When / Then
        assert!(files.has_module("extdocs"));
        assert!(!files.has_module("ext"));
    }

    #[test]
    fn test_from_args_reads_every_file() {
        // Given / When
        let files = two_generated();

        // Then
        for name in ["docs/a.svg", "docs/b.svg"] {
            assert_eq!(
                files.locate(Path::new(name)),
                Path::new("bazel-out/bin").join(name)
            );
        }
    }

    #[test]
    fn test_from_args_refuses_a_project_path_without_its_file() {
        // Given
        let args = strings(&["--image", "docs/a.svg"]);

        // When / Then
        assert!(RelocatedFiles::from_args(&args, "--image").is_err());
    }

    #[test]
    fn test_locate_finds_an_unlisted_file_at_its_project_path() {
        // Given / When
        let files = two_generated();

        // Then
        assert_eq!(
            files.locate(Path::new("docs/logo.svg")),
            Path::new("docs/logo.svg")
        );
    }

    #[test]
    fn test_locate_finds_a_file_in_a_directory_the_build_named() {
        // Given
        let args = strings(&[
            "--parse-file",
            "_external/extdocs/data",
            "external/extdocs+/data",
        ]);
        let files = RelocatedFiles::from_args(&args, "--parse-file").unwrap();

        // When / Then
        for (path, expected) in [
            (
                "_external/extdocs/data/a/b.csv",
                "external/extdocs+/data/a/b.csv",
            ),
            (
                "_external/extdocs/data2/b.csv",
                "_external/extdocs/data2/b.csv",
            ),
        ] {
            assert_eq!(files.locate(Path::new(path)), Path::new(expected));
        }
    }

    #[test]
    fn test_project_path_of_is_the_reverse_of_locate() {
        // Given
        let files = two_generated();

        // When / Then
        for name in ["docs/a.svg", "docs/logo.svg"] {
            let path = Path::new(name);
            assert_eq!(files.project_path_of(&files.locate(path)), path);
        }
    }
}
