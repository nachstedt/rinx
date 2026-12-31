//! Writing the `[myst]` table: the settings of a `conf.py`, for a
//! `rinx_parser.toml`.

use std::collections::BTreeMap;

use rinx_markdown::{Feature, Syntax};
use rinx_template::TemplateValue;
use toml::{Table, Value};

use super::names::{EXTENSIONS_READ, myst_rules};
use super::setting::template_value;
use super::{AddressConversion, AddressTab, Checkboxes, MystConfig};

/// A [`MystConfig`] as the `[myst]` table of a `rinx_parser.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct MystTable {
    /// The settings that are not at their default, which read as the same
    /// configuration.
    pub table: Table,
    /// The names of the `substitutions` left out of it, since TOML has no such
    /// value: Python's `None`, alone or within another, or one that is nested too
    /// deep.
    pub left_out: Vec<String>,
    /// The lists, tuples and sets in the `substitutions` that are left out of it
    /// since an item of theirs is not known, each as a page writes it: `a.b`.
    pub unread: Vec<String>,
}

/// The variants of the syntax, by the setting that turns each on and off.
const VARIANTS: [(&str, Feature); 7] = [
    ("colon_fence_exact_match", Feature::ExactColonFence),
    ("strikethrough_single_tilde", Feature::SingleTilde),
    ("linkify_fuzzy_links", Feature::FuzzyLinks),
    ("dmath_allow_labels", Feature::MathLabels),
    ("dmath_allow_space", Feature::MathSpaces),
    ("dmath_allow_digits", Feature::MathDigits),
    ("dmath_double_inline", Feature::DoubleInlineMath),
];

impl MystConfig {
    /// The table that says what these settings say.
    #[must_use]
    pub fn to_table(&self) -> MystTable {
        let default = Self::default();
        let mut table = Table::new();
        let mut write = |key: &str, differs: bool, value: Value| {
            if differs {
                table.insert(key.to_string(), value);
            }
        };
        write(
            "enable_extensions",
            self.extensions != default.extensions,
            texts(extension_names(self.extensions)),
        );
        write(
            "disable_syntax",
            self.disabled_syntax != default.disabled_syntax,
            texts(rule_names(self.disabled_syntax)),
        );
        for (key, feature) in VARIANTS {
            let on = self.variants.has(feature);
            write(key, on != default.variants.has(feature), on.into());
        }
        write(
            "heading_anchors",
            self.heading_anchors != default.heading_anchors,
            i64::from(self.heading_anchors.0).into(),
        );
        write(
            "heading_slug_func",
            self.heading_slug_func != default.heading_slug_func,
            self.heading_slug_func.name().into(),
        );
        for (key, on, default) in [
            (
                "heading_anchors_html_ids",
                self.heading_anchors_html_ids,
                default.heading_anchors_html_ids,
            ),
            (
                "all_links_external",
                self.all_links_external,
                default.all_links_external,
            ),
            (
                "links_external_new_tab",
                self.address_tab == AddressTab::New,
                default.address_tab == AddressTab::New,
            ),
            (
                "title_to_header",
                self.title_to_header,
                default.title_to_header,
            ),
            (
                "enable_checkboxes",
                self.checkboxes == Checkboxes::Enabled,
                default.checkboxes == Checkboxes::Enabled,
            ),
        ] {
            write(key, on != default, on.into());
        }
        let schemes = self.url_schemes.iter();
        let schemes = schemes.map(|(name, made)| (name.to_string(), conversion_table(made).into()));
        write(
            "url_schemes",
            self.url_schemes != default.url_schemes,
            Table::from_iter(schemes).into(),
        );
        write(
            "number_code_blocks",
            self.number_code_blocks != default.number_code_blocks,
            texts(&self.number_code_blocks),
        );
        write(
            "fence_as_directive",
            self.fence_as_directive != default.fence_as_directive,
            texts(&self.fence_as_directive),
        );
        let delimiters = self.sub_delimiters;
        write(
            "sub_delimiters",
            delimiters != default.sub_delimiters,
            texts([delimiters.open.to_string(), delimiters.close.to_string()]),
        );
        let MystTable {
            table: values,
            left_out,
            unread,
        } = substitutions_table(&self.substitutions);
        write("substitutions", !values.is_empty(), values.into());
        MystTable {
            table,
            left_out,
            unread,
        }
    }
}

