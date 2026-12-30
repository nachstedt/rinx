//! Naming the parts of a `conf.py` that change the site and that rinx does not
//! have.

use std::fs;
use std::path::Path;

use rinx_pyconf::{BoundValue, ModuleReading};
use serde::Serialize;

use super::finding::MigrationFinding;
use super::plan::line_of;
use crate::project::{ConfFacts, ExtensionProfiles, LeftOutSetting, SETUP};

/// A part of a `conf.py` that rinx does not have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "part", rename_all = "kebab-case")]
pub enum LeftOutPart {
    Setting {
        setting: String,
        /// What does something similar in rinx.
        instead: Option<String>,
    },
    /// An extension that rinx does not know, or that does what the site `lacks`.
    Extension {
        extension: String,
        lacks: Option<String>,
    },
    /// The function that Sphinx calls with the application.
    Setup,
}

impl LeftOutPart {
    /// What the site is built without.
    pub(super) fn message(&self) -> String {
        match self {
            Self::Setting { setting, instead } => {
                let instead = instead
                    .as_ref()
                    .map_or_else(String::new, |instead| format!("; {instead}"));
                format!("rinx has no `{setting}`, so the site is built without it{instead}")
            }
            Self::Extension {
                extension,
                lacks: Some(lacks),
            } => format!("rinx does not do what `{extension}` does, so the site lacks {lacks}"),
            Self::Extension {
                extension,
                lacks: None,
            } => format!(
                "rinx does not know the extension `{extension}`, so the site is built without \
                 what it does"
            ),
            Self::Setup => "rinx does not run `setup()`, so the site is built without what it \
                 adds, such as scripts, stylesheets, directives and roles"
                .to_string(),
        }
    }
}

/// What of the `conf.py` at `conf` the site is built without, in the order of
/// `module`: the settings that `facts` has as left out, those of `extensions`
/// that rinx does not know or do, and `setup()`.
pub(super) fn left_out_findings(
    conf: &Path,
    facts: &ConfFacts,
    extensions: &[(&str, bool)],
    module: &ModuleReading,
) -> Vec<MigrationFinding> {
    let root = conf.parent().unwrap_or(conf);
    let changes_the_site = |setting: &&LeftOutSetting| match &setting.directories {
        Some(directories) => directories.iter().any(|it| holds_a_file(&root.join(it))),
        None => true,
    };
    let settings = facts.left_out.iter().filter(changes_the_site).map(|it| {
        let part = LeftOutPart::Setting {
            setting: it.name.clone(),
            instead: it.instead.clone(),
        };
        (line_of(module, &it.name), part)
    });
    let extensions = extensions.iter().filter_map(|(name, is_known)| {
        let profile = ExtensionProfiles::known().get(name);
        let lacks = profile.and_then(|profile| profile.lacks.clone());
        let part = LeftOutPart::Extension {
            extension: (*name).to_string(),
            lacks,
        };
        let is_covered = *is_known && matches!(part, LeftOutPart::Extension { lacks: None, .. });
        (!is_covered).then(|| (line_of_extension(module, name), part))
    });
    let setup = facts
        .has_setup
        .then(|| (line_of(module, SETUP), LeftOutPart::Setup));
    let mut parts: Vec<_> = settings.chain(extensions).chain(setup).collect();
    parts.sort_by_key(|(line, _)| *line);
    let finding = |(line, part)| MigrationFinding::LeftOut {
        path: conf.to_path_buf(),
        line,
        part,
    };
    parts.into_iter().map(finding).collect()
}

/// The line on which `module`, a `conf.py`, lists the extension `name`, or else
/// binds `extensions`.
fn line_of_extension(module: &ModuleReading, name: &str) -> Option<u32> {
    let listed = match &module.binding("extensions")?.value {
        BoundValue::Literal(value) => value.as_sequence(),
        _ => None,
    };
    let item = listed
        .unwrap_or_default()
        .iter()
        .find(|item| item.as_str() == Some(name));
    item.map_or_else(
        || line_of(module, "extensions"),
        |item| u32::try_from(item.span.start.line).ok(),
    )
}

