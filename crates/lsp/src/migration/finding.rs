//! What a migration could not carry over, and says so rather than guess.

use std::path::{Path, PathBuf};

use rinx_ast::{Diagnostic, DiagnosticCode};
use rinx_entity::needs_conf::ReportEntry;
use rinx_index::SEARCH_PAGE;
use serde::Serialize;

use super::left_out::LeftOutPart;

/// One thing a migration left out of the files it writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum MigrationFinding {
    /// A `conf.py` setting bound to a value reading could not take, which
    /// the written files leave at its default: one that only a migration
    /// asks for, so that the editor reports nothing.
    UnreadSetting {
        setting: String,
        /// The `conf.py`, and the line that binds the setting there, when
        /// the reading saw it.
        path: PathBuf,
        line: Option<u32>,
        /// Whether it is one item of a list that is left out, not all of it.
        is_item: bool,
    },
    /// What the editor reports in `conf.py`: a setting that could not be
    /// read, or that rinx refuses.
    Configuration {
        path: PathBuf,
        line: Option<u32>,
        code: String,
        detail: String,
        /// Whether running `conf.py` would tell what reading it could not.
        running_helps: bool,
    },
    /// A part of `conf.py` that changes the site and that rinx does not have.
    LeftOut {
        path: PathBuf,
        line: Option<u32>,
        #[serde(flatten)]
        part: LeftOutPart,
    },
    /// An entry of `myst_substitutions` whose value TOML cannot hold.
    Substitution {
        name: String,
        path: PathBuf,
        line: Option<u32>,
    },
    /// A list, tuple or set in `myst_substitutions` of which an item is not known,
    /// so that it is left out as a whole.
    UnreadSubstitution {
        name: String,
        path: PathBuf,
        line: Option<u32>,
    },
    /// Running `conf.py` failed, so what reading it found was used.
    ConfRunFailed { message: String },
    /// An `intersphinx_mapping` entry, which a build links into only through
    /// a pinned `rinx_inventory` the migration cannot write without
    /// fetching it.
    Inventory { name: String, base_url: String },
    /// Types that `intersphinx_disabled_reftypes` keeps from roles alone, as
    /// Markdown links find them in Sphinx too, where the written
    /// `unprefixed_types` is one list for both.
    EnabledTypes {
        types: Vec<String>,
        path: PathBuf,
        line: Option<u32>,
    },
    /// A file a document reads, shows or links that lies outside `conf.py`'s
    /// directory, or that it names by a path leading out of it, so that no path
    /// in the package can name it.
    OutsideSourceRoot {
        path: PathBuf,
        /// The label that names it in the Bazel workspace that has both. `None`
        /// where the path leads above that workspace: the build refuses it, and
        /// the document has to change.
        #[serde(skip_serializing_if = "Option::is_none")]
        label: Option<ExportedFile>,
    },
    /// A file a document names that does not exist, which no label may
    /// name.
    MissingFile { path: PathBuf },
    /// A file inside a directory that is a Bazel package of its own, whose
    /// files only that package can name.
    InSubpackage { path: PathBuf },
    /// The documents that `source_suffix` gives another suffix than the
    /// format has, which a library's `srcs` cannot hold.
    UnsupportedSuffix {
        suffix: String,
        /// The suffix the build knows the format by.
        rename_to: String,
        documents: Vec<PathBuf>,
    },
    /// A document called the same as `used` but for its suffix, of which the
    /// build takes one, as Sphinx does.
    SameDocument { path: PathBuf, used: PathBuf },
    /// The project below `path` has no document that a library can hold.
    NoDocuments {
        path: PathBuf,
        /// Whether that is so for want of `extensions` that read its Markdown.
        leaves_markdown: bool,
    },
    /// A document that takes the search page's name, so the written site turns
    /// its search off.
    SearchPageTaken { path: PathBuf },
    /// A sphinx-needs construct the entity schema could not carry over.
    NeedsUnconverted { entry: ReportEntry },
    /// The sphinx-needs configuration converts into no valid entity schema,
    /// so none is written.
    NeedsInvalid,
}

/// A file as a Bazel package below which it lies exports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportedFile {
    /// The package, from the root of the workspace.
    pub package: String,
    /// The file, from the package.
    pub name: String,
}

/// What to do about the file at `path`, outside the directory of `conf.py`, which
/// `label` names if it lies in the workspace.
fn outside_message(path: &Path, label: Option<&ExportedFile>) -> String {
    let path = path.display();
    match label {
        Some(ExportedFile { package, name }) => format!(
            "{path} lies outside conf.py's directory; declare it by its label, \
             `//{package}:{name}`, and add `exports_files([\"{name}\"])` to the build file of \
             `//{package}` (create a BUILD.bazel there if it has none)"
        ),
        None => format!(
            "a document names {path} by a path that leads above the source root of the build, \
             which refuses it; have the file below conf.py's directory, and change the path in the \
             document"
        ),
    }
}

