//! The `[myst]` table of a `rinx_parser.toml`: how Markdown is read.
//!
//! Its keys are the settings of MyST-Parser without the `myst_` they have in a
//! `conf.py`. One rinx does not have is refused by name, since leaving it out
//! would change what a page says without a word
//! (`docs/decisions/054-myst-markdown.md`, section 10).

use toml::{Table, Value};

use crate::SlugPreset;

/// How the Markdown documents of a library are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MystConfig {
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
}

impl Default for MystConfig {
    fn default() -> Self {
        Self {
            heading_anchors: AnchorDepth::default(),
            heading_slug_func: SlugPreset::default(),
            heading_anchors_html_ids: true,
            all_links_external: false,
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

/// Why a setting MyST-Parser has cannot be set.
#[derive(Debug, Clone, Copy)]
enum Refusal {
    /// The step of `docs/dev/myst-roadmap.md` that brings it.
    Step(u8),
    /// It never will be, for this reason.
    Never(&'static str),
}

/// What needs Sphinx's own part of MyST-Parser gone.
const WITHOUT_SPHINX: &str = "MyST-Parser reads it only where Sphinx does not run";

/// MyST-Parser's other settings, in the order of its documentation.
const REFUSED: &[(&str, Refusal)] = &[
    (
        "commonmark_only",
        Refusal::Never("a page could use nothing of rinx without directives and roles"),
    ),
    (
        "gfm_only",
        Refusal::Never("a page could use nothing of rinx without directives and roles"),
    ),
    ("enable_extensions", Refusal::Step(14)),
    ("disable_syntax", Refusal::Step(14)),
    ("links_external_new_tab", Refusal::Step(17)),
    ("url_schemes", Refusal::Step(17)),
    (
        "ref_domains",
        Refusal::Never(
            "a link that could mean several things is reported with the roles that tell them apart",
        ),
    ),
    ("fence_as_directive", Refusal::Step(17)),
    ("number_code_blocks", Refusal::Step(14)),
    ("title_to_header", Refusal::Step(14)),
    (
        "html_meta",
        Refusal::Never("rinx writes no `<meta>` elements of a page's own"),
    ),
    (
        "footnote_sort",
        Refusal::Never("rinx does not support footnotes"),
    ),
    (
        "footnote_transition",
        Refusal::Never("rinx does not support footnotes"),
    ),
    ("words_per_minute", Refusal::Never("rinx counts no words")),
    ("substitutions", Refusal::Step(16)),
    ("sub_delimiters", Refusal::Step(16)),
    ("linkify_fuzzy_links", Refusal::Step(16)),
    ("dmath_allow_labels", Refusal::Step(15)),
    ("dmath_allow_space", Refusal::Step(15)),
    ("dmath_allow_digits", Refusal::Step(15)),
    ("dmath_double_inline", Refusal::Step(15)),
    (
        "update_mathjax",
        Refusal::Never("rinx writes MathML and needs no MathJax"),
    ),
    (
        "mathjax_classes",
        Refusal::Never("rinx writes MathML and needs no MathJax"),
    ),
    ("enable_checkboxes", Refusal::Step(14)),
    ("strikethrough_single_tilde", Refusal::Step(14)),
    ("colon_fence_exact_match", Refusal::Step(14)),
    (
        "suppress_warnings",
        Refusal::Never("a comment `% noqa: code` above a block suppresses its diagnostics"),
    ),
    ("highlight_code_blocks", Refusal::Never(WITHOUT_SPHINX)),
    ("inventories", Refusal::Never(WITHOUT_SPHINX)),
];

/// Reads the `[myst]` table `table`.
///
/// # Errors
///
/// One message per fault, each naming its key: one MyST-Parser does not have,
/// one rinx does not, or a value of the wrong kind.
pub(super) fn read_myst_config(table: &Table) -> Result<MystConfig, Vec<String>> {
    let mut config = MystConfig::default();
    let mut errors = Vec::new();
    for (key, value) in table {
        if let Err(error) = read_setting(key, value, &mut config) {
            errors.push(format!("`myst.{key}` {error}"));
        }
    }
    if errors.is_empty() {
        Ok(config)
    } else {
        Err(errors)
    }
}

/// Sets what `key` names in `config` to `value`, or says what is wrong with it.
fn read_setting(key: &str, value: &Value, config: &mut MystConfig) -> Result<(), String> {
    match key {
        "heading_anchors" => config.heading_anchors = read_depth(value)?,
        "heading_slug_func" => config.heading_slug_func = read_preset(value)?,
        "heading_anchors_html_ids" => config.heading_anchors_html_ids = read_flag(value)?,
        "all_links_external" => config.all_links_external = read_flag(value)?,
        _ => return Err(refusal(key)),
    }
    Ok(())
}

/// What a file is told that sets `key`, which is none of rinx's.
fn refusal(key: &str) -> String {
    let known = REFUSED.iter().find(|(name, _)| *name == key);
    match known {
        Some((_, Refusal::Step(step))) => {
            format!("is not supported by rinx yet (step {step} of docs/dev/myst-roadmap.md)")
        }
        Some((_, Refusal::Never(reason))) => format!("is not supported by rinx: {reason}"),
        None => "is no setting of MyST-Parser".to_string(),
    }
}

fn read_flag(value: &Value) -> Result<bool, String> {
    let flag = value.as_bool();
    flag.ok_or_else(|| "takes `true` or `false`".to_string())
}

fn read_depth(value: &Value) -> Result<AnchorDepth, String> {
    let levels = value.as_integer().and_then(|level| level.try_into().ok());
    let depth = levels.and_then(AnchorDepth::new);
    depth.ok_or_else(|| format!("takes a number from 0 to {}", AnchorDepth::MAX))
}

fn read_preset(value: &Value) -> Result<SlugPreset, String> {
    if let Some(preset) = value.as_str().and_then(SlugPreset::from_name) {
        return Ok(preset);
    }
    let names = SlugPreset::ALL.map(|preset| format!("\"{}\"", preset.name()));
    let is_import = value.as_str().is_some_and(|name| name.contains('.'));
    let reason = if is_import {
        ", since rinx runs no Python"
    } else {
        ""
    };
    Err(format!("takes one of {}{reason}", names.join(", ")))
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
    }

    #[test]
    fn test_every_setting_is_read() {
        // Given
        let text = "heading_anchors = 2\nheading_slug_func = \"gitlab\"\n\
                    heading_anchors_html_ids = false\nall_links_external = true\n";

        // When / Then
        assert_eq!(
            read(text),
            Ok(MystConfig {
                heading_anchors: AnchorDepth(2),
                heading_slug_func: SlugPreset::Gitlab,
                heading_anchors_html_ids: false,
                all_links_external: true,
            })
        );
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
                    all_links_external = 1\ndmath_allow_space = true\n\
                    words_per_minute = 1\nheading_anchor = 1\n";

        // When
        let errors = read(text).expect_err("faults");

        // Then
        let expected = [
            "`myst.all_links_external` takes `true` or `false`",
            "`myst.dmath_allow_space` is not supported by rinx yet (step 15 of docs/dev/myst-roadmap.md)",
            "`myst.heading_anchor` is no setting of MyST-Parser",
            "`myst.heading_anchors` takes a number from 0 to 7",
            "`myst.heading_slug_func` takes one of \"docutils\", \"github\", \"gitlab\", since rinx runs no Python",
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
