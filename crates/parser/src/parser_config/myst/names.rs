//! The settings that are lists of names.

use std::collections::BTreeSet;

use rinx_markdown::{Feature, Syntax};

use super::refused::{EXTENSIONS, RULES, refusal};
use super::setting::{Setting, SettingValue};

/// The extensions rinx has, and what each reads.
pub(super) const EXTENSIONS_READ: [(&str, Syntax); 17] = [
    ("alert", Syntax::NONE.with(Feature::Alert)),
    ("amsmath", Syntax::NONE.with(Feature::AmsMath)),
    ("attrs_block", Syntax::NONE.with(Feature::BlockAttributes)),
    ("attrs_image", Syntax::NONE.with(Feature::ImageAttributes)),
    (
        "attrs_inline",
        Syntax::NONE
            .with(Feature::Span)
            .with(Feature::InlineAttributes),
    ),
    ("colon_fence", Syntax::NONE.with(Feature::ColonFence)),
    ("deflist", Syntax::NONE.with(Feature::DefinitionList)),
    (
        "dollarmath",
        Syntax::NONE
            .with(Feature::MathBlock)
            .with(Feature::InlineMath),
    ),
    (
        "gfm_autolink",
        Syntax::NONE
            .with(Feature::GfmWww)
            .with(Feature::GfmProtocol)
            .with(Feature::GfmEmail),
    ),
    (
        "html_admonition",
        Syntax::NONE.with(Feature::HtmlAdmonition),
    ),
    ("html_image", Syntax::NONE.with(Feature::HtmlImage)),
    ("linkify", Syntax::NONE.with(Feature::Linkify)),
    ("replacements", Syntax::NONE.with(Feature::Replacements)),
    ("smartquotes", Syntax::NONE.with(Feature::SmartQuotes)),
    ("strikethrough", Syntax::NONE.with(Feature::Strikethrough)),
    (
        "substitution",
        Syntax::NONE
            .with(Feature::SubstitutionBlock)
            .with(Feature::SubstitutionInline),
    ),
    ("tasklist", Syntax::NONE.with(Feature::TaskList)),
];

/// The names of the extensions rinx has: what `enable_extensions` may list.
pub fn myst_extension_names() -> impl Iterator<Item = &'static str> {
    EXTENSIONS_READ.into_iter().map(|(name, _)| name)
}

/// The rules that `disable_syntax` may list, and what each reads.
pub(super) fn myst_rules() -> impl Iterator<Item = (&'static str, Syntax)> {
    let names = Feature::ALL.into_iter().map(Feature::name);
    // The one rule that is not named after what it reads.
    let names = names.chain(["attr"]);
    names.filter_map(|name| Some((name, Feature::of_rule(name)?)))
}

/// The syntax that the extensions named in `setting` add, or `None` when it
/// holds no names. What is wrong goes to `report`, with its place.
pub(super) fn read_extensions<P: Copy>(
    setting: &Setting<P>,
    report: &mut impl FnMut(P, String),
) -> Option<Syntax> {
    // MyST-Parser takes anything it can go through, and so the keys of a
    // mapping.
    let items: Vec<_> = match &setting.value {
        SettingValue::List(items) | SettingValue::Names(items) => items.iter().collect(),
        SettingValue::Mapping(pairs) => pairs.iter().map(|(key, _)| key).collect(),
        _ => {
            report(setting.place, TAKES_NAMES.to_string());
            return None;
        }
    };
    Some(named(items, report, |name| {
        let mut read = EXTENSIONS_READ.into_iter();
        let found = read.find(|(known, _)| *known == name);
        found.map(|(_, syntax)| syntax).ok_or_else(|| {
            refusal(EXTENSIONS, name)
                .unwrap_or_else(|| "is no extension of MyST-Parser".to_string())
        })
    }))
}

/// The syntax that the rules named in `setting` read, or `None` when it is no
/// list. What is wrong goes to `report`.
pub(super) fn read_rules<P: Copy>(
    setting: &Setting<P>,
    report: &mut impl FnMut(P, String),
) -> Option<Syntax> {
    let items = listed(setting, report)?;
    Some(named(items, report, |name| {
        Feature::of_rule(name).ok_or_else(|| {
            refusal(RULES, name).unwrap_or_else(|| "is no rule of MyST-Parser".to_string())
        })
    }))
}

/// The languages named in `setting`, or `None` when it is no list. What is
/// wrong goes to `report`.
pub(super) fn read_languages<P: Copy>(
    setting: &Setting<P>,
    report: &mut impl FnMut(P, String),
) -> Option<BTreeSet<String>> {
    let items = listed(setting, report)?;
    Some(named(items, report, |name| Ok(name.to_string())))
}

/// The directives named in `setting`, that a fence names without braces, or
/// `None` when it is no list. What is wrong goes to `report`, also a name that
/// can stand behind no fence, of which MyST-Parser says nothing. The one of
/// these lists that MyST-Parser also takes as a set.
pub(super) fn read_bare_names<P: Copy>(
    setting: &Setting<P>,
    report: &mut impl FnMut(P, String),
) -> Option<BTreeSet<String>> {
    let is_wrong = |c: char| c.is_whitespace() || matches!(c, '{' | '}');
    let items = match &setting.value {
        SettingValue::Names(items) => items,
        _ => listed(setting, report)?,
    };
    Some(named(items, report, |name| {
        if name.is_empty() || name.contains(is_wrong) {
            return Err("is no name of a directive, such as `note`".to_string());
        }
        Ok(name.to_string())
    }))
}

