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
use rinx_pyconf::{EntryValue, Span, Value, ValueKind};
use rinx_template::{Moment, TemplateValue, TimeOfDay};

/// The extension that reads Markdown.
pub(crate) const MYST_PARSER: &str = "myst_parser";

/// MyST-NB, which extends it: it reads `.md` files as Markdown too, with the same
/// settings, and notebooks besides.
pub(crate) const MYST_NB: &str = "myst_nb";

/// The extensions with which a project has Markdown.
pub(crate) const MARKDOWN_EXTENSIONS: [&str; 2] = [MYST_PARSER, MYST_NB];

/// What Markdown is called in `source_suffix`: `MystParser.supported`, and the
/// one that MyST-NB adds.
pub(crate) const MARKDOWN_FILETYPES: [&str; 4] = ["markdown", "md", "myst", "myst-nb"];

/// The end of the names of notebooks, which MyST-NB reads under the name it has
/// for Markdown.
pub(crate) const NOTEBOOK_SUFFIX: &str = ".ipynb";

/// Sphinx's setting with the names of warnings that are not to be shown, those of
/// MyST-Parser among them.
pub(crate) const SUPPRESSED_WARNINGS: &str = "suppress_warnings";

/// Whether `warning`, in [`SUPPRESSED_WARNINGS`], is one of MyST-Parser's or
/// MyST-NB's.
#[must_use]
pub(crate) fn is_myst_warning(warning: &str) -> bool {
    matches!(warning.split('.').next(), Some("myst" | "mystnb"))
}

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

/// The `myst_substitutions` with `entries`, some of which are no literals: those
/// that could be read, and the keys of the others.
///
/// A date is read only if `is_repr`, so that Python itself wrote the entries: in
/// a `conf.py`, `datetime.date` may be anything.
pub(crate) fn readable_substitutions(
    entries: &[(Value, EntryValue)],
    is_repr: bool,
) -> (MystSettingValue<Span>, Vec<&Value>) {
    let mut unread = Vec::new();
    let mut pairs = Vec::new();
    for (key, value) in entries {
        let value = match value {
            EntryValue::Literal(value) => Some(template_value(value)),
            EntryValue::Call { name, arguments } if is_repr => {
                moment(name, arguments).map(TemplateValue::from)
            }
            EntryValue::Call { .. } | EntryValue::Unread => None,
        };
        if value.is_none() && key.as_str().is_some() {
            unread.push(key);
        } else {
            pairs.push((myst_setting(key), value));
        }
    }
    (MystSettingValue::Mapping(pairs), unread)
}

