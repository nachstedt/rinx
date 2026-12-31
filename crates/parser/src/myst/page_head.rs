//! What a page's front matter says of how the page itself is read: the settings
//! under `myst:`.
//!
//! They apply to the whole page, the lines above them included, so they are read
//! before anything is lowered (MyST-Parser's `merge_file_level`).

use std::collections::BTreeMap;
use std::ops::Range;

use rinx_ast::{DiagnosticCode, Position};
use rinx_markdown::{Block, BlockKind, FrontMatter, Options, Text, ZeroBasedPosition};
use rinx_template::TemplateValue;

use super::front_matter::{Refusal, field_name, place_in};
use crate::context::ParseCtx;
use crate::expansion_budget::ExpansionBudget;
use crate::front_matter::{Measured, YamlError, YamlList, YamlNode, YamlValue, read_yaml};
use crate::parser_config::{MystConfig, Scope, Setting, SettingValue, read_settings};

/// The key in front matter that holds the settings.
pub(super) const SETTINGS_KEY: &str = "myst";

/// The key that may stand beside [`SETTINGS_KEY`] instead of under it, from a
/// time when MyST-Parser had no such key.
pub(super) const SUBSTITUTIONS_KEY: &str = "substitutions";

/// The lines between the dashes of the front matter that `text`, a page in
/// Markdown, starts with, counted from 0, or `None` where it has none.
///
/// Without its closing dashes it is none to the grammar. Here it then runs to
/// the first blank line, as an editor asks while it is being written.
#[must_use]
pub fn front_matter_lines(text: &str) -> Option<Range<usize>> {
    if !text.starts_with("---") {
        return None;
    }
    closed_front_matter_lines(text).or_else(|| {
        let written = text.lines().take_while(|line| !line.trim().is_empty());
        let written: Vec<&str> = written.collect();
        closed_front_matter_lines(&format!("{}\n---\n", written.join("\n")))
    })
}

/// [`front_matter_lines`] of a text as it is.
fn closed_front_matter_lines(text: &str) -> Option<Range<usize>> {
    let text = rinx_markdown::normalize(text);
    let document = rinx_markdown::parse(&text, &Options::myst(1));
    let block = document.blocks.first()?;
    let BlockKind::FrontMatter(FrontMatter { closing, .. }) = &block.kind else {
        return None;
    };
    let end = closing
        .as_ref()
        .map_or(block.lines.end, |closing| closing.line);
    Some(block.lines.start + 1..end)
}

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
    let known = yaml.as_ref().ok();
    let [settings, substitutions] =
        [SETTINGS_KEY, SUBSTITUTIONS_KEY].map(|key| known.and_then(|yaml| pair_of(yaml, key)));
    if document_head.is_discarding() {
        let found = [settings, substitutions].into_iter().flatten();
        let dropped = found.filter(|(_, settings)| holds_any(&settings.value));
        let faults = dropped.map(|(key, _)| {
            let name = field_name(&key.value);
            let message = format!("the front matter key '{name}' is that of an included file");
            refused_setting(&message, content, key.start)
        });
        return PageHead {
            faults: faults.collect(),
            ..PageHead::default()
        };
    }
    let mut config = None;
    let mut faults = Vec::new();
    if settings.is_some() || substitutions.is_some() {
        let own = config.insert(ctx.myst_config().clone());
        let mut reader = SettingsReader {
            content,
            budget: ExpansionBudget::default(),
            config: own,
            faults: &mut faults,
        };
        if let Some((_, settings)) = settings {
            reader.read(settings, substitutions.is_some());
        }
        if let Some(pair) = substitutions {
            reader.read_substitutions(pair);
        }
    }
    PageHead {
        yaml: Some(yaml),
        config,
        faults,
    }
}

