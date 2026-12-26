//! The `myst_*` settings of a `conf.py` as those of the `[myst]` table
//! (ADR-054 §10).
//!
//! [`rinx_parser::read_myst_settings`] reads the settings of either file. What
//! is left to do here is to say what a Python literal is to it. The result is
//! the project's parse configuration, which the server parses with and which
//! `rinx init` writes to a `rinx_parser.toml`
//! ([`rinx_parser::MystConfig::to_table`]), so that both read a `conf.py`
//! alike.

use rinx_parser::{MystSetting, MystSettingValue};
use rinx_pyconf::{Span, Value, ValueKind};
use rinx_template::TemplateValue;

/// The extension that reads Markdown.
pub(crate) const MYST_PARSER: &str = "myst_parser";

/// What it is called in `source_suffix`: `MystParser.supported`.
pub(crate) const MARKDOWN_FILETYPES: [&str; 3] = ["markdown", "md", "myst"];

/// What the settings of MyST-Parser start with in a `conf.py`.
pub(crate) const MYST_PREFIX: &str = "myst_";

/// The name of the setting `name` of MyST-Parser in a `conf.py`.
#[must_use]
pub(crate) fn conf_name(name: &str) -> String {
    format!("{MYST_PREFIX}{name}")
}

/// The literal `value` as a setting, each part with where it was written.
#[must_use]
pub(crate) fn myst_setting(value: &Value) -> MystSetting<Span> {
    let all = |items: &[Value]| items.iter().map(myst_setting).collect();
    let setting = match &value.kind {
        ValueKind::None => MystSettingValue::Null,
        ValueKind::Bool(flag) => MystSettingValue::Flag(*flag),
        ValueKind::Int(number) => MystSettingValue::Number(number.to_string()),
        ValueKind::Float(_) => MystSettingValue::Other,
        ValueKind::Str(text) => MystSettingValue::Text(text.clone()),
        ValueKind::List(items) | ValueKind::Tuple(items) => MystSettingValue::List(all(items)),
        ValueKind::Set(items) => MystSettingValue::Names(all(items)),
        ValueKind::Dict(entries) => {
            let pairs = entries.iter();
            let pairs = pairs.map(|(key, value)| (myst_setting(key), Some(template_value(value))));
            MystSettingValue::Mapping(pairs.collect())
        }
    };
    MystSetting {
        value: setting,
        place: value.span,
    }
}