const TAKES_NAMES: &str = "takes a list of names";

/// The items of `setting`, which has to be a list.
fn listed<'s, P: Copy>(
    setting: &'s Setting<P>,
    report: &mut impl FnMut(P, String),
) -> Option<&'s [Setting<P>]> {
    if let SettingValue::List(items) = &setting.value {
        return Some(items);
    }
    report(setting.place, TAKES_NAMES.to_string());
    None
}

/// What `find` finds by the names in `items`. What it says is wrong with one
/// goes to `report`, as does an item that is no name.
fn named<'s, T, C: FromIterator<T>, P: Copy + 's>(
    items: impl IntoIterator<Item = &'s Setting<P>>,
    report: &mut impl FnMut(P, String),
    find: impl Fn(&str) -> Result<T, String>,
) -> C {
    let mut read = |item: &Setting<P>| {
        let found = match item.text() {
            Some(name) => find(name).map_err(|reason| format!("names `{name}`, which {reason}")),
            None => Err(TAKES_NAMES.to_string()),
        };
        found.map_err(|message| report(item.place, message)).ok()
    };
    items.into_iter().filter_map(&mut read).collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::refused::SETTINGS;
    use super::*;

    /// The list of `names`, the first at 1, the second at 2 and so on.
    fn list(names: &[&str]) -> Vec<Setting<usize>> {
        let items = names.iter().zip(1..);
        items
            .map(|(name, place)| Setting {
                value: SettingValue::Text((*name).to_string()),
                place,
            })
            .collect()
    }

    /// `value`, at 0.
    const fn setting(value: SettingValue<usize>) -> Setting<usize> {
        Setting { value, place: 0 }
    }

    /// What `read` reports, each with its place.
    fn reported<T>(read: impl FnOnce(&mut dyn FnMut(usize, String)) -> T) -> (T, Vec<String>) {
        let mut found = Vec::new();
        let result = read(&mut |place, message| found.push(format!("{place} {message}")));
        (result, found)
    }

    #[test]
    fn test_every_extension_of_myst_parser_is_known() {
        // Given — the names `check_extensions` has in 5.2.1
        let names = "alert amsmath attrs_image attrs_inline attrs_block colon_fence deflist \
            dollarmath fieldlist gfm_autolink html_admonition html_image linkify replacements \
            section_ref smartquotes strikethrough substitution tasklist";
        let names: Vec<&str> = names.split_whitespace().collect();

        // When
        let all = setting(SettingValue::List(list(&names)));
        let (read, refused) = reported(|mut report| read_extensions(&all, &mut report));
        let wrong = setting(SettingValue::Names(list(&["a", "alert"])));
        let (alert, unknown) = reported(|mut report| read_extensions(&wrong, &mut report));

        // Then
        let every = EXTENSIONS_READ.map(|(_, syntax)| syntax);
        assert_eq!(read, Some(Syntax::from_iter(every)));
        assert_eq!(refused.len(), names.len() - EXTENSIONS_READ.len());
        assert!(refused.iter().all(|it| !it.contains("is no extension")));
        assert_eq!(alert, Some(Syntax::NONE.with(Feature::Alert)));
        assert_eq!(
            unknown,
            ["1 names `a`, which is no extension of MyST-Parser"]
        );
    }

    /// The page `name` of rinx's documentation, from behind `start`, up to
    /// `end` or its own end.
    fn part_of_page(name: &str, start: &str, end: &str) -> String {
        let page = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs")
            .join(name);
        let page = std::fs::read_to_string(page).expect("the page");
        let (_, part) = page.split_once(start).expect("the start");
        let (part, _) = part.split_once(end).unwrap_or((part, ""));
        part.to_string()
    }

    #[test]
    fn test_part_of_page_is_what_stands_between() {
        // Given / When
        let part = part_of_page("rules.rst", ".. _parser-", "\n");

        // Then
        assert_eq!(part, "config:");
    }

    #[test]
    fn test_myst_extension_names_are_those_that_can_be_enabled() {
        // When
        let names: Vec<&str> = myst_extension_names().collect();

        // Then
        assert_eq!(names.len(), EXTENSIONS_READ.len());
        assert!(names.contains(&"colon_fence"));
    }

    #[test]
    fn test_every_extension_and_setting_stands_on_the_compatibility_page() {
        // Given — the settings that exist are the arms in which they are read
        let refused = [EXTENSIONS, SETTINGS].concat();
        let extensions = EXTENSIONS_READ.map(|(name, _)| name);
        let arms = include_str!("settings.rs").lines().filter_map(|line| {
            let (name, _) = line.trim().strip_prefix('"')?.split_once("\" =>")?;
            Some(name)
        });
        let mut names: Vec<&str> = refused.iter().map(|(name, _)| *name).collect();
        names.extend(extensions);
        names.extend(arms);

        // When
        let section = part_of_page(
            "compatibility.rst",
            ".. _compatibility-myst:",
            "\nDiagnostics\n---",
        );
        names.retain(|name| !section.contains(&format!("``{name}``")));

        // Then
        assert_eq!(names, [""; 0]);
    }

    #[test]
    fn test_every_extension_has_an_example_in_the_documentation() {
        // Given — `attrs_image` is a part of `attrs_inline`, which has one
        let names = EXTENSIONS_READ.map(|(name, _)| name);
        let page = part_of_page("features/markdown/extensions.md", "# Optional syntax", "\0");

        // When
        let missing: Vec<&str> = names
            .into_iter()
            .filter(|name| *name != "attrs_image")
            .filter(|name| {
                let section = page.split_once(&format!("\n## {name}\n"));
                let section = section.and_then(|(_, rest)| rest.split("\n## ").next());
                !section.is_some_and(|text| text.contains("{myst-example}"))
            })
            .collect();

        // Then
        assert_eq!(missing, [""; 0]);
    }

    #[test]
    fn test_every_rule_of_myst_parser_is_known() {
        // Given — those `create_md_parser` gives with every extension there is
        let names = "amsmath attr autolink backticks balance_pairs block blockquote code \
            colon_fence deflist emphasis entity escape fence fieldlist footnote_def footnote_ref \
            fragments_join front_matter gfm_autolink_email gfm_autolink_protocol \
            gfm_autolink_www heading hr html_block html_inline image inline lheading link \
            linkify list math_block math_inline myst_block_break myst_line_comment myst_role \
            myst_target newline normalize paragraph reference replacements section_ref \
            smartquotes span strikethrough substitution_block substitution_inline table text \
            text_join wordcount";

        for name in names.split_whitespace() {
            // When
            let rules = setting(SettingValue::List(list(&[name])));
            let (syntax, faults) = reported(|mut report| read_rules(&rules, &mut report));

            // Then
            assert_eq!(faults.is_empty(), syntax != Some(Syntax::NONE), "{name}");
            assert!(!faults.concat().contains("is no rule"), "{name}");
        }
    }

    #[test]
    fn test_read_rules_leaves_out_what_is_wrong() {
        // Given
        let mut items = list(&["table", "tables", "text"]);
        items.push(Setting {
            value: SettingValue::Flag(true),
            place: 4,
        });
        let rules = setting(SettingValue::List(items));

        // When
        let (syntax, faults) = reported(|mut report| read_rules(&rules, &mut report));

        // Then
        assert_eq!(syntax, Some(Syntax::NONE.with(Feature::Table)));
        assert_eq!(
            faults,
            [
                "2 names `tables`, which is no rule of MyST-Parser",
                "3 names `text`, which is not supported by rinx: it reads no syntax by itself",
                "4 takes a list of names",
            ]
        );
    }

    #[test]
    fn test_read_languages_takes_any_name_in_a_list() {
        // Given
        let names = setting(SettingValue::List(list(&["python", "C++"])));
        let mapping = setting(SettingValue::Names(list(&["python"])));

        // When
        let (languages, faults) = reported(|mut report| read_languages(&names, &mut report));
        let (none, refused) = reported(|mut report| read_languages(&mapping, &mut report));

        // Then
        let expected = ["C++", "python"].map(str::to_string);
        assert_eq!(languages, Some(BTreeSet::from(expected)));
        assert_eq!((faults.len(), none), (0, None));
        assert_eq!(refused, ["0 takes a list of names"]);
    }

    #[test]
    fn test_read_bare_names_reports_what_no_fence_can_name() {
        // Given
        let names = ["{note}", "note note", "", "tip", "c:function"];
        let names = setting(SettingValue::List(list(&names)));

        // When
        let (read, faults) = reported(|mut report| read_bare_names(&names, &mut report));

        // Then
        let expected = ["c:function", "tip"].map(str::to_string);
        assert_eq!(read, Some(BTreeSet::from(expected)));
        assert_eq!(
            faults,
            [
                "1 names `{note}`, which is no name of a directive, such as `note`",
                "2 names `note note`, which is no name of a directive, such as `note`",
                "3 names ``, which is no name of a directive, such as `note`",
            ]
        );
    }

    #[test]
    fn test_read_extensions_takes_no_single_name() {
        // Given
        let name = setting(SettingValue::Text("deflist".to_string()));

        // When
        let (none, faults) = reported(|mut report| read_extensions(&name, &mut report));

        // Then
        assert_eq!(none, None);
        assert_eq!(faults, ["0 takes a list of names"]);
    }

    #[test]
    fn test_bare_names_are_also_read_from_a_set() {
        // Given
        let names = setting(SettingValue::Names(list(&["dot"])));

        // When
        let (read, faults) = reported(|mut report| read_bare_names(&names, &mut report));
        let (languages, _) = reported(|mut report| read_languages(&names, &mut report));

        // Then
        assert_eq!(read, Some(BTreeSet::from(["dot".to_string()])));
        assert_eq!((faults.len(), languages), (0, None));
    }
}
