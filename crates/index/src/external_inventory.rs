//! Another site's `objects.inv`, as this site's index holds it: declared
//! under a local name, keyed for lookup, and knowing where its pages live.

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{InventoryFilter, InventoryMatcher, TargetName};
use rinx_inventory::{EntryType, Inventory, InventoryName};
use serde::{Deserialize, Serialize};

/// Why no inventory may be called `name`, the namespace of `user`: what to say of it
/// for the build as for the language server.
#[must_use]
pub fn name_shared_with_inventory(name: &str, user: &str) -> String {
    format!(
        "'{name}' is the name of an inventory and the namespace of '{user}', so the prefix \
         '{name}:' could mean either: give the inventory another `inventory_name`, or the \
         library of '{user}' another `namespace`"
    )
}

/// An inventory this site links into — Sphinx's `intersphinx_mapping` entry.
///
/// Held in the index rather than handed to each render action separately,
/// so that every phase resolving a reference searches one universe, and a
/// render finds external targets without being told about them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalInventory {
    /// The name a document writes to pick this inventory out.
    pub name: InventoryName,
    /// Where the inventory's pages are published: an absolute URL
    /// (`https://docs.python.org/3/`) or a path relative to *this* site's
    /// root (`../api/`) for a sibling site deployed next to it.
    pub base_url: String,
    pub project: String,
    pub version: String,
    /// Every target, by type and then by [`lookup_key`]. Several share a key
    /// where the inventory lists a label or a term in more than one case, in
    /// its order.
    pub targets: BTreeMap<EntryType, BTreeMap<String, Vec<ExternalTarget>>>,
}

/// One target of an [`ExternalInventory`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalTarget {
    /// The name as the inventory spells it.
    pub name: String,
    /// Where the target lives, relative to the inventory's `base_url`.
    pub uri: String,
    /// The text a reference with no explicit title shows, if not the name.
    pub display_name: Option<String>,
}

impl ExternalTarget {
    /// The text a reference to this target shows when the author wrote none.
    #[must_use]
    pub fn display_text(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.name)
    }
}

impl ExternalInventory {
    /// Keys a read inventory for lookup. When one name appears twice under
    /// the same type the first entry wins, as Sphinx keeps a module's first
    /// entry.
    #[must_use]
    pub fn new(name: InventoryName, base_url: String, inventory: Inventory) -> Self {
        let mut targets: BTreeMap<EntryType, BTreeMap<String, Vec<ExternalTarget>>> =
            BTreeMap::new();
        for entry in inventory.entries {
            let key = lookup_key(&entry.entry_type, &entry.name);
            let listed = targets
                .entry(entry.entry_type)
                .or_default()
                .entry(key)
                .or_default();
            if listed.iter().all(|target| target.name != entry.name) {
                listed.push(ExternalTarget {
                    name: entry.name,
                    uri: entry.uri,
                    display_name: entry.display_name,
                });
            }
        }
        Self {
            name,
            base_url,
            project: inventory.project,
            version: inventory.version,
            targets,
        }
    }

    /// The target of type `entry_type` (`py:class`) named `name`, if listed.
    ///
    /// A label or a term listed in several cases is the one spelled `name`,
    /// else the first, as intersphinx searches: which of them a site means is
    /// not this one's to settle, and its order does not depend on the build.
    #[must_use]
    pub fn lookup(&self, entry_type: &str, name: &str) -> Option<&ExternalTarget> {
        let entry_type = EntryType::new(entry_type).ok()?;
        let listed = self
            .targets
            .get(&entry_type)?
            .get(&lookup_key(&entry_type, name))?;
        listed
            .iter()
            .find(|target| target.name == name)
            .or_else(|| listed.first())
    }

    /// The href a page at `doc_path` links `target` by.
    ///
    /// An absolute base is simply joined. A site-relative one is first joined
    /// and then made relative to the page, since a page two directories deep
    /// must climb out of them to reach a sibling site — the same
    /// relativization [`crate::relative_doc_href`] gives an internal link.
    #[must_use]
    pub fn href(&self, target: &ExternalTarget, doc_path: &str) -> String {
        let joined = join_uri(&self.base_url, &target.uri);
        if is_absolute(&self.base_url) {
            return joined;
        }
        let (path, fragment) = match joined.split_once('#') {
            Some((path, fragment)) => (path, Some(fragment)),
            None => (joined.as_str(), None),
        };
        let page_dir = std::path::Path::new(doc_path)
            .parent()
            .unwrap_or_else(|| std::path::Path::new(""));
        let relative = pathdiff::diff_paths(path, page_dir)
            .map_or_else(|| path.to_string(), |p| p.display().to_string());
        match fragment {
            Some(fragment) => format!("{relative}#{fragment}"),
            None => relative,
        }
    }

