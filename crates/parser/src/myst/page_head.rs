//! What a page's front matter says of how the page itself is read: the settings
//! under `myst:`.
//!
//! They apply to the whole page, the lines above them included, so they are read
//! before anything is lowered (MyST-Parser's `merge_file_level`).

use rinx_ast::DiagnosticCode;
use rinx_markdown::{Block, BlockKind, FrontMatter, Text, ZeroBasedPosition};

use super::front_matter::{Refusal, field_name, place_in};
use crate::context::ParseCtx;
use crate::expansion_budget::ExpansionBudget;
use crate::front_matter::{Measured, YamlError, YamlNode, YamlValue, read_yaml};
use crate::parser_config::{MystConfig, Scope, Setting, SettingValue, read_settings};

/// The key in front matter that holds the settings.
pub(super) const SETTINGS_KEY: &str = "myst";

/// The front matter of a page, or nothing for a text that has none.
#[derive(Default)]
pub(super) struct PageHead {
    /// All that it says.
    pub(super) yaml: Option<Result<YamlNode, YamlError>>,
    /// How the page is read, if it has settings of its own.
    pub(super) config: Option<MystConfig>,
    /// What is wrong with them, and where in the text.
    pub(super) faults: Vec<Refusal>,
}

/// Reads the front matter that `blocks` start with. There is none where they
/// are not the page's own, and that of an included file is only looked through
/// for settings, which have no effect.
pub(super) fn read_page_head(blocks: &[Block], ctx: &ParseCtx<'_>) -> PageHead {
    let Some(document_head) = ctx.document_head() else {
        return PageHead::default();
    };
    let Some(BlockKind::FrontMatter(FrontMatter { content, .. })) =
        blocks.first().map(|it| &it.kind)
    else {
        return PageHead::default();
    };
    let yaml = read_yaml(&content.joined());
    let settings = yaml.as_ref().ok().and_then(settings_of);
    if document_head.is_discarding() {
        let dropped = settings.filter(|(_, settings)| holds_any(&settings.value));
        let message = format!("the front matter key '{SETTINGS_KEY}' is that of an included file");
        let fault = dropped.map(|(key, _)| refused_setting(&message, content, key.start));
        return PageHead {
            faults: fault.into_iter().collect(),
            ..PageHead::default()
        };
    }
    let mut config = None;
    let mut faults = Vec::new();
    if let Some((_, settings)) = settings {
        let own = config.insert(ctx.myst_config().clone());
        faults = read_page_settings(settings, content, own);
    }
    PageHead {
        yaml: Some(yaml),
        config,
        faults,
    }
}

/// Whether `value` is a mapping that is not empty.
fn holds_any(value: &YamlValue) -> bool {
    matches!(value, YamlValue::Mapping(mapping) if !mapping.pairs().is_empty())
}

/// [`SETTINGS_KEY`] in `yaml`, and its value.
fn settings_of(yaml: &YamlNode) -> Option<&(YamlNode, YamlNode)> {
    let YamlValue::Mapping(mapping) = &yaml.value else {
        return None;
    };
    let is_key = |key: &YamlValue| matches!(key, YamlValue::Text(name) if **name == *SETTINGS_KEY);
    let mut pairs = mapping.pairs().iter();
    pairs.find(|(key, _)| is_key(&key.value))
}

/// The refusal of a setting that is written at `at` of the YAML `content`.
fn refused_setting(message: &str, content: &Text, at: ZeroBasedPosition) -> Refusal {
    Refusal {
        code: DiagnosticCode::FrontMatterInvalidSetting,
        message: format!("{message}; it has no effect"),
        at: place_in(content, at).unwrap_or(at),
    }
}

/// Sets in `config` what `settings` say, which is written in `content`, and
/// returns what is wrong with them.
fn read_page_settings(
    settings: &YamlNode,
    content: &Text,
    config: &mut MystConfig,
) -> Vec<Refusal> {
    let refusal = |message: &str, at| refused_setting(message, content, at);
    let Some(measured) = Measured::new(&settings.value, &mut ExpansionBudget::default()) else {
        let message = format!("the front matter key '{SETTINGS_KEY}' is too large");
        return vec![refusal(&message, settings.start)];
    };
    let YamlValue::Mapping(mapping) = measured.value() else {
        let message = format!("the front matter key '{SETTINGS_KEY}' holds no 'name: value'");
        return vec![refusal(&message, settings.start)];
    };
    let pairs = mapping.pairs().iter();
    let names: Vec<_> = pairs.map(|(key, _)| field_name(&key.value)).collect();
    let settings = names.iter().zip(mapping.pairs());
    let settings = settings.map(|(name, (key, value))| (name.as_str(), key.start, setting(value)));
    let faults = read_settings(settings, Scope::Page, config);
    let faults = faults.into_iter();
    faults
        .map(|fault| refusal(&fault.message, fault.place))
        .collect()
}

