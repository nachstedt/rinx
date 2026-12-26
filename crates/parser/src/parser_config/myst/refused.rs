//! What MyST-Parser has and rinx does not: settings, extensions and rules.
//!
//! This is the one place that says so. A step of `docs/dev/myst-roadmap.md`
//! that brings one takes it out here.

/// Why something MyST-Parser has cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Refusal {
    /// The step of `docs/dev/myst-roadmap.md` that brings it.
    Step(u8),
    /// It never will be, for this reason.
    Never(&'static str),
}

/// What needs Sphinx's own part of MyST-Parser gone.
const WITHOUT_SPHINX: &str = "MyST-Parser reads it only where Sphinx does not run";

/// MyST-Parser's other settings, in the order of its documentation.
pub(super) const SETTINGS: &[(&str, Refusal)] = &[
    (
        "commonmark_only",
        Refusal::Never("a page could use nothing of rinx without directives and roles"),
    ),
    (
        "gfm_only",
        Refusal::Never("a page could use nothing of rinx without directives and roles"),
    ),
    ("links_external_new_tab", Refusal::Step(17)),
    ("url_schemes", Refusal::Step(17)),
    (
        "ref_domains",
        Refusal::Never(
            "a link that could mean several things is reported with the roles that tell them apart",
        ),
    ),
    ("fence_as_directive", Refusal::Step(17)),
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

/// The extensions, those of `enable_extensions`.
pub(super) const EXTENSIONS: &[(&str, Refusal)] = &[
    ("alert", Refusal::Step(14)),
    ("amsmath", Refusal::Step(15)),
    ("attrs_block", Refusal::Step(17)),
    (
        "attrs_image",
        Refusal::Never("MyST-Parser gives it up in favour of `attrs_inline`"),
    ),
    ("attrs_inline", Refusal::Step(17)),
    ("colon_fence", Refusal::Step(14)),
    ("deflist", Refusal::Step(14)),
    ("dollarmath", Refusal::Step(15)),
    (
        "fieldlist",
        Refusal::Never("rinx reads no field list but the one at the head of a document"),
    ),
    ("gfm_autolink", Refusal::Step(16)),
    ("html_admonition", Refusal::Step(17)),
    ("html_image", Refusal::Step(17)),
    ("linkify", Refusal::Step(16)),
    ("replacements", Refusal::Step(16)),
    (
        "section_ref",
        Refusal::Never("rinx reads no `§1.2` as a link to a section"),
    ),
    ("smartquotes", Refusal::Step(16)),
    ("strikethrough", Refusal::Step(14)),
    ("substitution", Refusal::Step(16)),
    ("tasklist", Refusal::Step(14)),
];

/// Why a rule by which markdown-it puts its text together stays.
const NOT_SYNTAX: Refusal = Refusal::Never("it reads no syntax by itself");

/// The rules `disable_syntax` may name in MyST-Parser: those of the extensions
/// above, and those that read no syntax.
pub(super) const RULES: &[(&str, Refusal)] = &[
    ("amsmath", Refusal::Step(15)),
    ("attr", Refusal::Step(17)),
    ("balance_pairs", NOT_SYNTAX),
    ("block", NOT_SYNTAX),
    ("colon_fence", Refusal::Step(14)),
    ("deflist", Refusal::Step(14)),
    (
        "fieldlist",
        Refusal::Never("rinx does not have the extension either"),
    ),
    ("fragments_join", NOT_SYNTAX),
    ("gfm_autolink_email", Refusal::Step(16)),
    ("gfm_autolink_protocol", Refusal::Step(16)),
    ("gfm_autolink_www", Refusal::Step(16)),
    ("inline", NOT_SYNTAX),
    ("linkify", Refusal::Step(16)),
    ("math_block", Refusal::Step(15)),
    ("math_inline", Refusal::Step(15)),
    ("normalize", NOT_SYNTAX),
    ("paragraph", NOT_SYNTAX),
    ("replacements", Refusal::Step(16)),
    (
        "section_ref",
        Refusal::Never("rinx does not have the extension either"),
    ),
    ("smartquotes", Refusal::Step(16)),
    ("span", Refusal::Step(17)),
    ("strikethrough", Refusal::Step(14)),
    ("substitution_block", Refusal::Step(16)),
    ("substitution_inline", Refusal::Step(16)),
    ("text", NOT_SYNTAX),
    ("text_join", NOT_SYNTAX),
    ("wordcount", NOT_SYNTAX),
];

/// What the author is told who names `name`, which rinx does not have, `table`
/// being what it is one of. `None` when MyST-Parser does not have it either.
pub(super) fn refusal(table: &[(&str, Refusal)], name: &str) -> Option<String> {
    let (_, refusal) = table.iter().find(|(known, _)| *known == name)?;
    Some(match refusal {
        Refusal::Step(step) => {
            format!("is not supported by rinx yet (step {step} of docs/dev/myst-roadmap.md)")
        }
        Refusal::Never(reason) => format!("is not supported by rinx: {reason}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_refusal_says_whether_it_will_come() {
        // Given
        let refused = |name| refusal(SETTINGS, name);

        // When / Then
        assert_eq!(
            refused("dmath_allow_space").as_deref(),
            Some("is not supported by rinx yet (step 15 of docs/dev/myst-roadmap.md)")
        );
        assert_eq!(
            refused("words_per_minute").as_deref(),
            Some("is not supported by rinx: rinx counts no words")
        );
        assert_eq!(refused("heading_anchors"), None);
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