/// The table of `substitutions`, and those left out of it.
fn substitutions_table(substitutions: &BTreeMap<String, TemplateValue>) -> MystTable {
    let mut values = Table::new();
    let mut left_out = Vec::new();
    let mut unread = Vec::new();
    for (name, value) in substitutions {
        match toml_value(value) {
            Some(written) => {
                values.insert(name.clone(), written);
                add_unread_sequences(value, name, &mut unread);
            }
            None if value.as_data().is_none() => unread.push(name.clone()),
            None => left_out.push(name.clone()),
        }
    }
    MystTable {
        table: values,
        left_out,
        unread,
    }
}

/// The list of `items`.
fn texts<T: Into<String>>(items: impl IntoIterator<Item = T>) -> Value {
    let items = items.into_iter().map(|item| Value::String(item.into()));
    Value::Array(items.collect())
}

/// The extensions whose syntax is all in `syntax`.
fn extension_names(syntax: Syntax) -> Vec<&'static str> {
    let on = EXTENSIONS_READ.into_iter();
    on.filter(|(_, read)| syntax.with_all(*read) == syntax)
        .map(|(name, _)| name)
        .collect()
}

/// The rules that read all of `syntax` between them.
fn rule_names(syntax: Syntax) -> Vec<&'static str> {
    myst_rules()
        .filter(|(_, read)| syntax.with_all(*read) == syntax)
        .map(|(name, _)| name)
        .collect()
}

/// What `conversion` says, empty when addresses stay as they are.
fn conversion_table(conversion: &AddressConversion) -> Table {
    let mut table = Table::new();
    for (key, template) in [("url", &conversion.url), ("title", &conversion.title)] {
        if let Some(template) = template {
            table.insert(key.to_string(), template.as_str().into());
        }
    }
    if !conversion.classes.is_empty() {
        table.insert("classes".to_string(), texts(&conversion.classes));
    }
    table
}

/// The value of TOML that is read as `value`, as far as that is known, if there
/// is one. It has a list for a tuple and a set.
fn toml_value(value: &TemplateValue) -> Option<Value> {
    let value = &value.as_data()?;
    let written = Value::try_from(value).ok()?;
    if let (Value::String(text), None) = (&written, value.as_text())
        && let Ok(date) = text.parse()
    {
        return Some(Value::Datetime(date));
    }
    // What TOML has no type for may still be written, as something else.
    (template_value(&written) == *value && is_read_back(&written)).then_some(written)
}

/// Adds to `unread` the path of each value within `value`, which is at `path`, that
/// [`TemplateValue::as_data`] leaves out of it.
fn add_unread_sequences(value: &TemplateValue, path: &str, unread: &mut Vec<String>) {
    if value.as_data().is_none() {
        unread.push(path.to_string());
        return;
    }
    for (index, item) in value.items().into_iter().flatten().enumerate() {
        add_unread_sequences(&item, &format!("{path}[{index}]"), unread);
    }
    for (key, item) in value.pairs().into_iter().flatten() {
        let key = key.to_python_text().unwrap_or_default();
        add_unread_sequences(&item, &format!("{path}.{key}"), unread);
    }
}

