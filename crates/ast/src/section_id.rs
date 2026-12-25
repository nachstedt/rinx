//! Deriving a heading's HTML `id` the way docutils does.
//!
//! This lives in `ast`, flat beside [`crate::object_naming`], for the same
//! reason that one does: two later phases need the *same* answer and must not
//! compute it separately. The analyzer records a section's id in the document
//! outline so a toctree entry can link to it; the renderer emits that id on
//! the `<h2>` the link lands on. If the two derivations ever drifted, every
//! section link in the site would break silently — the same hazard
//! [`rinx_scope`] exists to prevent for domain objects.
//!
//! Which heading gets which id depends on every other id of its document, so
//! handing them out is [`crate::DocumentAnchors`]' job; this module holds the
//! id itself and the [`AnchorIdAllocator`] that keeps ids apart.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;

use crate::target_name::TargetName;
use crate::term_name::TermName;

/// Characters docutils replaces with a two-letter ASCII expansion before
/// normalizing. Transcribed from docutils' `_non_id_translate_digraphs`
/// rather than re-derived, so the two cannot drift as either side changes.
const DIGRAPHS: [(char, &str); 5] = [
    ('\u{00df}', "sz"), // ligature sz
    ('\u{00e6}', "ae"), // ae
    ('\u{0153}', "oe"), // ligature oe
    ('\u{0238}', "db"), // db digraph
    ('\u{0239}', "qp"), // qp digraph
];

/// Characters docutils maps to a single ASCII letter before normalizing.
///
/// These are letters whose stroke, hook or curl is *not* a combining mark, so
/// NFKD alone would leave them non-ASCII and they would simply be dropped.
/// Transcribed from docutils' `_non_id_translate`.
const TRANSLATE: [(char, char); 33] = [
    ('\u{00f8}', 'o'), // o with stroke
    ('\u{0111}', 'd'), // d with stroke
    ('\u{0127}', 'h'), // h with stroke
    ('\u{0131}', 'i'), // dotless i
    ('\u{0142}', 'l'), // l with stroke
    ('\u{0167}', 't'), // t with stroke
    ('\u{0180}', 'b'), // b with stroke
    ('\u{0183}', 'b'), // b with topbar
    ('\u{0188}', 'c'), // c with hook
    ('\u{018c}', 'd'), // d with topbar
    ('\u{0192}', 'f'), // f with hook
    ('\u{0199}', 'k'), // k with hook
    ('\u{019a}', 'l'), // l with bar
    ('\u{019e}', 'n'), // n with long right leg
    ('\u{01a5}', 'p'), // p with hook
    ('\u{01ab}', 't'), // t with palatal hook
    ('\u{01ad}', 't'), // t with hook
    ('\u{01b4}', 'y'), // y with hook
    ('\u{01b6}', 'z'), // z with stroke
    ('\u{01e5}', 'g'), // g with stroke
    ('\u{0225}', 'z'), // z with hook
    ('\u{0234}', 'l'), // l with curl
    ('\u{0235}', 'n'), // n with curl
    ('\u{0236}', 't'), // t with curl
    ('\u{0237}', 'j'), // dotless j
    ('\u{023c}', 'c'), // c with stroke
    ('\u{023f}', 's'), // s with swash tail
    ('\u{0240}', 'z'), // z with swash tail
    ('\u{0247}', 'e'), // e with stroke
    ('\u{0249}', 'j'), // j with stroke
    ('\u{024b}', 'q'), // q with hook tail
    ('\u{024d}', 'r'), // r with stroke
    ('\u{024f}', 'y'), // y with stroke
];

/// The prefix docutils falls back to when a heading's text yields no usable
/// id at all (`"123"`, `"!!!"`), from its `auto_id_prefix` of `%` resolving
/// against the `section` tag name.
const EMPTY_FALLBACK_PREFIX: &str = "section";

/// A heading's HTML `id`, conforming to docutils' `[a-z](-?[a-z0-9]+)*`.
///
/// Opaque with a smart constructor, so an id that never went through
/// [`section_slug`] cannot reach a link or an index key. Its `Deserialize`
/// re-checks the invariant on load rather than trusting the file, matching
/// [`crate::HashedContent`]: a `.ast` or index file is a build artifact, and a
/// stale or hand-edited one should fail loudly rather than emit broken links.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct SectionId(String);