/// The date that calling `name` with `arguments` gives, as `repr` writes one
/// without a time zone.
fn moment(name: &str, arguments: &[Value]) -> Option<Moment> {
    let numbers: Option<Vec<u32>> = arguments
        .iter()
        .map(|argument| match argument.kind {
            ValueKind::Int(number) => u32::try_from(number).ok(),
            _ => None,
        })
        .collect();
    let numbers = numbers?;
    let (&[year, month, day], time) = numbers.split_first_chunk()?;
    let time = match (name, time) {
        ("datetime.date", []) => None,
        ("datetime.datetime", [hour, minute, rest @ ..]) if rest.len() <= 2 => Some(TimeOfDay {
            hour: *hour,
            minute: *minute,
            second: rest.first().copied().unwrap_or_default(),
            microsecond: rest.get(1).copied().unwrap_or_default(),
            offset: None,
        }),
        _ => return None,
    };
    Some(Moment {
        year,
        month,
        day,
        time,
    })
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
            myst_substitutions = load()\n\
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
    fn test_one_substitution_that_cannot_be_read_leaves_the_others() {
        // Given
        let text = "myst_substitutions = {\n    'w': 'x',\n    'v': release,\n    \
                    'n': 100000000000000000000,\n    'd': datetime.date(2026, 1, 2),\n    \
                    3: release,\n}";

        // When
        let (mut config, findings) = myst(text);

        // Then
        let unread = std::mem::take(&mut config.unread_substitutions);
        assert_eq!(unread.into_iter().collect::<Vec<_>>(), ["d", "n", "v"]);
        assert_eq!(config, table("substitutions = { w = 'x' }"));
        let places: Vec<_> = findings.iter().map(|(_, line, _)| *line).collect();
        assert_eq!(places, [4, 5, 6, 7], "{findings:?}");
        assert_eq!(
            findings[0].0,
            "rinx cannot read the value of `v` in `myst_substitutions`, so a page that uses it \
             shows the substitution as written"
        );
        assert!(findings[3].0.contains("a name that is no text"));
    }

    #[test]
    fn test_moment_reads_what_repr_writes() {
        // Given
        let read = |name: &str, arguments: &str| {
            let arguments = literal(arguments);
            moment(name, arguments.as_sequence().expect("a tuple")).map(|it| it.iso_format(' '))
        };
        let (date, time) = ("datetime.date", "datetime.datetime");

        // When / Then
        let is = |text: &str| Some(text.to_string());
        assert_eq!(read(date, "(2026, 1, 2)"), is("2026-01-02"));
        assert_eq!(read(time, "(2026, 1, 2, 3, 4)"), is("2026-01-02 03:04:00"));
        assert_eq!(
            read(time, "(2026, 1, 2, 3, 4, 5, 6)"),
            is("2026-01-02 03:04:05.000006")
        );
        for (name, arguments) in [
            (date, "(2026, 1)"),
            (date, "(2026, 1, 2, 3)"),
            (date, "(2026, 1, 'x')"),
            (time, "(2026, 1, 2)"),
            (time, "(2026, 1, 2, 3, 4, 5, 6, 7)"),
            ("Date", "(2026, 1, 2)"),
        ] {
            assert_eq!(read(name, arguments), None, "{name}{arguments}");
        }
    }

    #[test]
    fn test_a_refused_setting_at_its_default_is_not_reported() {
        // Given
        let quiet = "myst_commonmark_only = False\nmyst_ref_domains = None\nmyst_html_meta = {}\n\
            myst_suppress_warnings = []\nmyst_footnote_sort = True";
        let changed = "myst_html_meta = {}\nmyst_html_meta['a'] = 'b'\nmyst_footnote_sort = False";

        // When / Then
        assert_eq!(myst(quiet).1, []);
        let lines: Vec<_> = myst(changed).1.iter().map(|(_, line, _)| *line).collect();
        assert_eq!(lines, [2, 4]);
    }

    #[test]
    fn test_warnings_that_are_suppressed_by_name_are_reported() {
        // Given
        let text =
            "suppress_warnings = ['ref.python', 'myst.header', 'mystnb.x', 'myst', 'mysterious']";

        // When
        let (_, findings) = myst(text);

        // Then
        let starts: Vec<_> = findings
            .iter()
            .map(|(text, ..)| text.split(", ").next())
            .collect();
        assert_eq!(
            starts,
            ["myst.header", "mystnb.x", "myst"]
                .map(|name| Some(format!("`suppress_warnings` names `{name}`")))
                .iter()
                .map(|it| it.as_deref())
                .collect::<Vec<_>>()
        );
        assert_eq!(myst("suppress_warnings = found()").1, []);
        let without = read_sphinx_conf("suppress_warnings = ['myst.header']\n");
        assert_eq!(without.findings, []);
    }

    #[test]
    fn test_myst_nb_reads_markdown_and_says_what_it_does_not_have() {
        // Given
        let text = "extensions = [\n    'myst_nb',\n]\nmyst_heading_anchors = 2\n";

        // When
        let reading = read_sphinx_conf(text);

        // Then
        assert_eq!(
            reading.settings.parse.config.myst,
            table("heading_anchors = 2")
        );
        assert_eq!(reading.settings.source_suffixes.len(), 2);
        let [finding] = &reading.findings[..] else {
            panic!("one finding: {:?}", reading.findings);
        };
        assert_eq!(finding.span.map(|span| span.start.line), Some(2));
        assert!(finding.message.contains("runs no code cells"));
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
}