/// That roles find `types` in the written site, which the `conf.py` at `place`
/// disables for them.
fn enabled_types(types: &[String], place: &str) -> String {
    format!(
        "{place}: `intersphinx_disabled_reftypes` has '{}', but Markdown links find these types \
         in Sphinx as well, so they are in `unprefixed_types` in rinx.toml, which is for roles \
         too: roles now find them without the inventory's name; take out of that list what no \
         link needs",
        types.join("', '")
    )
}

/// How many documents a message names before it only counts them.
const NAMED_DOCUMENTS: usize = 3;

impl MigrationFinding {
    /// What a migration says of `diagnostic`, which the editor shows in the
    /// `conf.py` at `path` — `None` for what another finding says.
    #[must_use]
    pub(crate) fn of_conf(path: &Path, diagnostic: &Diagnostic) -> Option<Self> {
        let running_helps = match diagnostic.code {
            // `Inventory`, `NeedsUnconverted` and `ConfRunFailed`.
            DiagnosticCode::ConfInventoryUnreadable
            | DiagnosticCode::ConfNeedsUnconverted
            | DiagnosticCode::ConfExecutionFailed => return None,
            DiagnosticCode::ConfUnreadSetting
            | DiagnosticCode::ConfModifiedSetting
            | DiagnosticCode::ConfWildcardImport => true,
            _ => false,
        };
        Some(Self::Configuration {
            path: path.to_path_buf(),
            line: diagnostic.span.map(|span| span.start.line),
            code: diagnostic.code.as_str().to_string(),
            detail: diagnostic.message.clone(),
            running_helps,
        })
    }

    /// The finding, as a sentence an author can act on.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::UnreadSetting {
                setting,
                path,
                line,
                is_item,
            } => {
                let (what, outcome) = if *is_item {
                    ("this item of ", "leave it out; add it")
                } else {
                    ("", "leave it at its default; set it")
                };
                format!(
                    "{}: {what}`{setting}` is computed in conf.py or has a value rinx does not \
                     take, so the written files {outcome} in rinx.toml, or run init with --python",
                    place(path, *line)
                )
            }
            Self::Configuration {
                path,
                line,
                detail,
                running_helps,
                ..
            } => {
                let advice = if *running_helps {
                    "; run init with --python to have the value that conf.py computes, or change \
                     the written files"
                } else {
                    ""
                };
                format!("{}: {detail}{advice}", place(path, *line))
            }
            Self::LeftOut { path, line, part } => {
                format!("{}: {}", place(path, *line), part.message())
            }
            Self::Substitution { name, path, line } => format!(
                "{}: the substitution `{name}` has a value TOML cannot hold, such as `None`, so \
                 it is not in rinx_parser.toml; give it a text there",
                place(path, *line)
            ),
            Self::UnreadSubstitution { name, path, line } => format!(
                "{}: not every item of the substitution `{name}` can be read, so all of it is \
                 left out of rinx_parser.toml; write it there, or run init with --python",
                place(path, *line)
            ),
            Self::ConfRunFailed { message } => {
                format!("running conf.py failed, so it was read without running: {message}")
            }
            Self::Inventory { name, base_url } => format!(
                "intersphinx inventory `{name}` is not migrated; declare it as a pinned \
                 rinx_inventory for {base_url} in the site's `inventories`"
            ),
            Self::EnabledTypes { types, path, line } => enabled_types(types, &place(path, *line)),
            Self::OutsideSourceRoot { path, label } => outside_message(path, label.as_ref()),
            Self::MissingFile { path } => {
                format!("{} does not exist, so it is not declared", path.display())
            }
            Self::InSubpackage { path } => format!(
                "{} lies in a Bazel package of its own, so this library cannot declare it",
                path.display()
            ),
            Self::UnsupportedSuffix {
                suffix,
                rename_to,
                documents,
            } => format!(
                "`{suffix}` files are no documents to the build, which knows `.rst` and `.md` \
                 alone; rename them to end in `{rename_to}`: {}",
                named(documents)
            ),
            Self::SameDocument { path, used } => format!(
                "{} and {} are one document under two suffixes, so only the second is in the \
                 library, as Sphinx reads it; rename or delete one",
                path.display(),
                used.display()
            ),
            Self::NoDocuments {
                path,
                leaves_markdown,
            } => no_documents(path, *leaves_markdown),
            Self::SearchPageTaken { path } => format!(
                "{} is written to {}, where the site's search page goes, so the site has \
                 `search = False` and no search; rename the document and delete that line to \
                 have one",
                path.display(),
                SEARCH_PAGE.path
            ),
            Self::NeedsUnconverted { entry } => format!(
                "sphinx-needs {} is not carried into entities.toml: {}",
                entry.category.as_str(),
                entry.detail
            ),
            Self::NeedsInvalid => "the sphinx-needs configuration converts into no valid entity \
                 schema, so no entities.toml is written; see conf.py's diagnostics"
                .to_string(),
        }
    }
}

/// That the project below `path` has no document, for want of `extensions` that
/// read its Markdown if it `leaves_markdown`.
fn no_documents(path: &Path, leaves_markdown: bool) -> String {
    let reason = if leaves_markdown {
        "; its `.md` files are left out, since conf.py has no `extensions` with `myst_parser`"
    } else {
        ""
    };
    format!(
        "{} has no document for the library, so its `srcs` match nothing, which Bazel \
         refuses{reason}",
        path.display()
    )
}

