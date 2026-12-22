//! Reading a role right where the scan resumed, without searching on
//! past it: each [`scan_patterns`] pattern anchored at the start of the text.
//!
//! An anchored pattern is a second copy to compile, since [`Regex`] cannot
//! match "only here" itself. Compiling every copy costs a `rinx parse`
//! process, which Bazel starts once per document, more than parsing a short
//! document does. So a copy is compiled only once its role is written where the
//! scan resumed: most documents need none.
//!
//! [`scan_patterns`]: super::regexes::scan_patterns

use std::sync::{LazyLock, OnceLock};

use regex::Regex;

use super::named_role::named_role_at;
use super::regexes::{Reads, ScanPattern, scan_patterns};
use super::simple_name::{is_joiner, is_name_char};

/// The anchored copy of every scan pattern, in the table's order, each
/// compiled when it is first needed.
pub(super) struct AnchoredPatterns {
    copies: Vec<OnceLock<Regex>>,
}

impl AnchoredPatterns {
    pub(super) fn new() -> Self {
        Self {
            copies: scan_patterns().map(|_| OnceLock::new()).collect(),
        }
    }

    /// The copies every scan of this process shares.
    pub(super) fn shared() -> &'static Self {
        static SHARED: LazyLock<AnchoredPatterns> = LazyLock::new(AnchoredPatterns::new);
        &SHARED
    }

    /// Just past the role that `pattern`, the table's entry at `index`, matches
    /// at the very start of `rest`, which begins with `opening`.
    pub(super) fn find(
        &self,
        index: usize,
        pattern: &ScanPattern,
        opening: Option<RoleOpening<'_>>,
        rest: &str,
    ) -> Option<usize> {
        let opening = opening?;
        match pattern.reads {
            Reads::RolesNamed { names, regex } => opening.is_named(names).then(|| {
                self.copies[index]
                    .get_or_init(|| Regex::new(&format!(r"\A(?:{})", regex.as_str())).unwrap())
                    .find(rest)
                    .map(|found| found.end())
            })?,
            Reads::AnyRole => named_role_at(rest),
        }
    }

    /// The `kind` tag of every pattern whose copy is compiled.
    #[cfg(test)]
    pub(super) fn compiled_kinds(&self) -> Vec<&'static str> {
        scan_patterns()
            .zip(&self.copies)
            .filter(|(_, copy)| copy.get().is_some())
            .map(|(pattern, _)| pattern.kind)
            .collect()
    }
}

/// The name of the role a text begins with, ``:name:` ``, less any domain or
/// `external:` prefix: what decides which patterns could match there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RoleOpening<'t>(&'t str);

impl<'t> RoleOpening<'t> {
    /// The role `rest` begins with, or `None` when none can start there.
    ///
    /// Reads no further than a role's prefix can reach, so asking it at every
    /// step of the scan does not cost the rest of the paragraph each time.
    pub(super) fn read(rest: &'t str) -> Option<Self> {
        let written = rest.strip_prefix(':')?;
        // An inventory's name may hold what no role's can.
        let name = written
            .strip_prefix("external+")
            .and_then(after_inventory_name)
            .unwrap_or(written);
        let end = name.find(|c: char| !(is_name_char(c) || is_joiner(c)))?;
        if !name[end..].starts_with('`') {
            return None;
        }
        let qualified = name[..end].strip_suffix(':')?;
        Some(Self(
            qualified
                .rsplit_once(':')
                .map_or(qualified, |(_, bare)| bare),
        ))
    }

    /// Whether the role is one of `names`, in any letter case.
    fn is_named(self, names: &[&str]) -> bool {
        names.iter().any(|name| name.eq_ignore_ascii_case(self.0))
    }
}

/// What follows the colon ending the inventory's name `text` starts with, or
/// `None` when something else ends it.
fn after_inventory_name(text: &str) -> Option<&str> {
    text[text.find(ends_inventory_name)?..].strip_prefix(':')
}

/// Whether `c` cannot be part of an inventory's name in a role's
/// `external+name:` prefix.
fn ends_inventory_name(c: char) -> bool {
    matches!(c, ':' | '`' | '<' | '>' | '+') || c.is_whitespace()
}

#[cfg(test)]
mod tests {
    use rinx_ast::Domain;

    use super::*;
    use crate::inline::regexes::ROLES;

