//! Reading the settings of a library or a page.

use std::collections::BTreeMap;

use rinx_markdown::{Feature, SubstitutionDelimiters, Syntax};
use rinx_template::TemplateValue;

use super::names::{
    myst_extension_names, myst_rules, read_bare_names, read_extensions, read_languages, read_rules,
};
use super::refused::{SETTINGS, refusal};
use super::setting::{Setting, SettingValue};
use super::url_schemes::read_url_schemes;
use super::{AddressTab, AnchorDepth, Checkboxes, MystConfig};
use crate::SlugPreset;

/// What is wrong in a file with settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault<P> {
    /// The place of the value or key that is wrong.
    pub place: P,
    /// The key, as the `[myst]` table has it.
    pub key: String,
    /// What is wrong with it, as the rest of a sentence that starts with the
    /// key.
    pub reason: String,
}

impl<P> Fault<P> {
    /// What is wrong, naming the key as its file spells it: behind `prefix`,
    /// which is `myst.` in TOML and YAML, and `myst_` in a `conf.py`.
    #[must_use]
    pub fn message(&self, prefix: &str) -> String {
        format!("`{prefix}{}` {}", self.key, self.reason)
    }
}

/// The settings [`read_settings`] knows, in the order of MyST-Parser's
/// documentation; [`SETTINGS`] has the others there are.
pub(super) const READ: [&str; 21] = [
    "enable_extensions",
    "disable_syntax",
    "all_links_external",
    "links_external_new_tab",
    "url_schemes",
    "fence_as_directive",
    "number_code_blocks",
    "title_to_header",
    "heading_anchors",
    "heading_slug_func",
    "heading_anchors_html_ids",
    "substitutions",
    "sub_delimiters",
    "linkify_fuzzy_links",
    "dmath_allow_labels",
    "dmath_allow_space",
    "dmath_allow_digits",
    "dmath_double_inline",
    "enable_checkboxes",
    "strikethrough_single_tilde",
    "colon_fence_exact_match",
];

/// Whose settings are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    /// Those of a library's documents.
    Library,
    /// Those of one page, which cannot say how other pages are linked to.
    Page,
}

/// Whether `key` is a setting of a library that none of its pages can change.
fn is_for_all_pages(key: &str) -> bool {
    key == "heading_slug_func"
}

/// The names of the settings a page can have, under `myst` in its front matter.
pub fn page_myst_setting_names() -> impl Iterator<Item = &'static str> {
    READ.into_iter().filter(|name| !is_for_all_pages(name))
}

/// The values that a page can give its setting `name`, as YAML writes them, or
/// none where they are not a fixed few.
#[must_use]
pub fn page_myst_setting_values(name: &str) -> Vec<String> {
    let flags = [true, false].map(|flag| (flag.to_string(), SettingValue::Flag(flag)));
    let numbers = (0..=AnchorDepth::MAX).map(|number| number.to_string());
    let numbers = numbers.map(|number| (number.clone(), SettingValue::Number(number)));
    let is_taken = |value| {
        let setting = Setting { value, place: () };
        let settings = std::iter::once((name, (), setting));
        read_settings(settings, Scope::Page, &mut MystConfig::default()).is_empty()
    };
    let values = flags.into_iter().chain(numbers);
    values
        .filter_map(|(text, value)| is_taken(value).then_some(text))
        .collect()
}

/// The names that a page can list in its setting `name`, or none where they are
/// not a fixed few.
#[must_use]
pub fn page_myst_setting_items(name: &str) -> Vec<&'static str> {
    match name {
        "enable_extensions" => myst_extension_names().collect(),
        "disable_syntax" => myst_rules().map(|(name, _)| name).collect(),
        _ => Vec::new(),
    }
}