/// `node` as a setting. No setting takes a list within a list.
fn setting(node: &YamlNode) -> Setting<ZeroBasedPosition> {
    let value = match &node.value {
        YamlValue::List(list) => SettingValue::List(list.items().iter().map(item).collect()),
        YamlValue::Set(set) => SettingValue::Names(set.items().iter().map(item).collect()),
        YamlValue::Mapping(mapping) => {
            let keys = mapping.pairs().iter().map(|(key, _)| item(key));
            SettingValue::Names(keys.collect())
        }
        value => scalar(value),
    };
    Setting {
        value,
        place: node.start,
    }
}

/// `node`, which is in a list, as a setting.
fn item(node: &YamlNode) -> Setting<ZeroBasedPosition> {
    Setting {
        value: scalar(&node.value),
        place: node.start,
    }
}

/// `value`, unless it holds others, as that of a setting.
fn scalar(value: &YamlValue) -> SettingValue<ZeroBasedPosition> {
    match value {
        YamlValue::Null => SettingValue::Null,
        YamlValue::Bool(flag) => SettingValue::Flag(*flag),
        YamlValue::Int(number) => SettingValue::Number(number.clone()),
        YamlValue::Text(text) => SettingValue::Text(text.to_string()),
        YamlValue::Float(_)
        | YamlValue::Date(_)
        | YamlValue::DateTime(_)
        | YamlValue::List(_)
        | YamlValue::Set(_)
        | YamlValue::Mapping(_)
        | YamlValue::Recursive => SettingValue::Other,
    }
}

#[cfg(test)]
mod tests {
    use rinx_markdown::Feature;

    use super::*;
    use crate::document_head::DocumentHead;
    use crate::{AnchorDepth, SlugPreset, load_parser_config};

    /// The settings that a page of a library with `heading_anchors = 2` has
    /// with the front matter `yaml`, and what is wrong with them and where.
    fn page(yaml: &str) -> (Option<MystConfig>, Vec<(String, usize, usize)>) {
        let library = load_parser_config("[myst]\nheading_anchors = 2\n").expect("valid");
        let head = DocumentHead::default();
        let ctx = ParseCtx::default().with_parser_config(&library);
        let ctx = ctx.with_document_head(Some(&head));
        let text = format!("---\n{yaml}\n---\n");
        let options = rinx_markdown::Options::myst(1);
        let read = read_page_head(&rinx_markdown::parse(&text, &options).blocks, &ctx);
        assert!(read.yaml.is_some());
        let faults = read.faults.into_iter().map(|fault| {
            assert_eq!(fault.code, DiagnosticCode::FrontMatterInvalidSetting);
            (fault.message, fault.at.line, fault.at.column)
        });
        (read.config, faults.collect())
    }

    #[test]
    fn test_a_page_sets_what_the_library_did_not() {
        // Given / When
        let (config, faults) = page(
            "myst:\n  title_to_header: true\n  disable_syntax: [table]\n  \
             number_code_blocks:\n  - a",
        );

        // Then
        let config = config.expect("settings");
        assert_eq!(faults, []);
        assert!(config.title_to_header && !config.syntax().has(Feature::Table));
        assert!(config.number_code_blocks.contains("a"));
        assert!(config.heading_anchors.covers(2), "that of the library");
        assert_eq!(page("a: b").0, None);
        assert_eq!(page("- a").0, None);
    }

    #[test]
    fn test_what_is_wrong_is_reported_at_its_place_and_the_rest_applies() {
        // Given
        let yaml = "myst: {heading_anchors: 9, title_to_header: true}";
        let list = "é: 1\nmyst:\n  heading_slug_func: gitlab\n  a: 1\n  1: 2\n  \
                    disable_syntax: [table, text]\n  heading_anchors: ~";

        // When
        let (config, faults) = page(yaml);
        let (other, more) = page(list);

        // Then
        let message = "`myst.heading_anchors` takes a number from 0 to 7; it has no effect";
        assert_eq!(faults, [(message.to_string(), 1, 24)]);
        assert!(config.is_some_and(|it| it.title_to_header && it.heading_anchors.covers(2)));
        assert!(more[2].0.starts_with("`myst.1` "), "{more:?}");
        let places: Vec<_> = more
            .iter()
            .map(|(_, line, column)| (*line, *column))
            .collect();
        assert_eq!(places, [(3, 2), (4, 2), (5, 2), (6, 26)]);
        let other = other.expect("settings");
        assert_eq!(other.heading_slug_func, SlugPreset::Github);
        assert_eq!(Some(other.heading_anchors), AnchorDepth::new(0));
        assert!(!other.syntax().has(Feature::Table));
    }