/// `path`, and the line in it when it is known.
fn place(path: &Path, line: Option<u32>) -> String {
    match line {
        Some(line) => format!("{}:{line}", path.display()),
        None => path.display().to_string(),
    }
}

/// The first of `documents` by their paths, and how many more there are.
fn named(documents: &[PathBuf]) -> String {
    let shown: Vec<String> = documents
        .iter()
        .take(NAMED_DOCUMENTS)
        .map(|path| path.display().to_string())
        .collect();
    let shown = shown.join(", ");
    match documents.len().saturating_sub(NAMED_DOCUMENTS) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_outside_message_gives_the_label_or_else_says_to_change_the_path() {
        // Given
        let label = ExportedFile {
            package: "assets".to_string(),
            name: "a.png".to_string(),
        };
        let message = |label| outside_message(Path::new("/w/assets/a.png"), label);

        // When
        let (labelled, refused) = (message(Some(&label)), message(None));

        // Then
        assert!(labelled.contains("`//assets:a.png`"), "{labelled}");
        assert!(
            labelled.contains("exports_files([\"a.png\"])"),
            "{labelled}"
        );
        assert!(
            refused.contains("/w/assets/a.png")
                && refused.contains("change the path in the document"),
            "{refused}"
        );
    }

    #[test]
    fn test_of_conf_leaves_out_what_another_finding_says() {
        // Given
        let conf = Path::new("/x/conf.py");
        let finding = |code| {
            MigrationFinding::of_conf(conf, &Diagnostic::without_span(code, "`a` is wrong"))
                .map(|finding| finding.message())
        };

        // When / Then
        assert_eq!(finding(DiagnosticCode::ConfInventoryUnreadable), None);
        assert_eq!(
            finding(DiagnosticCode::ConfInvalidValue).as_deref(),
            Some("/x/conf.py: `a` is wrong")
        );
        let unread = finding(DiagnosticCode::ConfUnreadSetting).expect("a finding");
        assert!(unread.contains("--python"), "{unread}");
    }

    #[test]
    fn test_no_documents_says_why_markdown_is_left_out() {
        // When / Then
        assert!(no_documents(Path::new("/x"), false).ends_with("which Bazel refuses"));
        assert!(no_documents(Path::new("/x"), true).ends_with("with `myst_parser`"));
    }

    #[test]
    fn test_place_names_the_line_when_it_is_known() {
        // When / Then
        assert_eq!(place(Path::new("/x/conf.py"), Some(3)), "/x/conf.py:3");
        assert_eq!(place(Path::new("/x/conf.py"), None), "/x/conf.py");
    }

    #[test]
    fn test_named_counts_what_it_does_not_name() {
        // Given
        let documents = |count: usize| -> Vec<PathBuf> {
            (0..count).map(|it| PathBuf::from(it.to_string())).collect()
        };

        // When / Then
        assert_eq!(named(&documents(3)), "0, 1, 2");
        assert_eq!(named(&documents(5)), "0, 1, 2 and 2 more");
    }

    #[test]
    fn test_a_finding_serializes_with_its_kind_and_fields() {
        // Given
        let finding = MigrationFinding::OutsideSourceRoot {
            path: PathBuf::from("/x/a.txt"),
            label: None,
        };

        // When
        let json = serde_json::to_value(&finding).unwrap();

        // Then
        assert_eq!(
            json,
            serde_json::json!({
                "kind": "outside-source-root",
                "path": "/x/a.txt",
            })
        );
    }

    #[test]
    fn test_message_names_what_to_do() {
        // When / Then
        assert!(
            MigrationFinding::Inventory {
                name: "python".to_string(),
                base_url: "https://docs.python.org/3".to_string(),
            }
            .message()
            .contains("rinx_inventory")
        );
        assert!(
            MigrationFinding::UnreadSetting {
                setting: "version".to_string(),
                path: PathBuf::from("/x/conf.py"),
                line: Some(2),
                is_item: false,
            }
            .message()
            .starts_with("/x/conf.py:2: `version`")
        );
        assert!(
            MigrationFinding::EnabledTypes {
                types: vec!["py:*".to_string(), "std:term".to_string()],
                path: PathBuf::from("/x/conf.py"),
                line: Some(2),
            }
            .message()
            .starts_with(
                "/x/conf.py:2: `intersphinx_disabled_reftypes` has 'py:*', 'std:term', but"
            )
        );
        assert!(
            MigrationFinding::UnreadSetting {
                setting: "modindex_common_prefix".to_string(),
                path: PathBuf::from("/x/conf.py"),
                line: Some(2),
                is_item: true,
            }
            .message()
            .starts_with("/x/conf.py:2: this item of `modindex_common_prefix`")
        );
        let taken = MigrationFinding::SearchPageTaken {
            path: PathBuf::from("/x/search.rst"),
        }
        .message();
        assert!(taken.starts_with("/x/search.rst is written to search.html"));
        assert!(taken.contains("`search = False`"), "{taken}");
    }
}
