//! The `[myst]` table of a `rinx_parser.toml`: how Markdown is read.
//!
//! Its keys are the settings of MyST-Parser without the `myst_` they have in a
//! `conf.py`. One rinx does not have is refused by name, since leaving it out
//! would change what a page says without a word
//! (`docs/decisions/054-myst-markdown.md`, section 10).
//!
//! A page may set most of them again, under `myst:` in its front matter. Both
//! are read by [`read_settings`], from a [`Setting`] that knows its place.

mod names;
mod refused;
mod setting;
mod settings;
mod url_schemes;
mod writing;

pub use setting::{Setting, SettingValue};
pub use settings::{
    Fault, page_myst_setting_items, page_myst_setting_names, page_myst_setting_values,
};
pub(crate) use settings::{Scope, read_settings};
pub use url_schemes::{AddressConversion, UrlSchemes};
pub use writing::MystTable;

use std::collections::{BTreeMap, BTreeSet};

use rinx_markdown::{Feature, SubstitutionDelimiters, Syntax};
use rinx_template::{TemplateValue, UnreadValues};
use toml::Table;

use crate::SlugPreset;

/// How the Markdown documents of a library are read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MystConfig {
    /// `enable_extensions`: what is read besides what always is.
    pub extensions: Syntax,
    /// `colon_fence_exact_match`, `strikethrough_single_tilde`,
    /// `linkify_fuzzy_links` and those that start with `dmath_`: what changes how an extension reads.
    pub variants: Syntax,
    /// `disable_syntax`: what is not read, by the names of markdown-it's rules.
    pub disabled_syntax: Syntax,
    /// `heading_anchors`: which headings get a slug.
    pub heading_anchors: AnchorDepth,
    /// `heading_slug_func`: how it is made.
    pub heading_slug_func: SlugPreset,
    /// `heading_anchors_html_ids`: whether it is an id on the page too, so that
    /// an address from elsewhere may end in it.
    pub heading_anchors_html_ids: bool,
    /// `all_links_external`: whether every link leads to its address as written,
    /// whatever that names in the project.
    pub all_links_external: bool,
    /// `links_external_new_tab`: where a browser opens the address of a link.
    pub address_tab: AddressTab,
    /// `url_schemes`: the schemes of the addresses a link leads to as they are,
    /// and what it makes of them.
    pub url_schemes: UrlSchemes,
    /// `number_code_blocks`: the languages, as written behind a fence, whose
    /// code has numbered lines.
    pub number_code_blocks: BTreeSet<String>,
    /// `fence_as_directive`: what is a directive also without braces behind a
    /// fence.
    pub fence_as_directive: BTreeSet<String>,
    /// `title_to_header`: whether the `title` in front matter is also the
    /// page's first heading.
    pub title_to_header: bool,
    /// `enable_checkboxes`: whether the box of a task can be checked off.
    pub checkboxes: Checkboxes,
    /// `substitutions`: the values that a substitution may name.
    pub substitutions: BTreeMap<String, TemplateValue>,
    /// The other substitutions, whose values are not known: a `conf.py` computes
    /// them. A page that uses one is not wrong. No `rinx_parser.toml` has any.
    pub unread_substitutions: UnreadValues,
    /// `sub_delimiters`: what a substitution stands between.
    pub sub_delimiters: SubstitutionDelimiters,
}

/// What a reader can do with the boxes of a task list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Checkboxes {
    /// See them.
    #[default]
    Shown,
    /// Check them off, which nothing remembers.
    Enabled,
}

/// Where a browser opens the address a link leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AddressTab {
    /// In the tab of the page.
    #[default]
    Same,
    /// In one of its own.
    New,
}

impl MystConfig {
    /// What the grammar reads.
    #[must_use]
    pub const fn syntax(&self) -> Syntax {
        Syntax::MYST
            .with_all(self.extensions)
            .with_all(self.variants)
            .without_all(self.disabled_syntax)
    }
}

impl Default for MystConfig {
    fn default() -> Self {
        Self {
            extensions: Syntax::NONE,
            variants: Syntax::NONE
                .with(Feature::MathLabels)
                .with(Feature::MathSpaces)
                .with(Feature::MathDigits)
                .with(Feature::FuzzyLinks),
            disabled_syntax: Syntax::NONE,
            heading_anchors: AnchorDepth::default(),
            heading_slug_func: SlugPreset::default(),
            heading_anchors_html_ids: true,
            all_links_external: false,
            address_tab: AddressTab::default(),
            url_schemes: UrlSchemes::default(),
            number_code_blocks: BTreeSet::new(),
            fence_as_directive: BTreeSet::new(),
            title_to_header: false,
            checkboxes: Checkboxes::default(),
            substitutions: BTreeMap::new(),
            unread_substitutions: UnreadValues::default(),
            sub_delimiters: SubstitutionDelimiters::default(),
        }
    }
}