impl SectionId {
    /// The id docutils would derive from `title` alone, before any
    /// disambiguation against the rest of the document.
    ///
    /// Prefer [`AnchorIdAllocator`] over calling this directly: a bare slug
    /// collides with any other heading of the same text, and is empty for a
    /// heading with no alphanumeric characters.
    #[must_use]
    pub fn from_title(title: &str) -> Self {
        Self(section_slug(title))
    }

    /// `id` as a section's, or `None` when it is not in the normal form of
    /// one.
    #[must_use]
    pub fn from_normalized(id: &str) -> Option<Self> {
        Self::is_normalized(id).then(|| Self(id.to_string()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether `candidate` is already in the normal form [`section_slug`]
    /// produces — the invariant `Deserialize` enforces.
    fn is_normalized(candidate: &str) -> bool {
        // An allocated id may carry a `-<n>` disambiguating suffix, which is
        // itself already slug-shaped, so re-slugging is idempotent on it.
        !candidate.is_empty() && section_slug(candidate) == candidate
    }
}

impl<'de> Deserialize<'de> for SectionId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        if Self::is_normalized(&raw) {
            Ok(Self(raw))
        } else {
            Err(serde::de::Error::custom(format!(
                "section id {raw:?} is not in normalized form"
            )))
        }
    }
}

/// Converts a heading's plain text into docutils' identifier form.
///
/// A faithful port of docutils' `make_id`: expand the digraphs, map the
/// stroked/hooked letters, NFKD-normalize and drop everything still non-ASCII,
/// collapse each run of non-`[a-z0-9]` into a single hyphen, then strip
/// leading hyphens *and digits* along with trailing hyphens.
///
/// That last step is why `"1. Introduction"` becomes `"introduction"` rather
/// than `"1-introduction"`: an HTML id may not begin with a digit, and
/// docutils drops the digits instead of prefixing them. Returns an empty
/// string when nothing usable is left, which is the caller's cue to fall back
/// to a generated name.
#[must_use]
pub fn section_slug(title: &str) -> String {
    let collapsed = ascii_words(&title.to_lowercase());
    let mut slug = String::with_capacity(collapsed.len());
    let mut pending_hyphen = false;
    for ch in collapsed.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            if pending_hyphen && !slug.is_empty() {
                slug.push('-');
            }
            pending_hyphen = false;
            slug.push(ch);
        } else {
            pending_hyphen = true;
        }
    }

    // `^[-0-9]+|-+$` — leading hyphens and digits, trailing hyphens.
    let leading_trimmed = slug.trim_start_matches(|c: char| c == '-' || c.is_ascii_digit());
    leading_trimmed.trim_end_matches('-').to_string()
}

/// Converts `text` into the form of the ids Sphinx itself makes, a glossary
/// term's among them.
///
/// A port of `_make_id` of `sphinx/util/nodes.py`, which unlike docutils'
/// [`section_slug`] keeps capitals, `.` and `_`. Empty when nothing usable is
/// left.
fn sphinx_slug(text: &str) -> String {
    let mut slug = String::with_capacity(text.len());
    for ch in ascii_words(text).chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_') {
            slug.push(ch);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    // `^[-0-9._]+|-+$`
    slug.trim_start_matches(|c: char| matches!(c, '-' | '.' | '_') || c.is_ascii_digit())
        .trim_end_matches('-')
        .to_string()
}