/// Where the front matter of the page `text` names each of its substitutions, as
/// the parse of the page reads it: under `myst`, or at the top.
#[must_use]
pub fn front_matter_substitutions(text: &str) -> BTreeMap<String, Position> {
    let text = rinx_markdown::normalize(text);
    let Some(lines) = closed_front_matter_lines(&text) else {
        return BTreeMap::new();
    };
    let head: Vec<&str> = text.lines().take(lines.end + 1).collect();
    let head = head.join("\n");
    let document = rinx_markdown::parse(&head, &Options::myst(1));
    let Some(BlockKind::FrontMatter(FrontMatter { content, .. })) =
        document.blocks.first().map(|it| &it.kind)
    else {
        return BTreeMap::new();
    };
    let Ok(yaml) = read_yaml(&content.joined()) else {
        return BTreeMap::new();
    };
    let own = pair_of(&yaml, SETTINGS_KEY).and_then(|(_, own)| pair_of(own, SUBSTITUTIONS_KEY));
    let Some((_, values)) = pair_of(&yaml, SUBSTITUTIONS_KEY).or(own) else {
        return BTreeMap::new();
    };
    let YamlValue::Mapping(mapping) = &values.value else {
        return BTreeMap::new();
    };
    let one_based = |at: usize| u32::try_from(at + 1).unwrap_or(u32::MAX);
    let names = mapping.pairs().iter().filter_map(|(key, _)| {
        let at = place_in(content, key.start)?;
        let place = Position::new(one_based(at.line), one_based(at.column));
        Some((field_name(&key.value), place))
    });
    names.collect()
}

/// Whether `value` is a mapping that is not empty.
fn holds_any(value: &YamlValue) -> bool {
    matches!(value, YamlValue::Mapping(mapping) if !mapping.pairs().is_empty())
}

/// The key called `name` in `yaml`, and its value.
fn pair_of<'y>(yaml: &'y YamlNode, name: &str) -> Option<&'y (YamlNode, YamlNode)> {
    let YamlValue::Mapping(mapping) = &yaml.value else {
        return None;
    };
    let is_key = |key: &YamlValue| matches!(key, YamlValue::Text(key) if **key == *name);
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

/// Reads the settings of one page into its configuration.
struct SettingsReader<'p> {
    /// The YAML they are written in.
    content: &'p Text<'p>,
    budget: ExpansionBudget,
    config: &'p mut MystConfig,
    /// What is wrong with them.
    faults: &'p mut Vec<Refusal>,
}

impl SettingsReader<'_> {
    /// Sets what `settings`, the value of [`SETTINGS_KEY`], say, but no
    /// substitutions if there are `others`.
    fn read(&mut self, settings: &YamlNode, others: bool) {
        let Some(measured) = Measured::new(&settings.value, &mut self.budget) else {
            let message = format!("the front matter key '{SETTINGS_KEY}' is too large");
            return self.refuse(&message, settings.start);
        };
        let YamlValue::Mapping(mapping) = measured.value() else {
            let message = format!("the front matter key '{SETTINGS_KEY}' holds no 'name: value'");
            return self.refuse(&message, settings.start);
        };
        let pairs = mapping.pairs().iter();
        let names: Vec<_> = pairs.map(|(key, _)| field_name(&key.value)).collect();
        let settings = names.iter().zip(mapping.pairs());
        let settings = settings.filter(|(name, _)| !others || *name != SUBSTITUTIONS_KEY);
        let settings =
            settings.map(|(name, (key, value))| (name.as_str(), key.start, setting(value)));
        self.set(settings);
    }

    /// Sets the substitutions in `pair`, [`SUBSTITUTIONS_KEY`] and its value.
    fn read_substitutions(&mut self, pair: &(YamlNode, YamlNode)) {
        let (key, values) = pair;
        self.faults.push(Refusal {
            code: DiagnosticCode::FrontMatterInvalidSetting,
            message: format!(
                "the front matter key '{SUBSTITUTIONS_KEY}' is deprecated; \
                 place it under '{SETTINGS_KEY}'"
            ),
            at: place_in(self.content, key.start).unwrap_or(key.start),
        });
        if Measured::new(&values.value, &mut self.budget).is_none() {
            let message = format!("the front matter key '{SUBSTITUTIONS_KEY}' is too large");
            return self.refuse(&message, values.start);
        }
        self.set(std::iter::once((
            SUBSTITUTIONS_KEY,
            key.start,
            setting(values),
        )));
    }

    /// Sets what `settings` say, each a key, its place and its value.
    fn set<'k>(
        &mut self,
        settings: impl Iterator<Item = (&'k str, ZeroBasedPosition, Setting<ZeroBasedPosition>)>,
    ) {
        for fault in read_settings(settings, Scope::Page, self.config) {
            self.refuse(&fault.message("myst."), fault.place);
        }
    }

    /// Has a setting written at `at` of the YAML reported.
    fn refuse(&mut self, message: &str, at: ZeroBasedPosition) {
        self.faults.push(refused_setting(message, self.content, at));
    }
}