/// The literal `value` as an expression has it.
///
/// A tuple and a set become lists, which is what an expression can tell of them
/// save for the brackets a page would show.
///
/// It goes as deep as the literal, which is bounded when it is read.
fn template_value(value: &Value) -> TemplateValue {
    match &value.kind {
        ValueKind::None => TemplateValue::none(),
        ValueKind::Bool(flag) => (*flag).into(),
        ValueKind::Int(number) => TemplateValue::integer(&number.to_string()),
        ValueKind::Float(number) => (*number).into(),
        ValueKind::Str(text) => text.as_str().into(),
        ValueKind::List(items) | ValueKind::Tuple(items) | ValueKind::Set(items) => {
            TemplateValue::list(items.iter().map(template_value).collect())
        }
        ValueKind::Dict(entries) => {
            let pairs = entries.iter();
            let pairs = pairs.map(|(key, value)| (template_value(key), template_value(value)));
            TemplateValue::mapping(pairs.collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::sphinx_conf::{ConfReading, read_sphinx_conf};
    use rinx_parser::{MystConfig, load_parser_config};
    use rinx_pyconf::{BoundValue, read_module};

    /// The literal `text` spells.
    fn literal(text: &str) -> Value {
        let module = read_module(&format!("x = {text}\n"));
        match &module.binding("x").expect("a binding").value {
            BoundValue::Literal(value) => value.clone(),
            other => panic!("no literal: {other:?}"),
        }
    }

    /// What reading a project of MyST-Parser with the lines `text` found.
    fn reading(text: &str) -> ConfReading {
        read_sphinx_conf(&format!("extensions = ['myst_parser']\n{text}\n"))
    }

    /// Its settings, and each finding with its line and column.
    fn myst(text: &str) -> (MystConfig, Vec<(String, u32, u32)>) {
        let reading = reading(text);
        let findings = reading.findings.into_iter().map(|finding| {
            let start = finding.span.expect("a place").start;
            (finding.message, start.line, start.column)
        });
        (reading.settings.parse.config.myst, findings.collect())
    }

    /// The configuration of a `[myst]` table that holds `text`.
    fn table(text: &str) -> MystConfig {
        load_parser_config(&format!("[myst]\n{text}"))
            .expect("valid settings")
            .myst
    }

    #[test]
    fn test_each_kind_of_literal_is_a_setting() {
        // Given / When
        let kinds = ["None", "True", "3", "1.5", "'a'"].map(|it| myst_setting(&literal(it)).value);

        // Then
        assert_eq!(
            kinds,
            [
                MystSettingValue::Null,
                MystSettingValue::Flag(true),
                MystSettingValue::Number("3".to_string()),
                MystSettingValue::Other,
                MystSettingValue::Text("a".to_string()),
            ]
        );
        assert_eq!(conf_name("url_schemes"), "myst_url_schemes");
    }

    #[test]
    fn test_template_value_keeps_the_types_of_python() {
        // Given
        let written = literal("{'a': [None, True, 1, 1.5], 2: ('x', {'y'})}");

        // When
        let value = template_value(&written);

        // Then
        let list = TemplateValue::list;
        let first = vec![
            TemplateValue::none(),
            true.into(),
            TemplateValue::integer("1"),
            1.5.into(),
        ];
        let second = vec!["x".into(), list(vec!["y".into()])];
        assert_eq!(
            value,
            TemplateValue::mapping(vec![
                ("a".into(), list(first)),
                (TemplateValue::integer("2"), list(second)),
            ])
        );
    }

    #[test]
    fn test_conf_py_says_what_the_table_says() {
        // Given
        let cases = [
            (
                "enable_extensions = ['deflist', 'substitution']",
                "['deflist', 'substitution']",
            ),
            (
                "enable_extensions = ['deflist', 'substitution']",
                "{'substitution', 'deflist'}",
            ),
            (
                "enable_extensions = ['deflist', 'substitution']",
                "('deflist', 'substitution')",
            ),
            ("fence_as_directive = ['mermaid']", "{'mermaid'}"),
            ("fence_as_directive = ['mermaid']", "['mermaid']"),
            ("url_schemes = ['http', 'https']", "('http', 'https')"),
            (
                "url_schemes = { http = {}, wiki = { url = 'w' }, gh = 'g' }",
                "{'http': None, 'wiki': {'url': 'w'}, 'gh': 'g'}",
            ),
            ("sub_delimiters = ['|', '|']", "('|', '|')"),
            ("heading_slug_func = 'gitlab'", "'gitlab'"),
            ("", "None # heading_slug_func"),
            ("heading_anchors = 3", "3"),
            ("dmath_double_inline = true", "True"),
            (
                "substitutions = { a = 1, b = [1.5, 'x'], c = { d = true } }",
                "{'a': 1, 'b': (1.5, 'x'), 'c': {'d': True}}",
            ),
        ];

        for (toml, python) in cases {
            // When
            let name = toml.split(" =").next().filter(|name| !name.is_empty());
            let name = conf_name(name.unwrap_or("heading_slug_func"));
            let (config, findings) = myst(&format!("{name} = {python}"));

            // Then
            assert_eq!(findings, [], "{python}");
            assert_eq!(config, table(toml), "{python}");
        }
    }

    #[test]
    fn test_what_rinx_refuses_is_reported_where_it_stands_and_the_rest_applies() {
        // Given
        let text = "myst_enable_extensions = [\n    'deflist',\n    'fieldlist',\n]\n\
            myst_words_per_minute = fast()\n\
            myst_heading_slug_func = 'mine.slug'\n\
            myst_heading_anchors = '3'\n\
            myst_title_to_header = True";

        // When
        let (config, findings) = myst(text);

        // Then
        assert_eq!(
            config,
            table("enable_extensions = ['deflist']\ntitle_to_header = true")
        );
        let starts = [
            ("`myst_enable_extensions` names `fieldlist`, which", 4, 5),
            ("`myst_words_per_minute` is not supported by rinx", 6, 1),
            ("`myst_heading_slug_func` takes one of", 7, 26),
            ("`myst_heading_anchors` takes a number", 8, 24),
        ];
        assert_eq!(findings.len(), starts.len(), "{findings:?}");
        for ((message, line, column), start) in findings.iter().zip(starts) {
            assert!(message.starts_with(start.0), "{message}");
            assert_eq!((*line, *column), (start.1, start.2), "{message}");
        }
    }

    #[test]
    fn test_what_cannot_be_read_stays_at_its_default() {
        // Given
        let text = "def slug(title): return title\n\
            myst_heading_slug_func = slug\n\
            myst_substitutions = {'version': release}\n\
            myst_enable_extensions = ['deflist']\n\
            myst_enable_extensions.append('tasklist')";

        // When
        let (config, findings) = myst(text);

        // Then
        assert_eq!(config, table("enable_extensions = ['deflist']"));
        let lines: Vec<u32> = findings.iter().map(|(_, line, _)| *line).collect();
        assert_eq!(lines, [3, 4, 6]);
        assert!(
            findings[0]
                .0
                .contains("`myst_heading_slug_func` is not a literal")
        );
    }

    #[test]
    fn test_a_project_without_myst_parser_has_no_such_settings() {
        // Given
        let text = "extensions = ['sphinx.ext.math']\nmyst_heading_anchors = 3\n\
            myst_words_per_minute = 1\n";

        // When
        let reading = read_sphinx_conf(text);

        // Then
        assert_eq!(reading.findings, []);
        assert_eq!(reading.settings.parse.config.myst, MystConfig::default());
    }

    #[test]
    fn test_extensions_that_cannot_be_read_leave_it_to_the_suffixes() {
        // Given
        let cases = [
            ("extensions = found()", "'markdown'", true),
            ("extensions = []; extensions.append(x)", "'myst'", true),
            ("from shared import *", "'md'", true),
            ("extensions = found()", "'restructuredtext'", false),
            ("extensions = []", "'markdown'", false),
            ("", "'markdown'", false),
        ];

        for (extensions, filetype, is_read) in cases {
            // When
            let text = format!(
                "{extensions}\nsource_suffix = {{'.md': {filetype}}}\nmyst_heading_anchors = 2\n"
            );
            let config = read_sphinx_conf(&text).settings.parse.config.myst;

            // Then
            assert_eq!(config != MystConfig::default(), is_read, "{text}");
        }
    }

    #[test]
    fn test_a_migration_is_told_what_is_left_out() {
        // Given / When
        let reading = reading("myst_gfm_only = True\nmyst_heading_anchors = depth()");

        // Then
        let facts = reading.settings.conf_facts.expect("facts");
        assert_eq!(facts.unread, ["myst_heading_anchors"]);
        assert_eq!(facts.refused_myst.len(), 1);
        assert!(facts.refused_myst[0].starts_with("`myst_gfm_only` is not supported by rinx"));
    }
}
