//! How a document names a path in another module: `extdocs:/guide/setup`.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::path_normalization::WrittenIn;

/// The directory at the source root that holds the files of other modules, each
/// in a directory of its name. `rules/project_path.bzl` names them so, and
/// refuses a directory of this name in a repository (ADR-057).
pub(crate) const EXTERNAL_DIRECTORY: &str = "_external/";

/// The schemes of addresses that somebody may write with one slash. No path
/// names a module called so.
const SCHEMES: [&str; 7] = ["data", "file", "ftp", "ftps", "http", "https", "mailto"];

/// The name a Bazel module gives itself with `module(name = ...)`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ModuleName(String);

/// A text that is the name of no module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidModuleName(String);

impl fmt::Display for InvalidModuleName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "'{}' is not the name of a Bazel module", self.0)
    }
}

impl std::error::Error for InvalidModuleName {}

impl ModuleName {
    /// The module called `name`.
    ///
    /// # Errors
    ///
    /// Fails for a name that Bazel allows no module: it has lower-case letters,
    /// digits, dots, hyphens and underscores, starts with a letter and ends with a
    /// letter or digit.
    pub fn new(name: &str) -> Result<Self, InvalidModuleName> {
        if is_module_name(name) {
            Ok(Self(name.to_string()))
        } else {
            Err(InvalidModuleName(name.to_string()))
        }
    }

    /// The name as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ModuleName {
    type Error = InvalidModuleName;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        Self::new(&name)
    }
}

impl From<ModuleName> for String {
    fn from(name: ModuleName) -> Self {
        name.0
    }
}

/// Whether Bazel allows a module to be called `name`.
fn is_module_name(name: &str) -> bool {
    let is_letter_or_digit = |it: char| it.is_ascii_lowercase() || it.is_ascii_digit();
    name.starts_with(|first: char| first.is_ascii_lowercase())
        && name.ends_with(is_letter_or_digit)
        && name
            .chars()
            .all(|it| is_letter_or_digit(it) || matches!(it, '.' | '-' | '_'))
}

/// Whose files are at the source root, and so what a path may say of modules.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiteModule {
    /// Those of the module of this name.
    Named(ModuleName),
    /// Those of a repository without a name, which may be beside other modules.
    #[default]
    Unnamed,
    /// Those of a project that Bazel does not build, as far as anybody knows. It
    /// has no modules, and its directories are its own, whatever they are called.
    NoBuild,
}

impl SiteModule {
    /// The name of the module, where it has one.
    #[must_use]
    pub const fn name(&self) -> Option<&ModuleName> {
        match self {
            Self::Named(name) => Some(name),
            Self::Unnamed | Self::NoBuild => None,
        }
    }

    /// Whether nothing is known but that Bazel builds the project.
    #[must_use]
    pub const fn is_unnamed(&self) -> bool {
        matches!(self, Self::Unnamed)
    }

    /// The file at `doc_path`, a path from the source root, for the paths in it.
    #[must_use]
    pub fn written_in<'a>(&'a self, doc_path: &'a str) -> WrittenIn<'a> {
        match self {
            Self::NoBuild => WrittenIn::without_build(doc_path),
            Self::Named(_) | Self::Unnamed => WrittenIn::new(doc_path, self.name()),
        }
    }
}

impl From<Option<ModuleName>> for SiteModule {
    /// That of a Bazel build, by the name it has for the module.
    fn from(name: Option<ModuleName>) -> Self {
        name.map_or(Self::Unnamed, Self::Named)
    }
}

/// A path that says which module it starts from.
///
/// The one place that tells such a path from others. An address is none: it has
/// two slashes, or one of the common schemes. Neither is `c:/x`, a drive of
/// Windows, so no path names a module whose name has one letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModulePath<'a> {
    /// The name of the module.
    pub module: &'a str,
    /// The path from the root of its repository, without the leading `/`.
    pub path: &'a str,
}

impl<'a> ModulePath<'a> {
    /// What `written` names in a module, or `None` for any other path.
    #[must_use]
    pub fn parse(written: &'a str) -> Option<Self> {
        let (module, path) = written.split_once(":/")?;
        let is_module = module.len() > 1 && is_module_name(module) && !SCHEMES.contains(&module);
        (is_module && !path.starts_with('/')).then_some(Self { module, path })
    }
}

/// How a document has to write `path`, from the root of a repository, where that
/// leads into another repository by the directory it has for the build: below
/// `_external/`, where a site has its pages, or `external/`, where Bazel has its
/// files. `None` where it does not, and for a repository that is no module, whose
/// files have no other name.
///
/// `site_module` is the module whose files are at the source root.
pub(crate) fn module_spelling(path: &str, site_module: Option<&str>) -> Option<String> {
    let (module, rest) = if let Some(path) = path.strip_prefix(EXTERNAL_DIRECTORY) {
        path.split_once('/').unwrap_or((path, ""))
    } else {
        let (repository, rest) = path.strip_prefix("external/")?.split_once('/')?;
        let module = if repository == "_main" {
            site_module.unwrap_or("<module>")
        } else {
            // `<module>+` or `<module>+<version>`; a generated one has more.
            let (module, version) = repository.split_once('+')?;
            if !is_module_name(module) || version.contains('+') {
                return None;
            }
            module
        };
        (module, rest)
    };
    Some(format!("{module}:/{rest}"))
}