    /// The kind and end of every pattern `anchored` matches at the start of
    /// `rest`.
    fn matches_at_start(anchored: &AnchoredPatterns, rest: &str) -> Vec<(&'static str, usize)> {
        let opening = RoleOpening::read(rest);
        scan_patterns()
            .enumerate()
            .filter_map(|(index, pattern)| {
                let found = anchored.find(index, &pattern, opening, rest)?;
                Some((pattern.kind, found))
            })
            .collect()
    }

    #[test]
    fn test_find_matches_what_each_pattern_finds_at_the_start() {
        // Given — every spelling of every role, and near misses
        let mut texts: Vec<String> = ROLES
            .iter()
            .flat_map(|role| {
                [Domain::Py, Domain::C]
                    .into_iter()
                    .flat_map(|domain| role.spec.spellings(domain))
            })
            .flat_map(|spelling| {
                ["", "external:", "external+a.b*:"]
                    .map(|prefix| format!(":{prefix}{spelling}:`x` :ref:`y`"))
            })
            .collect();
        texts.extend(
            [
                "`x`_ y",
                ":my-role_2:`x`",
                ":a.ref:`x`",
                ":é:`x`",
                ":ref-:`x`",
                ":cpp:func:`x`",
                ":external+a b:ref:`x`",
                ":external+a+b:ref:`x`",
                ":ref: `x`",
                ":ref:x :ref:`y`",
                "::ref:`x`",
                ":ref:`x",
                "a :ref:`x`",
                "",
            ]
            .map(String::from),
        );
        let anchored = AnchoredPatterns::new();

        for text in &texts {
            // When
            let found = matches_at_start(&anchored, text);

            // Then
            let expected: Vec<_> = scan_patterns()
                .filter_map(|pattern| {
                    let opened = text.find('`')? + 1;
                    pattern
                        .opens(text, opened)
                        .then_some((pattern.kind, opened))
                })
                .collect();
            assert_eq!(found, expected, "{text}");
        }
    }

    #[test]
    fn test_find_compiles_only_the_copies_that_could_match() {
        // Given
        for (rest, compiled) in [
            ("Hello.", vec![]),
            (": a definition of `x`", vec![]),
            (":sup:`2`", vec!["script"]),
            (":mine:`x`", vec![]),
            ("`x`_", vec![]),
        ] {
            let anchored = AnchoredPatterns::new();

            // When
            matches_at_start(&anchored, rest);

            // Then
            assert_eq!(anchored.compiled_kinds(), compiled, "{rest}");
        }
    }

    #[test]
    fn test_shared_is_one_set_of_copies() {
        // Given / When / Then
        assert!(std::ptr::eq(
            AnchoredPatterns::shared(),
            AnchoredPatterns::shared()
        ));
    }

    #[test]
    fn test_opening_read_names_the_role_without_its_prefixes() {
        // Given / When / Then
        for (rest, name) in [
            (":ref:`x`", "ref"),
            (":py:func:`x`", "func"),
            (":external:py:func:`x`", "func"),
            (":external+a.b*:pep-reference:`x`", "pep-reference"),
            (":a.b:`x`", "a.b"),
            (":x:é+2:`x`", "é+2"),
        ] {
            assert_eq!(RoleOpening::read(rest), Some(RoleOpening(name)), "{rest}");
        }
    }

    #[test]
    fn test_opening_read_refuses_where_no_role_can_start() {
        // Given / When / Then
        for rest in [
            "",
            "x",
            "`x`",
            ": x",
            ":ref: `x`",
            ":ref",
            ":ref`x`",
            ":external+a`x`",
        ] {
            assert_eq!(RoleOpening::read(rest), None, "{rest}");
        }
    }

    #[test]
    fn test_is_named_compares_the_whole_name() {
        // Given / When / Then
        assert!(RoleOpening("sup").is_named(&["sub", "sup"]));
        assert!(!RoleOpening("ref").is_named(&["sup"]));
    }

    #[test]
    fn test_after_inventory_name_needs_its_colon() {
        // Given / When / Then
        assert_eq!(after_inventory_name("a.b*:ref:`x`"), Some("ref:`x`"));
        assert_eq!(after_inventory_name("a+b:ref:`x`"), None);
        assert_eq!(after_inventory_name("a"), None);
    }

    #[test]
    fn test_ends_inventory_name_at_what_the_prefix_pattern_excludes() {
        // Given / When / Then
        assert!(
            [':', '`', '<', '>', '+', ' ']
                .into_iter()
                .all(ends_inventory_name)
        );
        assert!(!['a', '.', '*', '-'].into_iter().any(ends_inventory_name));
    }
}