    #[test]
    fn test_settings_that_are_none_are_reported() {
        for yaml in ["myst:", "myst: [a]", "myst: true"] {
            // Given / When
            let (config, faults) = page(yaml);

            // Then
            assert_eq!(config.map(|it| it.heading_anchors), AnchorDepth::new(2));
            let [(message, 1, _)] = &faults[..] else {
                panic!("one report: {faults:?}");
            };
            assert!(message.contains("holds no 'name: value'"), "{message}");
        }
    }

    #[test]
    fn test_settings_that_stand_for_too_much_are_not_read() {
        // Given — a list of 400 names in each of 400 keys
        let names = "a,".repeat(400);
        let keys: Vec<String> = (0..400).map(|key| format!(", k{key}: *n")).collect();

        // When
        let (config, faults) = page(&format!(
            "myst: {{disable_syntax: &n [{names}]{}}}",
            keys.concat()
        ));

        // Then
        assert_eq!(
            config.map(|it| it.syntax()),
            Some(MystConfig::default().syntax())
        );
        let [(message, 1, 6)] = &faults[..] else {
            panic!("one report: {faults:?}");
        };
        assert!(message.contains("too large"), "{message}");
    }

    #[test]
    fn test_no_setting_reads_what_nested_aliases_stand_for() {
        // Given — ten times ten times … a name, where any setting may have it
        let levels = (1..10).map(|level| {
            let aliases = vec![format!("*a{}", level - 1); 10].join(", ");
            format!("a{level}: &a{level} [{aliases}]\n")
        });
        let levels: String = levels.collect();
        let settings = [
            "*a9",
            "{title_to_header: *a9}",
            "{heading_anchors: *a9}",
            "{heading_slug_func: *a9}",
            "{enable_extensions: *a9}",
            "{disable_syntax: [table, *a9]}",
            "{number_code_blocks: {a: *a9}}",
            "{unknown: *a9}",
        ];

        for settings in settings {
            // When
            let (config, faults) = page(&format!("a0: &a0 [x]\n{levels}myst: {settings}"));

            // Then
            assert_eq!(config.map(|it| it.heading_anchors), AnchorDepth::new(2));
            let [(message, 11, 6)] = &faults[..] else {
                panic!("one report: {faults:?}");
            };
            assert!(message.contains("is too large"), "{message}");
        }
    }

    #[test]
    fn test_a_text_that_is_not_the_page_s_has_no_head() {
        // Given
        let options = rinx_markdown::Options::myst(1);
        let head = DocumentHead::discarding();
        let within = ParseCtx::default();
        let included = within.with_document_head(Some(&head));
        // Of those in an included file, only settings are reported, at their key
        let cases = [
            ("a: 1\nmyst:\n  a: 1\n  b: 2", Some((2, 0))),
            ("a: 1", None),
            ("myst:", None),
            ("myst: {}", None),
            ("myst: [", None),
        ];

        for (yaml, expected) in cases {
            let text = format!("---\n{yaml}\n---\n");
            let document = rinx_markdown::parse(&text, &options);

            // When
            let [within, included] =
                [&within, &included].map(|ctx| read_page_head(&document.blocks, ctx));

            // Then
            assert!(within.yaml.is_none() && within.faults.is_empty());
            assert!(included.yaml.is_none() && included.config.is_none());
            let places = included.faults.iter();
            let places: Vec<_> = places.map(|it| (it.at.line, it.at.column)).collect();
            assert_eq!(places, Vec::from_iter(expected), "{yaml}");
        }
    }

    #[test]
    fn test_setting_takes_the_names_in_a_mapping_and_none_in_a_list_within() {
        // Given
        let value = |yaml: &str| setting(&read_yaml(yaml).expect("valid YAML")).value;
        let name = |column, value| Setting {
            value,
            place: ZeroBasedPosition { line: 0, column },
        };
        let a = |column| name(column, SettingValue::Text("a".to_string()));

        // When / Then
        assert_eq!(value("{a: 1}"), SettingValue::Names(vec![a(1)]));
        assert_eq!(value("!!set {a}"), SettingValue::Names(vec![a(7)]));
        assert_eq!(
            value("[a, [b]]"),
            SettingValue::List(vec![a(1), name(4, SettingValue::Other)])
        );
        assert_eq!(value("1.5"), SettingValue::Other);
        assert_eq!(value("0x10"), SettingValue::Number("16".to_string()));
    }
}