/// Sets in `config` what `settings` say, each a key, its place and its value.
/// What was set there is replaced, a list as a whole; `substitutions` are added
/// to those that are there.
///
/// What is wrong is returned and leaves its setting as it was, or its item out
/// of a list.
pub(crate) fn read_settings<'k, P: Copy>(
    settings: impl Iterator<Item = (&'k str, P, Setting<P>)>,
    scope: Scope,
    config: &mut MystConfig,
) -> Vec<Fault<P>> {
    let mut faults = Vec::new();
    for (key, key_place, setting) in settings {
        let place = setting.place;
        let mut report = |place: P, reason: String| {
            let key = key.to_string();
            faults.push(Fault { place, key, reason });
        };
        if scope == Scope::Page && is_for_all_pages(key) {
            let reason = "is the same for all pages, so front matter cannot set it";
            report(key_place, reason.to_string());
            continue;
        }
        match key {
            "enable_extensions" => {
                if let Some(extensions) = read_extensions(&setting, &mut report) {
                    config.extensions = extensions;
                }
            }
            "disable_syntax" => {
                if let Some(rules) = read_rules(&setting, &mut report) {
                    config.disabled_syntax = rules;
                }
            }
            "number_code_blocks" => {
                if let Some(languages) = read_languages(&setting, &mut report) {
                    config.number_code_blocks = languages;
                }
            }
            "fence_as_directive" => {
                if let Some(names) = read_bare_names(&setting, &mut report) {
                    config.fence_as_directive = names;
                }
            }
            "url_schemes" => {
                if let Some(schemes) = read_url_schemes(&setting, &mut report) {
                    config.url_schemes = schemes;
                }
            }
            "substitutions" => {
                let values = read_substitutions(&setting, &mut report);
                config.substitutions.extend(values);
            }
            _ => match set_value(key, &setting, config) {
                Some(Ok(())) => {}
                Some(Err(message)) => report(place, message),
                None => report(key_place, unknown_key(key)),
            },
        }
    }
    faults
}

/// Sets what `key` names in `config` to a single value, or says what is wrong
/// with it. `None` for a key that is none of rinx's.
fn set_value<P>(
    key: &str,
    setting: &Setting<P>,
    config: &mut MystConfig,
) -> Option<Result<(), String>> {
    /// Puts what was read into `slot`.
    fn set<T>(slot: &mut T, read: Result<T, String>) -> Result<(), String> {
        read.map(|value| *slot = value)
    }
    Some(match key {
        "heading_anchors" => set(&mut config.heading_anchors, read_depth(setting)),
        "heading_slug_func" => set(&mut config.heading_slug_func, read_preset(setting)),
        "heading_anchors_html_ids" => set(&mut config.heading_anchors_html_ids, read_flag(setting)),
        "all_links_external" => set(&mut config.all_links_external, read_flag(setting)),
        "links_external_new_tab" => read_flag(setting).map(|on| {
            config.address_tab = if on {
                AddressTab::New
            } else {
                AddressTab::Same
            };
        }),
        "colon_fence_exact_match" => {
            read_flag(setting).map(|on| turn(&mut config.variants, Feature::ExactColonFence, on))
        }
        "strikethrough_single_tilde" => {
            read_flag(setting).map(|on| turn(&mut config.variants, Feature::SingleTilde, on))
        }
        "linkify_fuzzy_links" => {
            read_flag(setting).map(|on| turn(&mut config.variants, Feature::FuzzyLinks, on))
        }
        "dmath_allow_labels" => {
            read_flag(setting).map(|on| turn(&mut config.variants, Feature::MathLabels, on))
        }
        "dmath_allow_space" => {
            read_flag(setting).map(|on| turn(&mut config.variants, Feature::MathSpaces, on))
        }
        "dmath_allow_digits" => {
            read_flag(setting).map(|on| turn(&mut config.variants, Feature::MathDigits, on))
        }
        "dmath_double_inline" => {
            read_flag(setting).map(|on| turn(&mut config.variants, Feature::DoubleInlineMath, on))
        }
        "enable_checkboxes" => set(&mut config.checkboxes, read_checkboxes(setting)),
        "sub_delimiters" => set(&mut config.sub_delimiters, read_delimiters(setting)),
        "title_to_header" => set(&mut config.title_to_header, read_flag(setting)),
        _ => return None,
    })
}

/// Adds `feature` to `syntax` if it is `on`, and takes it away if not.
const fn turn(syntax: &mut Syntax, feature: Feature, on: bool) {
    *syntax = if on {
        syntax.with(feature)
    } else {
        syntax.without(feature)
    };
}

