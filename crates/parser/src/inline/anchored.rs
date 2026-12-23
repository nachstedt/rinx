//! Reading a role or link right where the scan resumed, without searching on
//! past it: each [`scan_patterns`] pattern anchored at the start of the text.
//!
//! An anchored pattern is a second copy to compile, since [`Regex`] cannot
//! match "only here" itself. Compiling every copy costs a `rinx parse`
//! process, which Bazel starts once per document, more than parsing a short
//! document does. So a copy is compiled only once its role, or a link's
//! backquote, is written where the scan resumed: most documents need none.
//!
//! [`scan_patterns`]: super::regexes::scan_patterns

use std::sync::{LazyLock, OnceLock};

use regex::{Match, Regex};

use super::regexes::{Reads, ScanPattern, scan_patterns};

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

    /// What `pattern`, the table's entry at `index`, matches at the very
    /// start of `rest`, which begins with `opening`.
    pub(super) fn find<'t>(
        &self,
        index: usize,
        pattern: &ScanPattern,
        opening: Option<Opening<'_>>,
        rest: &'t str,
    ) -> Option<Match<'t>> {
        if !opening?.may_be_read_by(pattern.reads) {
            return None;
        }
        self.copies[index]
            .get_or_init(|| Regex::new(&format!(r"\A(?:{})", pattern.regex.as_str())).unwrap())
            .find(rest)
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

/// What a text begins with, as far as it decides which patterns could match
/// there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Opening<'t> {
    /// ``:name:` ``, with the name less any domain or `external:` prefix.
    Role(&'t str),
    /// A backquote.
    Backquote,
}

impl<'t> Opening<'t> {
    /// The opening `rest` begins with, or `None` when no role or link can
    /// start there.
    ///
    /// Reads no further than a role's prefix can reach, so asking it at every
    /// step of the scan does not cost the rest of the paragraph each time.
    pub(super) fn read(rest: &'t str) -> Option<Self> {
        if rest.starts_with('`') {
            return Some(Self::Backquote);
        }
        let mut name = rest.strip_prefix(':')?;
        // An inventory's name may hold what no role's can.
        if let Some(inventory) = name.strip_prefix("external+") {
            let (_, role) = inventory.split_once(|c: char| ends_inventory_name(c))?;
            if !inventory[..inventory.len() - role.len()].ends_with(':') {
                return None;
            }
            name = role;
        }
        let end =
            name.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':')))?;
        if !name[end..].starts_with('`') {
            return None;
        }
        let qualified = name[..end].strip_suffix(':')?;
        Some(Self::Role(
            qualified
                .rsplit_once(':')
                .map_or(qualified, |(_, bare)| bare),
        ))
    }

    fn may_be_read_by(self, reads: Reads) -> bool {
        match (self, reads) {
            (Self::Role(name), Reads::RolesNamed(names)) => names.contains(&name),
            (Self::Role(_), Reads::AnyRole) | (Self::Backquote, Reads::Link) => true,
            (Self::Role(_), Reads::Link)
            | (Self::Backquote, Reads::RolesNamed(_) | Reads::AnyRole) => false,
        }
    }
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
        let opening = Opening::read(rest);
        scan_patterns()
            .enumerate()
            .filter_map(|(index, pattern)| {
                let found = anchored.find(index, &pattern, opening, rest)?;
                Some((pattern.kind, found.end()))
            })
            .collect()
    }

    #[test]
    fn test_find_matches_what_each_pattern_finds_at_the_start() {
        // Given — every spelling of every role, each link, and near misses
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
                "`x`__ y",
                "`x` `y`_",
                ":my-role_2:`x`",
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
                    let found = pattern.regex.find(text).filter(|m| m.start() == 0)?;
                    Some((pattern.kind, found.end()))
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
            (":sup:`2`", vec!["script", "named_role"]),
            (":mine:`x`", vec!["named_role"]),
            ("`x`_", vec!["anon_phrased", "phrased"]),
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
        ] {
            assert_eq!(Opening::read(rest), Some(Opening::Role(name)), "{rest}");
        }
        assert_eq!(Opening::read("`x"), Some(Opening::Backquote));
    }

    #[test]
    fn test_opening_read_refuses_where_neither_can_start() {
        // Given / When / Then
        for rest in [
            "",
            "x",
            ": x",
            ":ref: `x`",
            ":ref",
            ":ref`x`",
            ":external+a`x`",
        ] {
            assert_eq!(Opening::read(rest), None, "{rest}");
        }
    }

    #[test]
    fn test_may_be_read_by_pairs_each_opening_with_its_patterns() {
        // Given
        let named = Reads::RolesNamed(&["sup"]);

        // When / Then
        assert!(Opening::Role("sup").may_be_read_by(named));
        assert!(!Opening::Role("ref").may_be_read_by(named));
        assert!(Opening::Role("ref").may_be_read_by(Reads::AnyRole));
        assert!(!Opening::Role("ref").may_be_read_by(Reads::Link));
        assert!(Opening::Backquote.may_be_read_by(Reads::Link));
        assert!(!Opening::Backquote.may_be_read_by(Reads::AnyRole));
        assert!(!Opening::Backquote.may_be_read_by(named));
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