/// Whether `path` is a file, or a directory with one somewhere in it, but for
/// hidden ones, as the `.gitkeep` of a directory with nothing else.
fn holds_a_file(path: &Path) -> bool {
    let Ok(entries) = fs::read_dir(path) else {
        return path.is_file();
    };
    entries.flatten().any(|entry| {
        let is_hidden = entry.file_name().to_string_lossy().starts_with('.');
        // A link to a directory may lead back here.
        let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
        !is_hidden && (is_link || holds_a_file(&entry.path()))
    })
}

#[cfg(test)]
mod tests {
    use super::super::test_support::temp_tree;
    use super::*;
    use rinx_pyconf::read_module;

    #[test]
    fn test_message_says_what_the_site_is_built_without() {
        // Given
        let setting = |instead: Option<&str>| {
            LeftOutPart::Setting {
                setting: "html_theme".to_string(),
                instead: instead.map(str::to_string),
            }
            .message()
        };

        // When / Then
        assert_eq!(
            setting(Some("use `css`")),
            "rinx has no `html_theme`, so the site is built without it; use `css`"
        );
        assert!(setting(None).ends_with("without it"));
        assert!(LeftOutPart::Setup.message().contains("`setup()`"));
    }

    #[test]
    fn test_a_left_out_part_serializes_beside_its_place() {
        // Given
        let finding = MigrationFinding::LeftOut {
            path: "/x/conf.py".into(),
            line: Some(2),
            part: LeftOutPart::Setup,
        };

        // When
        let json = serde_json::to_value(&finding).unwrap();

        // Then
        assert_eq!(
            json,
            serde_json::json!({
                "kind": "left-out", "path": "/x/conf.py", "line": 2, "part": "setup"
            })
        );
    }

    #[test]
    fn test_left_out_findings_name_each_line_in_order() {
        // Given
        let text = "def setup(app):\n    pass\nextensions = [\n    'sphinx.ext.mathjax',\n    \
                    'my_ext',\n    'sphinx_copybutton',\n]\nhtml_title = 'x'\n";
        let settings = crate::project::read_sphinx_conf(text).settings;
        let facts = settings.conf_facts.clone().expect("facts");

        // When
        let findings = left_out_findings(
            Path::new("/x/conf.py"),
            &facts,
            &settings.strictness.declared_extensions(),
            &read_module(text),
        );

        // Then
        let messages: Vec<String> = findings.iter().map(MigrationFinding::message).collect();
        let expected = [":1: rinx does not run `setup()`", ":5: ", ":6: ", ":8: "];
        assert_eq!(messages.len(), expected.len(), "{messages:?}");
        for (message, start) in messages.iter().zip(expected) {
            assert!(
                message.starts_with(&format!("/x/conf.py{start}")),
                "{message}"
            );
        }
        assert!(messages[2].ends_with("a button that copies a code block"));
    }

    #[test]
    fn test_left_out_findings_name_what_githubpages_writes() {
        // Given
        let module = read_module("extensions = ['sphinx.ext.githubpages']\n");

        // When
        let findings = left_out_findings(
            Path::new("/x/conf.py"),
            &ConfFacts::default(),
            &[("sphinx.ext.githubpages", true)],
            &module,
        );

        // Then
        assert_eq!(findings.len(), 1);
        assert!(findings[0].message().contains(".nojekyll"));
    }

    #[test]
    fn test_line_of_extension_is_that_of_the_list_where_the_name_is_not_seen() {
        // Given
        let module = read_module("\nextensions = ['a',\n  'b']\nextensions.append('c')\n");

        // When / Then
        assert_eq!(line_of_extension(&module, "b"), Some(3));
        assert_eq!(line_of_extension(&module, "c"), Some(2));
        assert_eq!(line_of_extension(&read_module(""), "c"), None);
    }

    #[test]
    fn test_holds_a_file_looks_past_empty_directories_and_hidden_files() {
        // Given
        let root = temp_tree(
            "holds_a_file",
            &[("empty/.gitkeep", ""), ("full/js/a.js", "")],
        );

        // When / Then
        assert!(!holds_a_file(&root.join("empty")));
        assert!(!holds_a_file(&root.join("missing")));
        assert!(holds_a_file(&root.join("full")));
        assert!(holds_a_file(&root.join("full/js/a.js")));
    }
}