/// `node` as a setting. No setting takes a list within a list.
fn setting(node: &YamlNode) -> Setting<ZeroBasedPosition> {
    let value = match &node.value {
        YamlValue::List(list) => SettingValue::List(list.items().iter().map(item).collect()),
        YamlValue::Set(set) => SettingValue::Names(set.items().iter().map(item).collect()),
        YamlValue::Mapping(mapping) => {
            let pairs = mapping.pairs().iter();
            let pairs = pairs.map(|(key, value)| (item(key), template_value(&value.value)));
            SettingValue::Mapping(pairs.collect())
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
        | YamlValue::Moment(_)
        | YamlValue::List(_)
        | YamlValue::Set(_)
        | YamlValue::Mapping(_)
        | YamlValue::Recursive => SettingValue::Other,
    }
}

/// `value` as an expression has it, or `None` when it holds itself.
///
/// It goes as deep as the value, which is bounded when it is read, and takes as
/// much as its aliases stand for, so that it needs to be [`Measured`].
fn template_value(value: &YamlValue) -> Option<TemplateValue> {
    Some(match value {
        YamlValue::Null => TemplateValue::none(),
        YamlValue::Bool(flag) => (*flag).into(),
        YamlValue::Int(digits) => TemplateValue::integer(digits),
        YamlValue::Float(number) => (*number).into(),
        YamlValue::Text(text) => (&**text).into(),
        YamlValue::Moment(moment) => (*moment).into(),
        YamlValue::List(list) => TemplateValue::list(template_values(list)?),
        YamlValue::Set(set) => TemplateValue::set(template_values(set)?),
        YamlValue::Mapping(mapping) => {
            let pairs = mapping.pairs().iter();
            let pairs = pairs
                .map(|(key, value)| template_value(&key.value).zip(template_value(&value.value)));
            TemplateValue::mapping(pairs.collect::<Option<_>>()?)
        }
        YamlValue::Recursive => return None,
    })
}

/// The items of `list` as an expression has them.
fn template_values(list: &YamlList) -> Option<Vec<TemplateValue>> {
    let items = list.items().iter();
    items.map(|item| template_value(&item.value)).collect()
}

#[cfg(test)]
mod tests {
    use rinx_markdown::Feature;

    use super::*;
    use crate::document_head::DocumentHead;
    use crate::{AnchorDepth, SlugPreset, load_parser_config};

    #[test]
    fn test_front_matter_substitutions_says_where_each_is_named() {
        // Given
        let nested = "---\nmyst:\n  substitutions:\n    a: 1\n    \"b c\": x\n---\n\na: 1\n";
        let on_top = "---\nsubstitutions: {a: 1}\n---\n";

        // When / Then
        let expected = [("a", 4, 5), ("b c", 5, 5)];
        let expected =
            expected.map(|(name, line, column)| (name.to_string(), Position::new(line, column)));
        assert_eq!(front_matter_substitutions(nested), BTreeMap::from(expected));
        assert_eq!(
            front_matter_substitutions(on_top)["a"],
            Position::new(2, 17)
        );
        for none in ["a", "---\na: [\n---\n", "---\nmyst: 1\n---\n", ""] {
            assert!(front_matter_substitutions(none).is_empty(), "{none}");
        }
    }

    #[test]
    fn test_front_matter_lines_are_those_between_the_dashes() {
        // Given
        let cases = [
            ("---\na: 1\nb: 2\n---\ntext\n", Some(1..3)),
            ("---\n---\n", Some(1..1)),
            ("---\na: 1\n", Some(1..2)),
            ("---\na: 1\n\ntext\n", Some(1..2)),
            ("text\n---\na: 1\n---\n", None),
            ("", None),
        ];

        for (text, lines) in cases {
            // When / Then
            assert_eq!(front_matter_lines(text), lines, "{text:?}");
        }
    }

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
    fn test_substitutions_beside_the_settings_replace_those_under_them() {
        // Given
        let yaml =
            "substitutions: {a: 1, 2: b}\nmyst: {substitutions: {c: 1}, title_to_header: true}";

        // When
        let (config, faults) = page(yaml);
        let (alone, _) = page("substitutions: {a: 1}");

        // Then
        let expected = [("a".to_string(), TemplateValue::integer("1"))].into();
        let config = config.expect("settings");
        assert_eq!(config.substitutions, expected);
        assert!(config.title_to_header);
        assert_eq!(alone.map(|it| it.substitutions), Some(expected));
        let [(deprecated, 1, 0), (no_text, 1, 22)] = &faults[..] else {
            panic!("two reports: {faults:?}");
        };
        assert!(deprecated.ends_with("deprecated; place it under 'myst'"));
        assert!(no_text.starts_with("`myst.substitutions` "));
    }

    #[test]
    fn test_substitutions_that_stand_for_too_much_are_not_read() {
        // Given — each small enough by itself, but not both
        let long = "x".repeat(9 * 1024 * 1024);
        let yaml = format!("myst: {{substitutions: {{a: {long}}}}}\nsubstitutions: {{b: {long}}}");

        // When
        let (config, faults) = page(&yaml);

        // Then
        assert_eq!(config.map(|it| it.substitutions.len()), Some(0));
        let [_, (message, 2, 15)] = &faults[..] else {
            panic!("two reports: {faults:?}");
        };
        assert!(
            message.contains("'substitutions' is too large"),
            "{message}"
        );
    }

    #[test]
    fn test_template_value_keeps_the_types_of_yaml() {
        // Given
        let value = |yaml: &str| template_value(&read_yaml(yaml).expect("YAML").value);
        let one = || TemplateValue::integer("1");

        // When / Then
        assert_eq!(value("~"), Some(TemplateValue::none()));
        assert_eq!(
            value("[yes, 1.5, !!set {a}]"),
            Some(TemplateValue::list(vec![
                true.into(),
                1.5.into(),
                TemplateValue::set(vec!["a".into()])
            ]))
        );
        let shown = value("[!!set {a}]").and_then(|it| it.to_python_text());
        assert_eq!(shown.as_deref(), Some("[{'a'}]"));
        assert_eq!(
            value("{1: {a: 1}}"),
            Some(TemplateValue::mapping(vec![(
                one(),
                TemplateValue::mapping(vec![("a".into(), one())])
            )]))
        );
        assert_eq!(value("&a [{b: *a}]"), None);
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
            ("a: 1\nsubstitutions: {a: 1}", Some((2, 0))),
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
        let one = Some(TemplateValue::integer("1"));
        assert_eq!(value("{a: 1}"), SettingValue::Mapping(vec![(a(1), one)]));
        assert_eq!(value("!!set {a}"), SettingValue::Names(vec![a(7)]));
        assert_eq!(
            value("[a, [b]]"),
            SettingValue::List(vec![a(1), name(4, SettingValue::Other)])
        );
        assert_eq!(value("1.5"), SettingValue::Other);
        assert_eq!(value("0x10"), SettingValue::Number("16".to_string()));
    }
}