    /// What `matcher` matches here, each with its type, in the order of the
    /// types and names. A name without a wildcard is looked up, not compared
    /// with every listing.
    pub fn matches<'a>(
        &'a self,
        matcher: &InventoryMatcher,
    ) -> impl Iterator<Item = (&'a EntryType, &'a ExternalTarget)> {
        self.targets
            .iter()
            .filter(|(entry_type, _)| {
                matcher.matches_inventory(self.name.as_str())
                    && matcher.matches_type(entry_type.as_str())
            })
            .flat_map(|(entry_type, targets)| {
                let named = matcher
                    .literal_name()
                    .map(|name| lookup_key(entry_type, name));
                let (one, all) = match named {
                    Some(key) => (targets.get(&key), None),
                    None => (None, Some(targets.values())),
                };
                one.into_iter()
                    .chain(all.into_iter().flatten())
                    .flatten()
                    .filter(|target| matcher.matches_name(&target.name))
                    .map(move |target| (entry_type, target))
            })
    }

    /// Keeps only the targets some reference could resolve to, given every
    /// target a document of the site writes — so the index every render action
    /// loads carries what the site links to rather than the whole of every
    /// inventory it declares.
    ///
    /// Exact rather than heuristic, because an external lookup is: it tries the
    /// target as written, the part after a `name:` prefix, and — for an option —
    /// the target qualified by a program, never a scope-qualified name. So a
    /// target no written reference names can never be found, and dropping it
    /// changes no link. What one of `filters`, those of the `inv:` links, matches
    /// is kept whole, since several matches make a link lead nowhere. The language
    /// server, whose next edit may name any target, keeps its inventories whole
    /// instead.
    pub fn retain_referenced(
        &mut self,
        written: &BTreeSet<String>,
        filters: &BTreeSet<InventoryFilter>,
    ) {
        let matched = self.matched_keys(filters);
        let normalized: BTreeSet<String> = written
            .iter()
            .map(|name| TargetName::new(name).as_str().to_string())
            .collect();
        for (entry_type, targets) in &mut self.targets {
            let matched = matched.get(entry_type);
            let is_matched = |key: &String| matched.is_some_and(|keys| keys.contains(key));
            targets.retain(|key, listed| match entry_type.as_str() {
                _ if is_matched(key) => true,
                "std:label" | "std:term" => normalized.contains(key),
                // `program.option`, reached from an `:option:` written bare
                // under that program's `.. program::`.
                "std:cmdoption" => {
                    written.contains(key)
                        || key
                            .match_indices('.')
                            .any(|(dot, _)| written.contains(&key[dot + 1..]))
                }
                _ => listed.iter().any(|target| written.contains(&target.name)),
            });
        }
        self.targets.retain(|_, targets| !targets.is_empty());
    }

    /// The keys of what any of `filters` matches, by type.
    fn matched_keys(
        &self,
        filters: &BTreeSet<InventoryFilter>,
    ) -> BTreeMap<EntryType, BTreeSet<String>> {
        let mut matched: BTreeMap<EntryType, BTreeSet<String>> = BTreeMap::new();
        for matcher in filters.iter().map(InventoryFilter::matcher) {
            for (entry_type, target) in self.matches(&matcher) {
                matched
                    .entry(entry_type.clone())
                    .or_default()
                    .insert(lookup_key(entry_type, &target.name));
            }
        }
        matched
    }
}

/// The key a name is filed and looked up under: normalized like a
/// [`TargetName`] for the two types Sphinx matches case-insensitively
/// (`std:label`, `std:term`), and verbatim for everything else — a Python
/// name is case-sensitive.
fn lookup_key(entry_type: &EntryType, name: &str) -> String {
    match entry_type.as_str() {
        "std:label" | "std:term" => TargetName::new(name).as_str().to_string(),
        _ => name.to_string(),
    }
}

/// Joins an inventory's base with an entry's location the way Sphinx's
/// `posixpath.join` does: an absolute location replaces the base, and
/// otherwise exactly one `/` separates them.
fn join_uri(base: &str, location: &str) -> String {
    if base.is_empty() || location.starts_with('/') || location.contains("://") {
        location.to_string()
    } else if base.ends_with('/') {
        format!("{base}{location}")
    } else {
        format!("{base}/{location}")
    }
}