/// What a file is told that sets `key`, which is none of rinx's.
fn unknown_key(key: &str) -> String {
    refusal(SETTINGS, key).unwrap_or_else(|| "is no setting of MyST-Parser".to_string())
}

fn read_flag<P>(setting: &Setting<P>) -> Result<bool, String> {
    let flag = setting.flag();
    flag.ok_or_else(|| "is either true or false".to_string())
}

fn read_checkboxes<P>(setting: &Setting<P>) -> Result<Checkboxes, String> {
    read_flag(setting).map(|on| {
        if on {
            Checkboxes::Enabled
        } else {
            Checkboxes::Shown
        }
    })
}

/// The values that `setting` gives a name. What is wrong goes to `report`.
fn read_substitutions<P: Copy>(
    setting: &Setting<P>,
    report: &mut impl FnMut(P, String),
) -> BTreeMap<String, TemplateValue> {
    let SettingValue::Mapping(pairs) = &setting.value else {
        report(
            setting.place,
            "takes a mapping of names to values".to_string(),
        );
        return BTreeMap::new();
    };
    let mut values = BTreeMap::new();
    for (key, value) in pairs {
        match (key.text(), value) {
            (Some(name), Some(value)) => {
                values.insert(name.to_string(), value.clone());
            }
            (Some(name), None) => report(key.place, format!("gives `{name}` a value in itself")),
            (None, _) => report(key.place, "has a name that is no text".to_string()),
        }
    }
    values
}

fn read_delimiters<P>(setting: &Setting<P>) -> Result<SubstitutionDelimiters, String> {
    let character = |setting: &Setting<P>| {
        let mut characters = setting.text()?.chars();
        characters.next().filter(|_| characters.next().is_none())
    };
    let delimiters = match &setting.value {
        SettingValue::List(items) => match &items[..] {
            [open, close] => character(open).zip(character(close)),
            _ => None,
        },
        _ => None,
    };
    delimiters
        .map(|(open, close)| SubstitutionDelimiters { open, close })
        .ok_or_else(|| "takes a list of two characters".to_string())
}

fn read_depth<P>(setting: &Setting<P>) -> Result<AnchorDepth, String> {
    let depth = match &setting.value {
        // None, as `null` has it, is the same as 0.
        SettingValue::Null => AnchorDepth::new(0),
        SettingValue::Number(levels) => levels.parse().ok().and_then(AnchorDepth::new),
        _ => None,
    };
    depth.ok_or_else(|| format!("takes a number from 0 to {}", AnchorDepth::MAX))
}

