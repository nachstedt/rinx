//! The settings of a `conf.py` that change the site Sphinx builds and that
//! rinx does not have, which a migration names rather than drops in silence
//! (ADR-049).
//!
//! The table is data — `left_out_settings.toml`, compiled in. A setting rinx
//! learns to read leaves it: a test holds the two apart.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use rinx_pyconf::{BoundValue, ModuleReading, Value, ValueKind};
use serde::Deserialize;

use super::conf_eval::ExecutedValue;
use super::conf_facts::ExecutedValues;

/// The table this server was built with.
const KNOWN_SETTINGS: &str = include_str!("left_out_settings.toml");

/// The function of a `conf.py` that Sphinx calls with the application.
pub(crate) const SETUP: &str = "setup";

/// One setting that rinx does not have.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct UnsupportedSetting {
    name: String,
    /// The values, besides `None`, with which it changes nothing.
    #[serde(default)]
    defaults: Vec<toml::Value>,
    /// Whether it lists directories, which change nothing while empty.
    #[serde(default)]
    is_directories: bool,
    /// The setting that, being false, keeps it off the site.
    turned_off_by: Option<String>,
    /// What does something similar in rinx.
    instead: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnsupportedSettings {
    setting: Vec<UnsupportedSetting>,
}

static KNOWN: LazyLock<Vec<UnsupportedSetting>> = LazyLock::new(|| {
    load_unsupported_settings(KNOWN_SETTINGS)
        .unwrap_or_else(|error| panic!("left_out_settings.toml: {error}"))
});

/// The settings that `text`, a table of them, lists, each once.
fn load_unsupported_settings(text: &str) -> Result<Vec<UnsupportedSetting>, String> {
    let table: UnsupportedSettings = toml::from_str(text).map_err(|error| error.to_string())?;
    let mut seen = BTreeSet::new();
    match table.setting.iter().find(|it| !seen.insert(&it.name)) {
        Some(twice) => Err(format!("`{}` is listed twice", twice.name)),
        None => Ok(table.setting),
    }
}

/// A setting that `conf.py` binds to something else than its default, and that
/// rinx does not have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOutSetting {
    pub name: String,
    /// The directories it lists, if that is what it does: only one with a file
    /// in it changes the site.
    pub directories: Option<Vec<String>>,
    /// What does something similar in rinx.
    pub instead: Option<String>,
}

/// The names a run of `conf.py` is asked for to tell what a migration leaves
/// out.
pub(crate) fn left_out_names() -> impl Iterator<Item = &'static str> {
    let switches: BTreeSet<&str> = KNOWN
        .iter()
        .filter_map(|setting| setting.turned_off_by.as_deref())
        .collect();
    KNOWN
        .iter()
        .map(|setting| setting.name.as_str())
        .chain(switches)
        .chain([SETUP])
}

/// Each setting that `module`, a `conf.py`, changes from its default and rinx
/// does not have, in the table's order: as `executed` has it, if it was run.
pub(crate) fn left_out_settings(
    module: &ModuleReading,
    executed: Option<&ExecutedValues>,
) -> Vec<LeftOutSetting> {
    let is_off = |name: &String| {
        let switch = bound_value(module, executed, name);
        matches!(switch, Some(Bound::Known(value)) if value.kind == ValueKind::Bool(false))
    };
    KNOWN
        .iter()
        .filter(|setting| !setting.turned_off_by.as_ref().is_some_and(is_off))
        .filter_map(|setting| {
            let bound = bound_value(module, executed, &setting.name)?;
            let directories = match (setting.is_directories, bound) {
                (false, _) => None,
                (true, Bound::Known(value)) => Some(strings(value)),
                // Which the server reports, since it reads these itself.
                (true, Bound::Unknown) => return None,
            };
            let is_default = matches!(bound, Bound::Known(value) if setting.is_default(value));
            (!is_default).then(|| LeftOutSetting {
                name: setting.name.clone(),
                directories,
                instead: setting.instead.clone(),
            })
        })
        .collect()
}

/// Whether `module`, a `conf.py`, has a `setup()` for Sphinx to call.
pub(crate) fn defines_setup(module: &ModuleReading, executed: Option<&ExecutedValues>) -> bool {
    bound_value(module, executed, SETUP).is_some()
}

/// What a name is bound to.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Bound<'a> {
    /// This value, for certain.
    Known(&'a Value),
    /// A value that reading `conf.py`, or running it, does not tell.
    Unknown,
}