/// What is wrong with `module`, of which the build has not one of `things` (`page`)
/// where a path names it, to follow what the path is for.
#[must_use]
pub fn unknown_module_message(module: &str, things: &str) -> String {
    format!(
        "the build has no {things} of a module '{module}' here, and a path takes the name in \
         `module(name = ...)` of its MODULE.bazel, not a `repo_name`"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_module_name_is_one_that_bazel_allows() {
        // Given / When / Then
        for name in ["extdocs", "a", "rules_rs", "a.b-c_2"] {
            assert_eq!(ModuleName::new(name).unwrap().as_str(), name);
        }
        for name in ["", "Ext", "2a", "a_", "_a", "a+", "a/b", "é"] {
            let error = ModuleName::new(name).expect_err(name);
            assert!(error.to_string().starts_with(&format!("'{name}' is not")));
        }
    }

    #[test]
    fn test_a_module_name_is_validated_when_it_is_read() {
        // Given / When
        let read = serde_json::from_str::<ModuleName>("\"extdocs\"").unwrap();

        // Then
        assert_eq!(serde_json::to_string(&read).unwrap(), "\"extdocs\"");
        assert!(serde_json::from_str::<ModuleName>("\"Ext Docs\"").is_err());
    }

    #[test]
    fn test_parse_reads_the_module_and_the_path_from_its_root() {
        for (written, module, path) in [
            ("extdocs:/guide/a", "extdocs", "guide/a"),
            ("extdocs:/", "extdocs", ""),
            ("my-docs.v2:/guide/*", "my-docs.v2", "guide/*"),
            ("extdocs:/a:/b", "extdocs", "a:/b"),
        ] {
            // Given / When / Then
            assert_eq!(
                ModulePath::parse(written),
                Some(ModulePath { module, path }),
                "{written}"
            );
        }
    }

    #[test]
    fn test_parse_reads_nothing_else_as_a_module() {
        for written in [
            "https://example.org/a",
            "https:/example.org",
            "file:/etc/hosts",
            "mailto:/a",
            "git://example.org",
            "c:/windows",
            "C:/windows",
            "extdocs:guide",
            "./extdocs:/guide",
            "/extdocs:/guide",
            "Extdocs:/guide",
            "my docs:/guide",
            ":/guide",
            "guide",
            "",
        ] {
            // Given / When / Then
            assert_eq!(ModulePath::parse(written), None, "{written}");
        }
    }

    #[test]
    fn test_module_spelling_names_the_module_of_a_directory() {
        for (path, expected) in [
            ("_external/extdocs/guide/a", Some("extdocs:/guide/a")),
            ("_external/extdocs", Some("extdocs:/")),
            ("external/extdocs+/a.svg", Some("extdocs:/a.svg")),
            ("external/extdocs+1.2/a.svg", Some("extdocs:/a.svg")),
            ("external/_main/a.svg", Some("maindocs:/a.svg")),
            // Repositories that are no module
            ("external/+http_file+assets/a.svg", None),
            ("external/extdocs++generated+docs/a.svg", None),
            // Directories of the repository itself
            ("external/a.svg", None),
            ("external/extdocs/a.svg", None),
            ("docs/_external/extdocs/a", None),
        ] {
            // Given / When
            let spelling = module_spelling(path, Some("maindocs"));

            // Then
            assert_eq!(spelling.as_deref(), expected, "{path}");
        }
    }

    #[test]
    fn test_module_spelling_of_a_main_repository_without_a_name() {
        // Given / When
        let spelling = module_spelling("external/_main/a.svg", None);

        // Then
        assert_eq!(spelling.as_deref(), Some("<module>:/a.svg"));
    }

    #[test]
    fn test_a_site_module_is_named_where_the_build_has_a_name() {
        // Given
        let name = ModuleName::new("maindocs").unwrap();

        // When
        let (named, unnamed) = (
            SiteModule::from(Some(name.clone())),
            SiteModule::from(None::<ModuleName>),
        );

        // Then
        assert_eq!(named.name(), Some(&name));
        assert_eq!(named.written_in("a.rst").site_module(), Some("maindocs"));
        assert_eq!(unnamed, SiteModule::default());
        assert!(unnamed.is_unnamed() && !named.is_unnamed());
        assert!(!SiteModule::NoBuild.is_unnamed());
    }

    #[test]
    fn test_unknown_module_message_names_the_module() {
        assert!(unknown_module_message("typo", "page").contains("no page of a module 'typo' here"));
    }
}