fn read_preset<P>(setting: &Setting<P>) -> Result<SlugPreset, String> {
    if matches!(setting.value, SettingValue::Null) {
        // How MyST-Parser writes the default.
        return Ok(SlugPreset::default());
    }
    let text = setting.text();
    if let Some(preset) = text.and_then(SlugPreset::from_name) {
        return Ok(preset);
    }
    let names = SlugPreset::ALL.map(|preset| format!("\"{}\"", preset.name()));
    let reason = if text.is_some_and(|name| name.contains('.')) {
        ", since rinx runs no Python"
    } else {
        ""
    };
    Err(format!("takes one of {}{reason}", names.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn setting(value: SettingValue<u8>) -> Setting<u8> {
        Setting { value, place: 2 }
    }

    /// What is wrong with `key` set to `value` for `scope`, in a file with the
    /// key at 1 and the value at 2, and the configuration after it.
    fn read(key: &str, value: SettingValue<u8>, scope: Scope) -> (Vec<Fault<u8>>, MystConfig) {
        let mut config = MystConfig {
            all_links_external: true,
            ..MystConfig::default()
        };
        let settings = [(key, 1, setting(value))];
        let faults = read_settings(settings.into_iter(), scope, &mut config);
        (faults, config)
    }

    #[test]
    fn test_a_setting_replaces_what_was_set() {
        // Given / When
        let (faults, config) = read("all_links_external", SettingValue::Flag(false), Scope::Page);

        // Then
        assert_eq!((faults, config), (vec![], MystConfig::default()));
    }

    #[test]
    fn test_a_fault_is_at_the_value_or_the_key_that_is_wrong() {
        // Given
        let cases = [
            ("all_links_external", 2, "is either true or false"),
            (
                "heading_slug_func",
                1,
                "is the same for all pages, so front matter cannot set it",
            ),
            (
                "words_per_minute",
                1,
                "is not supported by rinx: rinx counts no words",
            ),
            ("a", 1, "is no setting of MyST-Parser"),
        ];

        for (key, place, message) in cases {
            // When
            let (faults, config) = read(key, SettingValue::Other, Scope::Page);

            // Then
            let [fault] = &faults[..] else {
                panic!("one fault: {faults:?}");
            };
            assert_eq!(fault.place, place);
            assert_eq!(fault.message("myst_"), format!("`myst_{key}` {message}"));
            assert!(config.all_links_external, "nothing is changed");
        }
    }

    #[test]
    fn test_every_name_read_is_a_setting_and_no_other() {
        // Given / When / Then
        for name in READ {
            let (faults, _) = read(name, SettingValue::Other, Scope::Library);
            assert!(faults.iter().all(|it| it.place == 2), "{name}: {faults:?}");
        }
        for (name, _) in SETTINGS {
            let (faults, _) = read(name, SettingValue::Other, Scope::Library);
            assert_eq!(faults.len(), 1);
            assert_eq!(faults[0].place, 1, "{name}: {faults:?}");
        }
    }

    #[test]
    fn test_a_page_can_have_every_setting_but_those_of_all_pages() {
        // Given / When
        let names: Vec<&str> = page_myst_setting_names().collect();

        // Then
        for name in READ {
            let (faults, _) = read(name, SettingValue::Other, Scope::Page);
            let is_refused = faults.iter().any(|fault| fault.place == 1);
            assert_eq!(names.contains(&name), !is_refused, "{name}");
        }
        assert!(is_for_all_pages("heading_slug_func") && !is_for_all_pages("substitutions"));
    }

    #[test]
    fn test_the_values_of_a_setting_are_those_it_takes() {
        // Given / When
        let values = page_myst_setting_values;

        // Then
        assert_eq!(values("dmath_allow_space"), ["true", "false"]);
        assert_eq!(values("heading_anchors").len(), 8);
        for open in ["heading_slug_func", "sub_delimiters", "url_schemes", "a"] {
            assert_eq!(values(open), Vec::<String>::new(), "{open}");
        }
    }

    #[test]
    fn test_the_items_of_a_setting_are_names_it_takes() {
        for name in ["enable_extensions", "disable_syntax"] {
            // Given
            let items = page_myst_setting_items(name);
            let listed = items.iter().map(|item| Setting {
                value: SettingValue::Text((*item).to_string()),
                place: 2,
            });

            // When
            let (faults, _) = read(name, SettingValue::List(listed.collect()), Scope::Page);

            // Then
            assert!(!items.is_empty(), "{name}");
            assert_eq!(faults, [], "{name}");
        }
        assert!(page_myst_setting_items("number_code_blocks").is_empty());
    }

    #[test]
    fn test_no_preset_for_slugs_is_the_default_one() {
        // Given / When
        let read = read_preset(&Setting {
            value: SettingValue::Null,
            place: (),
        });

        // Then
        assert_eq!(read, Ok(SlugPreset::default()));
    }

    #[test]
    fn test_only_a_library_sets_how_slugs_are_made() {
        // Given
        let value = || SettingValue::Text("gitlab".to_string());

        // When
        let (none, library) = read("heading_slug_func", value(), Scope::Library);
        let (one, page) = read("heading_slug_func", value(), Scope::Page);

        // Then
        assert_eq!((none.len(), one.len()), (0, 1));
        assert_eq!(library.heading_slug_func, SlugPreset::Gitlab);
        assert_eq!(page.heading_slug_func, SlugPreset::Github);
    }

    #[test]
    fn test_unknown_key_tells_a_setting_of_myst_parser_from_none() {
        assert!(unknown_key("html_meta").contains("not supported"));
        assert_eq!(unknown_key("url_scheme"), "is no setting of MyST-Parser");
    }

    #[test]
    fn test_turn_adds_a_feature_and_takes_it_away() {
        // Given
        let mut syntax = Syntax::MYST;

        // When / Then
        turn(&mut syntax, Feature::ExactColonFence, true);
        assert_eq!(syntax, Syntax::MYST.with(Feature::ExactColonFence));
        turn(&mut syntax, Feature::ExactColonFence, false);
        assert_eq!(syntax, Syntax::MYST);
    }

    #[test]
    fn test_read_flag_takes_no_other_kind() {
        assert_eq!(read_flag(&setting(SettingValue::Flag(true))), Ok(true));
        assert!(read_flag(&setting(SettingValue::Number("1".to_string()))).is_err());
        assert!(read_flag(&setting(SettingValue::Null)).is_err());
    }

    #[test]
    fn test_read_depth_takes_none_for_0() {
        // Given
        let depth = |value| read_depth(&setting(value)).ok();
        let number = |text: &str| SettingValue::Number(text.to_string());

        // When / Then
        assert_eq!(depth(SettingValue::Null), AnchorDepth::new(0));
        assert_eq!(depth(number("7")), AnchorDepth::new(7));
        for text in ["8", "-1", "300", "99999999999999999999999"] {
            assert_eq!(depth(number(text)), None, "{text}");
        }
        assert_eq!(depth(SettingValue::Text("2".to_string())), None);
    }

    #[test]
    fn test_substitutions_are_added_to_those_of_the_library() {
        // Given
        let text = |text: &str, place| Setting {
            value: SettingValue::Text(text.to_string()),
            place,
        };
        let number = Setting {
            value: SettingValue::Number("1".to_string()),
            place: 5,
        };
        let pairs = vec![
            (text("b", 3), Some("new".into())),
            (text("c", 4), None),
            (number, Some(true.into())),
        ];
        let mut config = MystConfig::default();
        let known = [("a", "1"), ("b", "2")];
        config.substitutions = known
            .map(|(key, value)| (key.to_string(), value.into()))
            .into();

        // When
        let value = setting(SettingValue::Mapping(pairs));
        let settings = [("substitutions", 1, value)];
        let faults = read_settings(settings.into_iter(), Scope::Page, &mut config);

        // Then
        let expected = [("a", "1"), ("b", "new")];
        let expected = expected.map(|(key, value)| (key.to_string(), value.into()));
        assert_eq!(config.substitutions, BTreeMap::from(expected));
        let places: Vec<_> = faults.iter().map(|fault| fault.place).collect();
        assert_eq!(places, [4, 5], "{faults:?}");
        assert_eq!(
            read("substitutions", SettingValue::Null, Scope::Page)
                .0
                .len(),
            1
        );
    }

    #[test]
    fn test_read_delimiters_takes_two_characters() {
        // Given
        let delimiters = |items: &[&str]| {
            let items = items.iter().map(|item| Setting {
                value: SettingValue::Text((*item).to_string()),
                place: 1,
            });
            read_delimiters(&setting(SettingValue::List(items.collect()))).ok()
        };

        // When / Then
        let expected = SubstitutionDelimiters {
            open: '[',
            close: 'é',
        };
        assert_eq!(delimiters(&["[", "é"]), Some(expected));
        for items in [&["["][..], &["[", ""], &["[[", "]"], &["[", "]", "]"]] {
            assert_eq!(delimiters(items), None, "{items:?}");
        }
        assert!(read_delimiters(&setting(SettingValue::Null)).is_err());
    }

    #[test]
    fn test_read_preset_says_that_no_python_runs() {
        // Given
        let preset = |name: &str| read_preset(&setting(SettingValue::Text(name.to_string())));

        // When / Then
        assert_eq!(preset("docutils"), Ok(SlugPreset::Docutils));
        assert!(preset("a.b").is_err_and(|message| message.contains("Python")));
        assert!(preset("GitHub").is_err_and(|message| !message.contains("Python")));
    }

    #[test]
    fn test_set_value_knows_no_other_key() {
        // Given
        let mut config = MystConfig::default();

        // When
        let set = set_value(
            "title_to_header",
            &setting(SettingValue::Flag(true)),
            &mut config,
        );
        let unknown = set_value("a", &setting(SettingValue::Null), &mut config);

        // Then
        assert_eq!((set, unknown), (Some(Ok(())), None));
        assert!(config.title_to_header);
    }
}
