//! What MyST-Parser has and rinx does not: settings, extensions and rules.
//!
//! This is the one place that says so, each with the reason why it stays so.

use super::setting::SettingValue;

/// What needs Sphinx's own part of MyST-Parser gone.
const WITHOUT_SPHINX: &str = "MyST-Parser reads it only where Sphinx does not run";

/// MyST-Parser's other settings, in the order of its documentation.
pub(super) const SETTINGS: &[(&str, &str)] = &[
    (
        "commonmark_only",
        "a page could use nothing of rinx without directives and roles",
    ),
    (
        "gfm_only",
        "a page could use nothing of rinx without directives and roles",
    ),
    (
        "ref_domains",
        "a link that could mean several things is reported with the roles that tell them apart",
    ),
    (
        "html_meta",
        "rinx writes no `<meta>` elements of a page's own",
    ),
    ("footnote_sort", "rinx does not support footnotes"),
    ("footnote_transition", "rinx does not support footnotes"),
    ("words_per_minute", "rinx counts no words"),
    ("update_mathjax", "rinx writes MathML and needs no MathJax"),
    ("mathjax_classes", "rinx writes MathML and needs no MathJax"),
    (
        "suppress_warnings",
        "a comment `% noqa: code` above a block suppresses its diagnostics",
    ),
    ("highlight_code_blocks", WITHOUT_SPHINX),
    ("inventories", WITHOUT_SPHINX),
];

/// Whether `value` is the default that MyST-Parser has for `name`, one of
/// [`SETTINGS`].
pub(super) fn is_default<P>(name: &str, value: &SettingValue<P>) -> bool {
    match (name, value) {
        ("commonmark_only" | "gfm_only", SettingValue::Flag(on)) => !on,
        (
            "footnote_sort" | "footnote_transition" | "update_mathjax" | "highlight_code_blocks",
            SettingValue::Flag(on),
        ) => *on,
        ("ref_domains", SettingValue::Null) => true,
        ("html_meta" | "inventories", SettingValue::Mapping(pairs)) => pairs.is_empty(),
        ("suppress_warnings", SettingValue::List(items)) => items.is_empty(),
        ("words_per_minute", SettingValue::Number(number)) => number == "200",
        ("mathjax_classes", SettingValue::Text(classes)) => {
            classes == "tex2jax_process|mathjax_process|math|output_area"
        }
        _ => false,
    }
}

/// The extensions, those of `enable_extensions`.
pub(super) const EXTENSIONS: &[(&str, &str)] = &[
    (
        "fieldlist",
        "rinx reads no field list but the one at the head of a document",
    ),
    ("section_ref", "rinx reads no `§1.2` as a link to a section"),
];

/// Why a rule by which markdown-it puts its text together stays.
const NOT_SYNTAX: &str = "it reads no syntax by itself";

/// The rules `disable_syntax` may name in MyST-Parser: those of the extensions
/// above, and those that read no syntax.
pub(super) const RULES: &[(&str, &str)] = &[
    ("balance_pairs", NOT_SYNTAX),
    ("block", NOT_SYNTAX),
    ("fieldlist", "rinx does not have the extension either"),
    ("fragments_join", NOT_SYNTAX),
    ("inline", NOT_SYNTAX),
    ("normalize", NOT_SYNTAX),
    ("paragraph", NOT_SYNTAX),
    ("section_ref", "rinx does not have the extension either"),
    ("text", NOT_SYNTAX),
    ("text_join", NOT_SYNTAX),
    ("wordcount", NOT_SYNTAX),
];

/// What the author is told who names `name`, which rinx does not have, `table`
/// being what it is one of. `None` when MyST-Parser does not have it either.
pub(super) fn refusal(table: &[(&str, &str)], name: &str) -> Option<String> {
    let (_, reason) = table.iter().find(|(known, _)| *known == name)?;
    Some(format!("is not supported by rinx: {reason}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_refusal_gives_the_reason() {
        // Given
        let refused = |name| refusal(SETTINGS, name);

        // When / Then
        assert_eq!(
            refused("words_per_minute").as_deref(),
            Some("is not supported by rinx: rinx counts no words")
        );
        assert_eq!(refused("heading_anchors"), None);
    }

    #[test]
    fn test_is_default_knows_the_values_of_myst_parser() {
        // Given — `MdParserConfig`
        let text = |text: &str| SettingValue::Text(text.to_string());
        let number = |number: &str| SettingValue::Number(number.to_string());
        let classes = text("tex2jax_process|mathjax_process|math|output_area");
        let defaults: [(&str, SettingValue<()>); 12] = [
            ("commonmark_only", SettingValue::Flag(false)),
            ("gfm_only", SettingValue::Flag(false)),
            ("ref_domains", SettingValue::Null),
            ("html_meta", SettingValue::Mapping(Vec::new())),
            ("footnote_sort", SettingValue::Flag(true)),
            ("footnote_transition", SettingValue::Flag(true)),
            ("words_per_minute", number("200")),
            ("update_mathjax", SettingValue::Flag(true)),
            ("mathjax_classes", classes),
            ("suppress_warnings", SettingValue::List(Vec::new())),
            ("highlight_code_blocks", SettingValue::Flag(true)),
            ("inventories", SettingValue::Mapping(Vec::new())),
        ];
        assert_eq!(defaults.len(), SETTINGS.len());

        for (name, default) in &defaults {
            // When / Then
            assert!(is_default(name, default), "{name}");
            for other in [
                SettingValue::Other,
                SettingValue::Flag(*name != "commonmark_only" && *name != "gfm_only"),
            ] {
                assert!(*default == other || !is_default(name, &other), "{name}");
            }
        }
    }

    #[test]
    fn test_nothing_is_refused_twice() {
        for table in [SETTINGS, EXTENSIONS, RULES] {
            // Given
            let mut names: Vec<&str> = table.iter().map(|(name, _)| *name).collect();

            // When
            names.sort_unstable();
            names.dedup();

            // Then
            assert_eq!(names.len(), table.len());
        }
    }
}