/// `text` in ASCII, its words separated by one space: the digraphs expanded,
/// the stroked and hooked letters mapped, any other letter reduced to its
/// base, and what is still not ASCII dropped.
fn ascii_words(text: &str) -> String {
    let digraphs: BTreeMap<char, &str> = DIGRAPHS.into_iter().collect();
    let translate: BTreeMap<char, char> = TRANSLATE.into_iter().collect();

    let mut expanded = String::with_capacity(text.len());
    for ch in text.chars() {
        if let Some(replacement) = digraphs.get(&ch) {
            expanded.push_str(replacement);
        } else if let Some(replacement) = translate.get(&ch) {
            expanded.push(*replacement);
        } else {
            expanded.push(ch);
        }
    }

    // NFKD splits an accented letter into its base plus a combining mark; the
    // ASCII filter then keeps the base and drops the mark, which is how `é`
    // becomes `e` rather than disappearing.
    let ascii: String = expanded.nfkd().filter(char::is_ascii).collect();
    ascii.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Hands out the anchor ids of one document so that no two are alike, the
/// counterpart of docutils' `document.ids` and `document.id_counter`.
///
/// Disambiguation is inherently sequential — the second "Overview" in a file
/// is what becomes `overview-1` — so it cannot be a pure function of one
/// heading's text. One allocator therefore covers a whole document, run by
/// [`crate::DocumentAnchors::of`] for every phase alike. Do not "simplify" a
/// caller into using [`SectionId::from_title`] directly: that silently
/// reintroduces collisions in any document with two headings of the same
/// name.
#[derive(Debug, Clone, Default)]
pub struct AnchorIdAllocator {
    /// Every id handed out so far, so a collision can be detected.
    used: BTreeSet<String>,
    /// Per-prefix counters, mirroring docutils' `document.id_counter`.
    counters: BTreeMap<String, usize>,
    /// How many numbered ids the definitions of each prefix (`term`) were
    /// given, Sphinx's `new_serialno`: counted apart from docutils' and from 0.
    serial_numbers: BTreeMap<&'static str, usize>,
}

impl AnchorIdAllocator {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks `id` as already handed out, without allocating anything.
    pub fn reserve(&mut self, id: impl Into<String>) {
        self.used.insert(id.into());
    }

    /// Marks `id` as handed out, or returns `false` when it already is.
    pub(crate) fn take(&mut self, id: &str) -> bool {
        self.used.insert(id.to_string())
    }

    /// The id for the next heading, whose text is `title`.
    ///
    /// A heading whose text yields no usable slug gets `section-1`,
    /// `section-2`, …; one whose slug is taken gets the slug plus `-1`, `-2`,
    /// …. Both follow docutils' `set_id`.
    pub fn allocate_section(&mut self, title: &str) -> SectionId {
        self.allocate_heading(title, EMPTY_FALLBACK_PREFIX)
    }

    /// The id for the next rubric that is a heading of Markdown, whose text is
    /// `title`: as a section's, but `rubric-1`, `rubric-2`, … without a usable
    /// slug.
    pub(crate) fn allocate_rubric(&mut self, title: &str) -> SectionId {
        self.allocate_heading(title, "rubric")
    }

    /// The id for a heading whose text is `title`, or the next one starting
    /// with `fallback` when that yields no usable slug.
    fn allocate_heading(&mut self, title: &str, fallback: &str) -> SectionId {
        let slug = section_slug(title);
        SectionId(if slug.is_empty() {
            self.allocate_numbered(fallback)
        } else {
            self.allocate(&slug)
        })
    }

    /// The id for the next label, `:name:` or inline target, called `name`:
    /// `name` as docutils' `make_id` spells it, or `target-1`, `target-2`, … when that leaves
    /// nothing of it.
    pub(crate) fn allocate_target(&mut self, name: &str) -> String {
        let slug = section_slug(name);
        if slug.is_empty() {
            self.allocate_numbered("target")
        } else {
            self.allocate(&slug)
        }
    }

    /// The id for the next glossary term, called `name`: Sphinx's
    /// `make_id(…, 'term', name)`. A name that leaves nothing usable, and one
    /// whose id is taken, get `term-0`, `term-1`, ….
    pub(crate) fn allocate_term(&mut self, name: &TermName) -> String {
        let slug = sphinx_slug(&format!("term-{}", name.as_str()));
        self.allocate_definition("term", slug)
    }

    /// The id for the next equation, labelled `label`: docutils' `make_id` of
    /// `equation-<label>`, as in Sphinx. A label that leaves nothing usable,
    /// and one whose id is taken, get `equation-0`, `equation-1`, …, where
    /// Sphinx writes one id twice.
    pub(crate) fn allocate_equation(&mut self, label: &TargetName) -> String {
        let slug = section_slug(&format!("equation-{}", label.as_str()));
        self.allocate_definition("equation", slug)
    }

    /// `slug`, an id beginning with `prefix`, unless it is taken or `prefix`
    /// is all of it: then the next free `<prefix>-<n>`, counting from 0.
    fn allocate_definition(&mut self, prefix: &'static str, slug: String) -> String {
        if slug != prefix && self.used.insert(slug.clone()) {
            return slug;
        }
        let number = self.serial_numbers.entry(prefix).or_default();
        loop {
            let candidate = format!("{prefix}-{number}");
            *number += 1;
            if self.used.insert(candidate.clone()) {
                return candidate;
            }
        }
    }

    /// `id` itself while no other anchor carries it, else `id` plus `-1`,
    /// `-2`, …, whichever is free first.
    pub fn allocate(&mut self, id: &str) -> String {
        if self.used.insert(id.to_string()) {
            id.to_string()
        } else {
            self.allocate_numbered(id)
        }
    }

    /// The next free `<prefix>-<n>`, counting from 1 for each prefix.
    pub fn allocate_numbered(&mut self, prefix: &str) -> String {
        let counter = self.counters.entry(prefix.to_string()).or_default();
        loop {
            *counter += 1;
            let candidate = format!("{prefix}-{counter}");
            if self.used.insert(candidate.clone()) {
                return candidate;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_allocate_rubric_shares_the_ids_of_sections_but_not_their_fallback() {
        // Given
        let mut ids = AnchorIdAllocator::new();

        // When
        let handed_out = [
            ids.allocate_section("Usage"),
            ids.allocate_rubric("Usage"),
            ids.allocate_rubric("!"),
            ids.allocate_section("!"),
            ids.allocate_rubric("?"),
        ];

        // Then
        assert_eq!(
            handed_out.map(|id| id.as_str().to_string()),
            ["usage", "usage-1", "rubric-1", "section-1", "rubric-2"]
        );
    }

    #[test]
    fn test_section_slug_lowercases_and_hyphenates() {
        // Given
        let title = "Getting Started";

        // When / Then
        assert_eq!(section_slug(title), "getting-started");
    }

    #[test]
    fn test_section_slug_collapses_runs_of_punctuation_into_one_hyphen() {
        // Given
        let title = "Config -- and!!! options";

        // When / Then
        assert_eq!(section_slug(title), "config-and-options");
    }

    #[test]
    fn test_section_slug_strips_leading_digits() {
        // Given — an HTML id may not begin with a digit, and docutils drops
        // the digits rather than prefixing them.
        let title = "1. Introduction";

        // When / Then
        assert_eq!(section_slug(title), "introduction");
    }

    #[test]
    fn test_section_slug_strips_trailing_hyphens() {
        // Given
        let title = "Why? --";

        // When / Then
        assert_eq!(section_slug(title), "why");
    }

    #[test]
    fn test_section_slug_keeps_interior_digits() {
        // Given — only *leading* digits are stripped.
        let title = "Python 3 support";

        // When / Then
        assert_eq!(section_slug(title), "python-3-support");
    }

    #[test]
    fn test_section_slug_reduces_an_accented_letter_to_its_base() {
        // Given — NFKD splits the accent off, and the ASCII filter drops it.
        let title = "Café Configuration";

        // When / Then
        assert_eq!(section_slug(title), "cafe-configuration");
    }

    #[test]
    fn test_section_slug_expands_a_digraph() {
        // Given — `ß` has no combining-mark decomposition, so the transcribed
        // digraph table is what saves it from being dropped.
        let title = "Straße";

        // When / Then
        assert_eq!(section_slug(title), "strasze");
    }

    #[test]
    fn test_section_slug_maps_a_stroked_letter() {
        // Given — `ø` likewise does not decompose.
        let title = "Ønske";

        // When / Then
        assert_eq!(section_slug(title), "onske");
    }

    #[test]
    fn test_section_slug_drops_a_character_with_no_ascii_equivalent() {
        // Given — CJK has neither a decomposition nor a table entry.
        let title = "概要 Overview";

        // When / Then
        assert_eq!(section_slug(title), "overview");
    }

    #[test]
    fn test_section_slug_is_empty_when_nothing_usable_remains() {
        // Given
        let title = "!!! 123";

        // When / Then
        assert_eq!(section_slug(title), "");
    }

    #[test]
    fn test_section_slug_is_idempotent() {
        // Given — the `Deserialize` check relies on this.
        for title in ["Getting Started", "1. Introduction", "Café", "a-b-c"] {
            let once = section_slug(title);

            // When
            let twice = section_slug(&once);

            // Then
            assert_eq!(once, twice, "{title:?}");
        }
    }

    #[test]
    fn test_allocate_returns_the_plain_slug_for_a_unique_heading() {
        // Given
        let mut allocator = AnchorIdAllocator::new();

        // When
        let id = allocator.allocate_section("Getting Started");

        // Then
        assert_eq!(id.as_str(), "getting-started");
    }

    #[test]
    fn test_allocate_disambiguates_a_repeated_heading() {
        // Given — two sections legitimately share a name.
        let mut allocator = AnchorIdAllocator::new();

        // When
        let first = allocator.allocate_section("Overview");
        let second = allocator.allocate_section("Overview");
        let third = allocator.allocate_section("Overview");

        // Then
        assert_eq!(first.as_str(), "overview");
        assert_eq!(second.as_str(), "overview-1");
        assert_eq!(third.as_str(), "overview-2");
    }

    #[test]
    fn test_allocate_names_a_heading_with_no_usable_text() {
        // Given
        let mut allocator = AnchorIdAllocator::new();

        // When
        let first = allocator.allocate_section("!!!");
        let second = allocator.allocate_section("123");

        // Then
        assert_eq!(first.as_str(), "section-1");
        assert_eq!(second.as_str(), "section-2");
    }

    #[test]
    fn test_allocate_never_reuses_an_id_taken_by_an_earlier_heading() {
        // Given — the disambiguated form of the second heading is already the
        // plain form of the first.
        let mut allocator = AnchorIdAllocator::new();

        // When
        let first = allocator.allocate_section("Overview 1");
        let second = allocator.allocate_section("Overview");
        let third = allocator.allocate_section("Overview");

        // Then
        assert_eq!(first.as_str(), "overview-1");
        assert_eq!(second.as_str(), "overview");
        assert_ne!(third.as_str(), "overview-1");
        assert_eq!(third.as_str(), "overview-2");
    }

    #[test]
    fn test_reserve_keeps_a_later_allocation_from_reusing_it() {
        // Given — an id something else on the page carries.
        let heading_id = SectionId::from_title("Overview");
        let mut allocator = AnchorIdAllocator::new();

        // When
        allocator.reserve(heading_id.as_str());
        let allocated = allocator.allocate_section("Overview");

        // Then
        assert_eq!(allocated.as_str(), "overview-1");
    }

    #[test]
    fn test_reserve_does_not_affect_an_unrelated_title() {
        // Given
        let heading_id = SectionId::from_title("Overview");
        let mut allocator = AnchorIdAllocator::new();

        // When
        allocator.reserve(heading_id.as_str());
        let allocated = allocator.allocate_section("Reference");

        // Then
        assert_eq!(allocated.as_str(), "reference");
    }

    #[test]
    fn test_allocate_keeps_a_free_id_as_it_is_and_suffixes_a_taken_one() {
        // Given
        let mut allocator = AnchorIdAllocator::new();

        // When
        let ids = ["my label", "my label", "my label"].map(|id| allocator.allocate(id));

        // Then
        assert_eq!(ids, ["my label", "my label-1", "my label-2"]);
    }

    #[test]
    fn test_allocate_numbered_counts_each_prefix_past_ids_already_taken() {
        // Given
        let mut allocator = AnchorIdAllocator::new();
        allocator.reserve("toc-entry-2");

        // When
        let ids = [(); 2].map(|()| allocator.allocate_numbered("toc-entry"));
        let other = allocator.allocate_numbered("section");

        // Then
        assert_eq!(ids, ["toc-entry-1", "toc-entry-3"]);
        assert_eq!(other, "section-1");
    }

    #[test]
    fn test_section_id_round_trips_through_json() {
        // Given
        let id = SectionId::from_title("Getting Started");

        // When
        let json = serde_json::to_string(&id).expect("serializes");
        let restored: SectionId = serde_json::from_str(&json).expect("deserializes");

        // Then
        assert_eq!(restored, id);
    }

    #[test]
    fn test_deserialize_rejects_an_id_that_is_not_normalized() {
        // Given — a hand-edited or stale artifact.
        let json = "\"Getting Started\"";

        // When
        let restored: Result<SectionId, _> = serde_json::from_str(json);

        // Then — it fails loudly rather than emitting a broken link.
        assert!(restored.is_err());
    }

    #[test]
    fn test_deserialize_rejects_an_empty_id() {
        // Given
        let json = "\"\"";

        // When
        let restored: Result<SectionId, _> = serde_json::from_str(json);

        // Then
        assert!(restored.is_err());
    }

    #[test]
    fn test_deserialize_accepts_a_disambiguated_id() {
        // Given — `overview-1` is what the allocator hands out for a repeat.
        let json = "\"overview-1\"";

        // When
        let restored: SectionId = serde_json::from_str(json).expect("deserializes");

        // Then
        assert_eq!(restored.as_str(), "overview-1");
    }

    #[test]
    fn test_sphinx_slug_spells_an_id_as_sphinx_does() {
        // Given / When / Then — what `_make_id` returns
        for (text, id) in [
            ("term-GIL", "term-GIL"),
            ("term-I/O-bound", "term-I-O-bound"),
            ("term-a  -- b", "term-a-b"),
            ("term-__slots__", "term-__slots__"),
            ("term-...", "term-..."),
            (
                "term-Stra\u{df}e \u{c9}t\u{e9} \u{142}",
                "term-Strasze-Ete-l",
            ),
            ("term-\u{74b0}\u{5883}", "term"),
            ("1._-x-", "x"),
        ] {
            assert_eq!(sphinx_slug(text), id, "{text}");
        }
    }

    #[test]
    fn test_ascii_words_keeps_the_case_and_joins_words_with_one_space() {
        // Given / When / Then
        assert_eq!(ascii_words(" \u{c9}t\u{e9}\t  \u{e6} B "), "Ete ae B");
    }

    #[test]
    fn test_allocate_term_numbers_what_has_no_free_id_from_zero() {
        // Given
        let mut allocator = AnchorIdAllocator::new();
        let mut allocate = |name: &str| allocator.allocate_term(&TermName::new(name));

        // When / Then — `term-1` is taken by the term `1`
        assert_eq!(allocate("C"), "term-C");
        assert_eq!(allocate("c"), "term-c");
        assert_eq!(allocate("1"), "term-1");
        assert_eq!(allocate(">>>"), "term-0");
        assert_eq!(allocate("C++"), "term-2");
    }

    #[test]
    fn test_allocate_target_spells_a_name_as_an_id() {
        // Given
        let mut allocator = AnchorIdAllocator::new();

        // When / Then — a name with nothing an id may hold is numbered
        assert_eq!(allocator.allocate_target("inline spot"), "inline-spot");
        assert_eq!(allocator.allocate_target("inline-spot"), "inline-spot-1");
        assert_eq!(allocator.allocate_target("\u{6587}"), "target-1");
        assert_eq!(allocator.allocate_target("\u{5b57}"), "target-2");
    }

    #[test]
    fn test_allocate_equation_spells_a_label_as_sphinx_does() {
        for (label, id) in [
            ("euler", "equation-euler"),
            ("my eq", "equation-my-eq"),
            ("eq:mass_energy", "equation-eq-mass-energy"),
            ("1.2", "equation-1-2"),
        ] {
            // Given
            let mut allocator = AnchorIdAllocator::new();

            // When / Then
            assert_eq!(allocator.allocate_equation(&TargetName::new(label)), id);
        }
    }

    #[test]
    fn test_allocate_definition_numbers_each_prefix_from_zero() {
        // Given
        let mut allocator = AnchorIdAllocator::new();
        let mut allocate =
            |prefix, slug: &str| allocator.allocate_definition(prefix, slug.to_string());

        // When / Then — a taken id, and one that is the prefix alone
        assert_eq!(allocate("term", "term-c"), "term-c");
        assert_eq!(allocate("term", "term-c"), "term-0");
        assert_eq!(allocate("equation", "equation"), "equation-0");
        assert_eq!(allocate("equation", "equation-1"), "equation-1");
        assert_eq!(allocate("equation", "equation"), "equation-2");
        assert_eq!(allocate("term", "term"), "term-1");
    }

    #[test]
    fn test_from_normalized_takes_only_the_form_of_a_section_id() {
        // Given / When / Then
        assert_eq!(
            SectionId::from_normalized("a-b-1").map(|id| id.as_str().to_string()),
            Some("a-b-1".to_string())
        );
        for other in ["", "A", "1a", "a b", "a_b"] {
            assert_eq!(SectionId::from_normalized(other), None, "{other}");
        }
    }
}