/// Whether the parser of TOML takes `value` where a substitution has it: it
/// refuses what is nested too deep.
fn is_read_back(value: &Value) -> bool {
    let mut around = value.clone();
    for name in ["name", "substitutions", "myst"] {
        around = Table::from_iter([(name.to_string(), around)]).into();
    }
    toml::to_string(&around).is_ok_and(|text| text.parse::<Table>().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser_config::load_parser_config;
    use rinx_template::{SequenceItem, SequenceKind};

    /// The configuration a `rinx_parser.toml` with the settings `text` gives.
    fn read(text: &str) -> MystConfig {
        load_parser_config(&format!("[myst]\n{text}"))
            .expect("valid settings")
            .myst
    }

    /// `config` written to a `rinx_parser.toml` and read from it.
    fn reread(config: &MystConfig) -> MystConfig {
        let table = Value::Table(config.to_table().table);
        let file = Table::from_iter([("myst".to_string(), table)]);
        load_parser_config(&file.to_string())
            .expect("a valid file")
            .myst
    }

    #[test]
    fn test_the_defaults_need_no_setting() {
        // Given / When
        let written = MystConfig::default().to_table();

        // Then
        assert_eq!((written.table, written.left_out), (Table::new(), vec![]));
    }

    #[test]
    fn test_every_setting_is_read_as_it_was_written() {
        // Given — each setting at a value that is not its default
        let settings = [
            "enable_extensions = ['attrs_image', 'dollarmath', 'gfm_autolink', 'substitution']",
            "disable_syntax = ['table', 'html_inline', 'attr']",
            "all_links_external = true",
            "links_external_new_tab = true",
            "url_schemes = { http = {}, wiki = 'w/{{path}}', gh = { url = 'u', title = 't', classes = ['a', 'b'] } }",
            "fence_as_directive = ['mermaid', 'dot']",
            "number_code_blocks = ['python']",
            "title_to_header = true",
            "heading_anchors = 3",
            "heading_slug_func = 'gitlab'",
            "heading_anchors_html_ids = false",
            "substitutions = { a = 1, b = [1.5, true, { c = 'x' }], d = '**d**', e = 2.0 }",
            "sub_delimiters = ['[', ']']",
            "linkify_fuzzy_links = false",
            "dmath_allow_labels = false",
            "dmath_allow_space = false",
            "dmath_allow_digits = false",
            "dmath_double_inline = true",
            "enable_checkboxes = true",
            "strikethrough_single_tilde = true",
            "colon_fence_exact_match = true",
        ];
        assert_eq!(settings.len(), super::super::settings::READ.len());

        for setting in settings.into_iter().chain([&*settings.join("\n")]) {
            // When
            let config = read(setting);
            let written = config.to_table();

            // Then
            let count = setting.lines().count();
            assert_eq!(written.table.len(), count, "{setting}");
            assert_eq!(written.left_out, Vec::<String>::new(), "{setting}");
            assert_eq!(reread(&config), config, "{setting}");
        }
    }

    #[test]
    fn test_every_extension_and_rule_is_written_by_a_name_it_is_read_by() {
        // Given / When / Then
        for (name, syntax) in EXTENSIONS_READ {
            assert_eq!(extension_names(syntax), [name]);
        }
        for name in Feature::ALL.into_iter().map(Feature::name) {
            let Some(syntax) = Feature::of_rule(name) else {
                continue;
            };
            assert_eq!(rule_names(syntax), [name]);
        }
    }

    #[test]
    fn test_a_substitution_toml_has_no_value_for_is_left_out_by_name() {
        // Given
        let within = TemplateValue::list(vec![1.0.into(), TemplateValue::none()]);
        let some =
            || TemplateValue::partial_sequence(SequenceKind::List, vec![SequenceItem::Unknown]);
        let part = vec![
            ("a".into(), Some("b".into())),
            ("v".into(), None),
            ("s".into(), Some(some())),
        ];
        let mut config = MystConfig::default();
        let values = [
            ("none", TemplateValue::none()),
            ("text", "x".into()),
            ("within", within),
            ("wide", TemplateValue::integer("99999999999999999999")),
            ("tuple", TemplateValue::tuple(vec!["y".into()])),
            ("part", TemplateValue::partial_mapping(part, true)),
            ("some", some()),
        ];
        let values = values.map(|(name, value)| (name.to_string(), value));
        config.substitutions.extend(values);

        // When
        let written = config.to_table();

        // Then
        assert_eq!(written.left_out, ["none", "wide", "within"]);
        assert_eq!(written.unread, ["part.s", "some"]);
        let values = "text = 'x'\ntuple = ['y']\npart = { a = 'b' }";
        let values: Table = values.parse().expect("a table");
        assert_eq!(
            written.table,
            Table::from_iter([("substitutions".to_string(), values.into())])
        );
    }

    #[test]
    fn test_conversion_table_is_empty_for_an_address_as_written() {
        // Given / When / Then
        assert_eq!(
            conversion_table(&AddressConversion::default()),
            Table::new()
        );
        assert_eq!(texts(["a"]).to_string(), "[\"a\"]");
        assert_eq!(toml_value(&true.into()), Some(Value::Boolean(true)));
    }

    #[test]
    fn test_a_date_is_written_as_one() {
        // Given
        let config = read("substitutions = { day = 2026-01-02, time = 2026-01-02 03:04:05.5 }");

        // When
        let written = config.to_table();

        // Then
        assert_eq!(written.left_out, Vec::<String>::new());
        assert_eq!(
            written.table.to_string().trim(),
            "[substitutions]\nday = 2026-01-02\ntime = 2026-01-02T03:04:05.5"
        );
    }

    #[test]
    fn test_what_is_nested_too_deep_to_be_read_back_is_left_out() {
        // Given
        let nested = |depth| {
            let nest = |value, _| TemplateValue::mapping(vec![("b".into(), value)]);
            (0..depth).fold(TemplateValue::from("x"), nest)
        };
        let mut config = MystConfig::default();
        for (name, depth) in [("deep", 95), ("flat", 20)] {
            config.substitutions.insert(name.to_string(), nested(depth));
        }

        // When
        let written = config.to_table();

        // Then
        assert_eq!(written.left_out, ["deep"]);
        assert_eq!(
            written.table["substitutions"].as_table().map(Table::len),
            Some(1)
        );
    }
}