/// What `name` is bound to, if it is.
fn bound_value<'a>(
    module: &'a ModuleReading,
    executed: Option<&'a ExecutedValues>,
    name: &str,
) -> Option<Bound<'a>> {
    if let Some(executed) = executed {
        return Some(match executed.get(name)? {
            ExecutedValue::Literal(value) => Bound::Known(value),
            ExecutedValue::Unrepresentable(_) => Bound::Unknown,
        });
    }
    let binding = module.binding(name)?;
    Some(match &binding.value {
        BoundValue::Literal(value) if binding.modifications.is_empty() => Bound::Known(value),
        _ => Bound::Unknown,
    })
}

/// The strings `value` lists.
fn strings(value: &Value) -> Vec<String> {
    let items = value.as_sequence().unwrap_or_default().iter();
    items
        .filter_map(|item| item.as_str().map(str::to_string))
        .collect()
}

impl UnsupportedSetting {
    /// Whether `value` leaves the site as it is without the setting.
    fn is_default(&self, value: &Value) -> bool {
        value.kind == ValueKind::None || self.defaults.iter().any(|it| is_same(value, it))
    }
}

/// Whether the Python literal `value` is `default`, in whatever order a dict has
/// its entries.
fn is_same(value: &Value, default: &toml::Value) -> bool {
    match (&value.kind, default) {
        (ValueKind::Bool(value), toml::Value::Boolean(default)) => value == default,
        (ValueKind::Str(value), toml::Value::String(default)) => value == default,
        (
            ValueKind::List(items) | ValueKind::Tuple(items) | ValueKind::Set(items),
            toml::Value::Array(default),
        ) => {
            items.len() == default.len()
                && items
                    .iter()
                    .zip(default)
                    .all(|(item, it)| is_same(item, it))
        }
        (ValueKind::Dict(entries), toml::Value::Table(default)) => {
            entries.len() == default.len()
                && entries.iter().all(|(key, item)| {
                    let expected = key.as_str().and_then(|key| default.get(key));
                    expected.is_some_and(|it| is_same(item, it))
                })
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::super::conf_eval::{conf_settings, executed_value_for_tests, served_settings};
    use super::super::conf_facts::MIGRATION_SETTINGS;
    use super::*;
    use rinx_pyconf::read_module;

    fn names(text: &str) -> Vec<String> {
        left_out_settings(&read_module(text), None)
            .into_iter()
            .map(|setting| setting.name)
            .collect()
    }

    #[test]
    fn test_the_known_table_lists_nothing_rinx_carries_over() {
        // Given — the server reads the directories only to exclude their files
        let read = served_settings();
        let is_read =
            |name: &String| read.contains(name) || MIGRATION_SETTINGS.contains(&name.as_str());

        // When
        let both: Vec<&str> = KNOWN
            .iter()
            .filter(|setting| !setting.is_directories && is_read(&setting.name))
            .map(|setting| setting.name.as_str())
            .collect();

        // Then
        assert!(both.is_empty(), "{both:?}");
    }

    #[test]
    fn test_load_unsupported_settings_refuses_a_name_listed_twice() {
        // Given
        let text = "[[setting]]\nname = \"a\"\n[[setting]]\nname = \"a\"\n";

        // When / Then
        assert_eq!(
            load_unsupported_settings(text),
            Err("`a` is listed twice".to_string())
        );
        assert!(load_unsupported_settings("[[setting]]\nnam = 1\n").is_err());
    }

    #[test]
    fn test_left_out_names_are_asked_of_a_run() {
        // Given
        let asked = conf_settings();

        // When / Then
        assert!(left_out_names().all(|name| asked.iter().any(|it| it == name)));
        assert!(left_out_names().any(|name| name == "setup"));
    }

    #[test]
    fn test_left_out_settings_are_those_set_to_something_else_than_the_default() {
        // Given
        let text = "html_title = 'Demo'\nhtml_theme = 'alabaster'\nhtml_logo = None\n\
                    html_context = {'a': find()}\nhtml_css_files = []\n\
                    html_theme_options = {}\nhtml_theme_options['x'] = 1\n\
                    html_permalinks = True\nhtml_use_index = False\n";

        // When / Then
        assert_eq!(
            names(text),
            [
                "html_theme_options",
                "html_context",
                "html_title",
                "html_use_index"
            ]
        );
    }

    #[test]
    fn test_left_out_settings_keep_quiet_about_what_changes_no_page() {
        // Given
        let text = "latex_elements = {'a': 'b'}\nepub_title = 'x'\nman_pages = [1]\n\
                    linkcheck_ignore = ['x']\nnitpicky = True\nhtml_show_sourcelink = False\n\
                    project = 'x'\nexclude_patterns = ['x']\non_rtd = True\n";

        // When / Then
        assert!(names(text).is_empty());
    }

    #[test]
    fn test_left_out_settings_take_an_empty_file_name_for_none() {
        // When / Then
        assert!(names("html_logo = ''\nhtml_favicon = ''\nhtml_style = ''\n").is_empty());
        assert_eq!(names("html_logo = 'a.png'\n"), ["html_logo"]);
    }

    #[test]
    fn test_left_out_settings_have_no_copyright_that_the_site_does_not_show() {
        // Given
        let copyright = "copyright = 'me'\nproject_copyright = 'me'\n";
        let with = |show: &str| names(&format!("{copyright}html_show_copyright = {show}\n"));

        // When / Then — what is computed may be true
        assert!(with("False").is_empty());
        assert_eq!(with("True"), ["copyright", "project_copyright"]);
        assert_eq!(with("find()"), ["copyright", "project_copyright"]);
        assert!(conf_settings().iter().any(|it| it == "html_show_copyright"));
    }

    #[test]
    fn test_left_out_settings_compare_the_excludes_of_smartquotes_with_the_default() {
        // Given
        let excludes = |languages: &str| {
            names(&format!(
                "smartquotes_excludes = {{'builders': ['man', 'text'], 'languages': {languages}}}\n"
            ))
        };

        // When / Then
        assert!(excludes("['ja', 'zh_CN', 'zh_TW']").is_empty());
        assert_eq!(excludes("['ja']"), ["smartquotes_excludes"]);
        assert_eq!(
            names("smartquotes_excludes = {}\n"),
            ["smartquotes_excludes"]
        );
    }

    #[test]
    fn test_left_out_settings_have_the_directories_they_list() {
        // Given
        let module = read_module("html_static_path = ['_static']\ntemplates_path = find()\n");

        // When
        let left_out = left_out_settings(&module, None);

        // Then — the server says itself that it cannot read the other
        assert_eq!(
            left_out,
            [LeftOutSetting {
                name: "html_static_path".to_string(),
                directories: Some(vec!["_static".to_string()]),
                instead: None,
            }]
        );
    }

    #[test]
    fn test_left_out_settings_and_setup_are_taken_from_a_run() {
        // Given
        let module = read_module("html_theme = theme()\nhtml_title = title()\n");
        let executed = ExecutedValues::from([
            (
                "html_theme".to_string(),
                executed_value_for_tests("'alabaster'"),
            ),
            (
                "html_title".to_string(),
                ExecutedValue::Unrepresentable("<object>".to_string()),
            ),
            (
                SETUP.to_string(),
                ExecutedValue::Unrepresentable("<function setup>".to_string()),
            ),
        ]);

        // When
        let left_out = left_out_settings(&module, Some(&executed));

        // Then
        assert_eq!(left_out.len(), 1);
        assert_eq!(left_out[0].name, "html_title");
        assert!(defines_setup(&module, Some(&executed)));
    }

    #[test]
    fn test_defines_setup_sees_the_function_of_the_module_alone() {
        // When / Then
        assert!(defines_setup(
            &read_module("def setup(app):\n    pass\n"),
            None
        ));
        assert!(!defines_setup(
            &read_module("class A:\n    def setup(self):\n        pass\n"),
            None
        ));
    }

    #[test]
    fn test_is_same_compares_a_literal_with_a_default() {
        // Given
        let is_default = |text: &str, default: toml::Value| {
            let module = read_module(&format!("a = {text}\n"));
            let Some(Bound::Known(value)) = bound_value(&module, None, "a") else {
                panic!("{text} is a literal");
            };
            is_same(value, &default)
        };

        // When / Then
        assert!(is_default("'.'", ".".into()));
        assert!(is_default("()", toml::Value::Array(Vec::new())));
        assert!(!is_default("['a']", toml::Value::Array(Vec::new())));
        assert!(!is_default("''", false.into()));
    }

    #[test]
    fn test_strings_are_those_of_the_list_alone() {
        // Given
        let module = read_module("a = ['x', 1]\n");

        // When
        let Some(Bound::Known(value)) = bound_value(&module, None, "a") else {
            panic!("a list is a literal");
        };

        // Then
        assert_eq!(strings(value), ["x"]);
    }
}