/// Down to which level headings get a slug: from 0, for none, to 7, as in
/// MyST-Parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AnchorDepth(u8);

impl AnchorDepth {
    /// The deepest there is.
    const MAX: u8 = 7;

    /// The depth `levels`, or `None` when that is more than there are.
    #[must_use]
    pub fn new(levels: u8) -> Option<Self> {
        (levels <= Self::MAX).then_some(Self(levels))
    }

    /// Whether a heading of level `level`, its number of `#`, gets a slug.
    #[must_use]
    pub const fn covers(self, level: u8) -> bool {
        level <= self.0
    }
}

/// The names of the settings rinx has: what a `conf.py` may set, behind a
/// `myst_`.
pub fn myst_setting_names() -> impl Iterator<Item = &'static str> {
    settings::READ.into_iter()
}

/// The names of the settings only MyST-Parser has, which [`read_myst_settings`]
/// refuses whatever their value.
pub fn refused_myst_setting_names() -> impl Iterator<Item = &'static str> {
    refused::SETTINGS.iter().map(|(name, _)| *name)
}

/// Whether `value` is what MyST-Parser has for `name`, one of
/// [`refused_myst_setting_names`], where it is not set. A project loses nothing
/// then.
#[must_use]
pub fn is_refused_myst_default<P>(name: &str, value: &SettingValue<P>) -> bool {
    refused::is_default(name, value)
}

/// How Markdown is read where `settings` are made, each a key without its
/// `myst_`, its place and its value.
///
/// What is wrong, or refused by rinx, is returned with its place, and leaves
/// its setting at the default, or its item out of a list. So a project of
/// Sphinx is read as closely as it can be. A `rinx_parser.toml`, which is
/// written for rinx, is refused as a whole instead.
pub fn read_myst_settings<'k, P: Copy>(
    settings: impl Iterator<Item = (&'k str, P, Setting<P>)>,
) -> (MystConfig, Vec<Fault<P>>) {
    let mut config = MystConfig::default();
    let faults = read_settings(settings, Scope::Library, &mut config);
    (config, faults)
}