/// Whether a base URL names a place independent of the linking page: a URL
/// with a scheme, or a server-absolute path.
fn is_absolute(base: &str) -> bool {
    base.contains("://") || base.starts_with('/')
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_inventory::InventoryEntry;

    fn inventory(entries: &[(&str, &str, &str, Option<&str>)]) -> Inventory {
        Inventory {
            project: "Python".to_string(),
            version: "3.12".to_string(),
            entries: entries
                .iter()
                .map(|(name, entry_type, uri, display)| InventoryEntry {
                    name: (*name).to_string(),
                    entry_type: EntryType::new(entry_type).unwrap(),
                    priority: 1,
                    uri: (*uri).to_string(),
                    display_name: display.map(str::to_string),
                })
                .collect(),
        }
    }

    fn python(base_url: &str) -> ExternalInventory {
        ExternalInventory::new(
            InventoryName::new("python").unwrap(),
            base_url.to_string(),
            inventory(&[
                ("dict", "py:class", "library/stdtypes.html#dict", None),
                (
                    "Tut-Intro",
                    "std:label",
                    "tutorial/index.html#tut-intro",
                    Some("An Informal Introduction"),
                ),
            ]),
        )
    }

    #[test]
    fn test_lookup_finds_a_python_name_exactly() {
        // Given
        let inventory = python("https://docs.python.org/3/");

        // When / Then
        assert!(inventory.lookup("py:class", "dict").is_some());
        assert!(inventory.lookup("py:class", "Dict").is_none());
    }

    #[test]
    fn test_lookup_matches_a_label_case_insensitively() {
        // Given
        let inventory = python("https://docs.python.org/3/");

        // When
        let target = inventory.lookup("std:label", "tut-intro").unwrap();

        // Then
        assert_eq!(target.name, "Tut-Intro");
        assert_eq!(target.display_text(), "An Informal Introduction");
    }

    #[test]
    fn test_lookup_refuses_a_malformed_type() {
        // Given
        let inventory = python("https://docs.python.org/3/");

        // When / Then
        assert!(inventory.lookup("class", "dict").is_none());
    }

    #[test]
    fn test_new_keeps_the_first_of_two_entries_with_one_name() {
        // Given
        let inventory = ExternalInventory::new(
            InventoryName::new("x").unwrap(),
            String::new(),
            inventory(&[
                ("m", "py:module", "first.html", None),
                ("m", "py:module", "second.html", None),
            ]),
        );

        // When / Then
        assert_eq!(
            inventory.lookup("py:module", "m").unwrap().uri,
            "first.html"
        );
    }

    #[test]
    fn test_lookup_prefers_the_exact_spelling_then_the_first_listed() {
        // Given
        let inventory = ExternalInventory::new(
            InventoryName::new("x").unwrap(),
            String::new(),
            inventory(&[
                ("GIL", "std:term", "g.html#term-GIL", None),
                ("Gil", "std:term", "g.html#term-Gil", None),
            ]),
        );
        let uri = |name: &str| inventory.lookup("std:term", name).map(|t| t.uri.as_str());

        // When / Then
        assert_eq!(uri("GIL"), Some("g.html#term-GIL"));
        assert_eq!(uri("Gil"), Some("g.html#term-Gil"));
        assert_eq!(uri("gil"), Some("g.html#term-GIL"));
    }

    fn written(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    #[test]
    fn test_retain_referenced_keeps_only_written_names() {
        // Given
        let mut inventory = python("https://docs.python.org/3/");

        // When
        inventory.retain_referenced(&written(&["dict"]), &BTreeSet::new());

        // Then
        assert!(inventory.lookup("py:class", "dict").is_some());
        assert!(inventory.lookup("std:label", "tut-intro").is_none());
    }

    #[test]
    fn test_retain_referenced_matches_a_label_as_a_lookup_would() {
        // Given — written in another case than the inventory's key
        let mut inventory = python("https://docs.python.org/3/");

        // When
        inventory.retain_referenced(&written(&["TUT-INTRO"]), &BTreeSet::new());

        // Then
        assert!(inventory.lookup("std:label", "tut-intro").is_some());
    }

    #[test]
    fn test_retain_referenced_keeps_a_program_option_named_bare() {
        // Given — `:option:`-X`` written under `.. program:: python`
        let mut inventory = ExternalInventory::new(
            InventoryName::new("python").unwrap(),
            String::new(),
            inventory(&[
                ("python.-X", "std:cmdoption", "cmdline.html#x", None),
                ("python.-O", "std:cmdoption", "cmdline.html#o", None),
            ]),
        );

        // When
        inventory.retain_referenced(&written(&["-X"]), &BTreeSet::new());

        // Then
        assert!(inventory.lookup("std:cmdoption", "python.-X").is_some());
        assert!(inventory.lookup("std:cmdoption", "python.-O").is_none());
    }

    /// The names `filter`, written as `parts#name`, matches in `inventory`.
    fn matched(inventory: &ExternalInventory, parts: &str, name: &str) -> Vec<String> {
        inventory
            .matches(&InventoryFilter::new(parts, name).matcher())
            .map(|(entry_type, target)| format!("{}#{}", entry_type.as_str(), target.name))
            .collect()
    }

    /// An inventory `python` with one name listed under several types.
    fn overlapping() -> ExternalInventory {
        ExternalInventory::new(
            InventoryName::new("python").unwrap(),
            String::new(),
            inventory(&[
                ("open", "py:function", "functions.html#open", None),
                ("open", "std:label", "io.html#open", Some("Opening")),
                ("OPEN", "std:label", "io.html#open-2", Some("Opening 2")),
                ("opener", "std:term", "glossary.html#opener", None),
            ]),
        )
    }

    #[test]
    fn test_matches_compares_the_inventory_the_type_and_the_name() {
        // Given
        let inventory = overlapping();
        let cases: [(&str, &str, &[&str]); 7] = [
            ("", "open", &["py:function#open", "std:label#open"]),
            ("python:std", "open", &["std:label#open"]),
            ("other", "open", &[]),
            ("*:std:label", "o*", &["std:label#open"]),
            (
                "*:std",
                "*",
                &["std:label#open", "std:label#OPEN", "std:term#opener"],
            ),
            ("python:std:term", "Opener", &[]),
            ("python:*:label", "OPEN", &["std:label#OPEN"]),
        ];

        // When / Then
        for (parts, name, expected) in cases {
            assert_eq!(matched(&inventory, parts, name), expected, "{parts}#{name}");
        }
    }

    #[test]
    fn test_retain_referenced_keeps_all_that_a_filter_matches() {
        // Given
        let (mut literal, mut wildcard) = (overlapping(), overlapping());
        let filter = |parts, name| BTreeSet::from([InventoryFilter::new(parts, name)]);

        // When
        literal.retain_referenced(&BTreeSet::new(), &filter("python", "open"));
        wildcard.retain_referenced(&BTreeSet::new(), &filter("*:std:t*", "*"));

        // Then — a label is kept with its other spellings
        assert_eq!(
            matched(&literal, "", "*"),
            ["py:function#open", "std:label#open", "std:label#OPEN"]
        );
        assert_eq!(matched(&wildcard, "", "*"), ["std:term#opener"]);
    }

    #[test]
    fn test_retain_referenced_drops_emptied_types() {
        // Given
        let mut inventory = python("https://docs.python.org/3/");

        // When
        inventory.retain_referenced(&written(&[]), &BTreeSet::new());

        // Then
        assert!(inventory.targets.is_empty());
    }

    #[test]
    fn test_href_joins_an_absolute_base() {
        // Given
        let inventory = python("https://docs.python.org/3");
        let target = inventory.lookup("py:class", "dict").unwrap();

        // When
        let href = inventory.href(target, "guide/deep/page.rst");

        // Then
        assert_eq!(href, "https://docs.python.org/3/library/stdtypes.html#dict");
    }

    #[test]
    fn test_href_relativizes_a_site_relative_base_to_the_page() {
        // Given — a sibling site deployed at `../python/` from this site's root
        let inventory = python("../python/");
        let target = inventory.lookup("py:class", "dict").unwrap();

        // When
        let href = inventory.href(target, "guide/page.rst");

        // Then
        assert_eq!(href, "../../python/library/stdtypes.html#dict");
    }

    #[test]
    fn test_href_keeps_a_site_relative_base_as_is_from_the_root() {
        // Given
        let inventory = python("../python/");
        let target = inventory.lookup("py:class", "dict").unwrap();

        // When
        let href = inventory.href(target, "index.rst");

        // Then
        assert_eq!(href, "../python/library/stdtypes.html#dict");
    }

    #[test]
    fn test_join_uri_follows_posixpath_join() {
        // Given / When / Then
        assert_eq!(
            join_uri("https://a.org/3", "x.html"),
            "https://a.org/3/x.html"
        );
        assert_eq!(
            join_uri("https://a.org/3/", "x.html"),
            "https://a.org/3/x.html"
        );
        assert_eq!(join_uri("https://a.org/3/", "/abs.html"), "/abs.html");
        assert_eq!(join_uri("", "x.html"), "x.html");
    }

    #[test]
    fn test_is_absolute_recognizes_urls_and_rooted_paths() {
        // Given / When / Then
        assert!(is_absolute("https://docs.python.org/3/"));
        assert!(is_absolute("/docs/"));
        assert!(!is_absolute("../sibling/"));
    }

    #[test]
    fn test_serialization_roundtrip() {
        // Given
        let inventory = python("https://docs.python.org/3/");

        // When
        let json = serde_json::to_string(&inventory).unwrap();
        let back: ExternalInventory = serde_json::from_str(&json).unwrap();

        // Then
        assert_eq!(back, inventory);
    }
}