/// Reads the `[myst]` table `table`.
///
/// # Errors
///
/// One message per fault, each naming its key: one MyST-Parser does not have,
/// one rinx does not, or a value of the wrong kind.
pub(super) fn read_myst_config(table: &Table) -> Result<MystConfig, Vec<String>> {
    let settings = table.iter();
    let settings = settings.map(|(key, value)| (key.as_str(), (), Setting::from(value)));
    let (config, faults) = read_myst_settings(settings);
    if faults.is_empty() {
        Ok(config)
    } else {
        Err(faults.iter().map(|fault| fault.message("myst.")).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the `[myst]` table `text` holds.
    fn read(text: &str) -> Result<MystConfig, Vec<String>> {
        read_myst_config(&text.parse().expect("valid TOML"))
    }

    #[test]
    fn test_the_defaults_are_those_of_myst_parser() {
        // Given / When
        let config = read("").expect("a configuration");

        // Then
        assert_eq!(config, MystConfig::default());
        assert!(!config.heading_anchors.covers(1));
        assert_eq!(config.heading_slug_func, SlugPreset::Github);
        assert!(config.heading_anchors_html_ids && !config.all_links_external);
        let variants = [
            Feature::MathLabels,
            Feature::MathSpaces,
            Feature::MathDigits,
            Feature::FuzzyLinks,
        ];
        assert_eq!(config.variants, Syntax::from_iter(variants));
    }

    #[test]
    fn test_every_setting_is_read() {
        // Given
        let text = "heading_anchors = 2\nheading_slug_func = \"gitlab\"\n\
                    heading_anchors_html_ids = false\nall_links_external = true\n\
                    disable_syntax = [\"table\"]\nnumber_code_blocks = [\"python\"]\nfence_as_directive = [\"note\"]\n\
                    title_to_header = true\nenable_extensions = [\"alert\"]\n\
                    colon_fence_exact_match = true\nenable_checkboxes = true\n\
                    strikethrough_single_tilde = true\ndmath_double_inline = true\n\
                    dmath_allow_labels = false\ndmath_allow_space = false\n\
                    dmath_allow_digits = false\nlinkify_fuzzy_links = false\n\
                    links_external_new_tab = true\nurl_schemes = [\"a\"]\n\
                    sub_delimiters = [\"|\", \"|\"]\nsubstitutions = { a = 1 }\n";

        // When / Then
        assert_eq!(
            read(text),
            Ok(MystConfig {
                extensions: Syntax::NONE.with(Feature::Alert),
                variants: Syntax::NONE
                    .with(Feature::ExactColonFence)
                    .with(Feature::SingleTilde)
                    .with(Feature::DoubleInlineMath),
                disabled_syntax: Syntax::NONE.with(Feature::Table),
                heading_anchors: AnchorDepth(2),
                heading_slug_func: SlugPreset::Gitlab,
                heading_anchors_html_ids: false,
                all_links_external: true,
                address_tab: AddressTab::New,
                url_schemes: UrlSchemes::as_written(["a"]),
                number_code_blocks: BTreeSet::from(["python".to_string()]),
                fence_as_directive: BTreeSet::from(["note".to_string()]),
                title_to_header: true,
                checkboxes: Checkboxes::Enabled,
                substitutions: BTreeMap::from([("a".to_string(), TemplateValue::integer("1"))]),
                unread_substitutions: UnreadValues::default(),
                sub_delimiters: SubstitutionDelimiters {
                    open: '|',
                    close: '|'
                },
            })
        );
    }

    #[test]
    fn test_syntax_lacks_what_is_disabled() {
        // Given
        let config = read("disable_syntax = [\"table\", \"emphasis\"]").expect("valid");

        // When
        let syntax = config.syntax();

        // Then
        let default = MystConfig::default();
        assert_eq!(default.syntax(), Syntax::MYST.with_all(default.variants));
        let expected = default.syntax().without(Feature::Table);
        assert_eq!(syntax, expected.without(Feature::Emphasis));
    }

    #[test]
    fn test_syntax_has_the_extensions_that_are_not_disabled() {
        // Given
        let text = "enable_extensions = [\"colon_fence\", \"alert\"]\n\
                    colon_fence_exact_match = true\ndisable_syntax = [\"colon_fence\"]\n";

        // When
        let syntax = read(text).expect("valid").syntax();

        // Then
        let expected = MystConfig::default().syntax().with(Feature::Alert);
        assert_eq!(syntax, expected.with(Feature::ExactColonFence));
    }

    #[test]
    fn test_a_depth_covers_the_levels_down_to_it() {
        // Given
        let depth = AnchorDepth::new(2).expect("a depth");

        // When / Then
        assert_eq!(
            [1, 2, 3].map(|level| depth.covers(level)),
            [true, true, false]
        );
        assert_eq!(AnchorDepth::new(8), None);
    }

    #[test]
    fn test_every_fault_is_reported_with_its_key() {
        // Given
        let text = "heading_anchors = 8\nheading_slug_func = \"a.b\"\n\
                    all_links_external = 1\nhtml_meta = 1\n\
                    words_per_minute = 1\nheading_anchor = 1\n";

        // When
        let errors = read(text).expect_err("faults");

        // Then
        let expected = [
            "`myst.all_links_external` is either true or false",
            "`myst.heading_anchor` is no setting of MyST-Parser",
            "`myst.heading_anchors` takes a number from 0 to 7",
            "`myst.heading_slug_func` takes one of \"docutils\", \"github\", \"gitlab\", since rinx runs no Python",
            "`myst.html_meta` is not supported by rinx: rinx writes no `<meta>` elements of a page's own",
            "`myst.words_per_minute` is not supported by rinx: rinx counts no words",
        ];
        let mut errors = errors;
        errors.sort();
        assert_eq!(errors, expected);
    }

    #[test]
    fn test_no_depth_or_preset_of_another_kind_is_read() {
        // Given / When / Then
        for text in [
            "heading_anchors = -1",
            "heading_anchors = \"2\"",
            "heading_anchors = 300",
            "heading_slug_func = \"GitHub\"",
            "heading_slug_func = 1",
            "heading_anchors_html_ids = \"yes\"",
        ] {
            assert!(read(text).is_err(), "{text}");
        }
    }

    #[test]
    fn test_every_setting_of_myst_parser_is_read_or_refused() {
        // Given — the fields of `MdParserConfig` in 5.2.1
        let fields = "commonmark_only gfm_only enable_extensions disable_syntax \
            all_links_external links_external_new_tab url_schemes ref_domains \
            fence_as_directive number_code_blocks title_to_header heading_anchors \
            heading_slug_func heading_anchors_html_ids html_meta footnote_sort \
            footnote_transition words_per_minute substitutions sub_delimiters \
            linkify_fuzzy_links dmath_allow_labels dmath_allow_space dmath_allow_digits \
            dmath_double_inline update_mathjax mathjax_classes enable_checkboxes \
            strikethrough_single_tilde colon_fence_exact_match suppress_warnings \
            highlight_code_blocks inventories";

        for field in fields.split_whitespace() {
            // When — no setting takes a date
            let errors = read(&format!("{field} = 2000-01-01")).expect_err("a fault");

            // Then
            assert!(!errors[0].contains("is no setting"), "{errors:?}");
        }
    }
}
