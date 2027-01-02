//! Assigning `:numbered:` section numbers across the whole project.
//!
//! Unlike the numbers of equations, whose count restarts in every document and
//! so can run inside `analyze()`, section numbers depend on the entire toctree
//! graph *and* on every document's outline. They can only be computed once
//! both exist, which is why this is a separate phase of
//! [`super::build_project_index`] rather than part of a document's own
//! analysis.
//!
//! # The rules, each of which is Sphinx's
//!
//! - Numbering **starts** at a toctree carrying `:numbered:` and propagates
//!   into everything reachable below it, across document boundaries.
//! - Documents and sections share one counter, exactly as `:maxdepth:` counts
//!   them, so a numbered chapter's first section is `1.1`. They count in the
//!   order a toctree lists them ([`ProjectIndex::toc_of_page`]): a document
//!   whose toctree stands in section 1.1 is 1.1.1.
//! - `:numbered: N` stops *appending* past `N` components. A deeper section or
//!   document is left unnumbered rather than given a truncated number, which
//!   would make two of them share one number.
//! - The document a numbering starts from has no number, not even where the
//!   toctree leads back to it, and an entry such as `self` does not count.
//! - A nested `:numbered:` inside an already-numbered subtree is ignored: the
//!   outer numbering already covers it, and restarting would produce two
//!   sections numbered `1`.
//!
//! # `.. sectnum::` / `.. section-numbering::`
//!
//! Plain docutils' own numbering directive feeds the same [`DocumentNumbers`]
//! this module builds for `:numbered:` toctrees, so the two must agree on
//! precedence for a document that both could cover:
//!
//! - A document already numbered by an ancestor `:numbered:` toctree ignores
//!   its own `.. sectnum::` entirely — the same rule as a nested `:numbered:`
//!   toctree above, just extended to this second source of numbers.
//! - Otherwise `.. sectnum::` numbers that one document's own top-level
//!   outline sections (and, recursively, their children) independently of
//!   every other document — plain docutils has no toctree, so `:start:`,
//!   `:depth:`, `:prefix:` and `:suffix:` never cross a document boundary.
//! - Unlike a `:numbered:` toctree, `.. sectnum::` never gives the document
//!   itself a number: plain docutils has no notion of "this whole document is
//!   2", only of numbered sections within it, so a sectnum-numbered
//!   document's title heading stays unnumbered.

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{NumberedDepth, SectnumOptions};
use rinx_index::{DocumentNumbers, DocumentToctree, OutlineSection, ProjectIndex, TocItem};

use rinx_toctree::{TocTarget, expand_toctree};

/// The section numbers for every document the project's `:numbered:` toctrees
/// reach.
#[must_use]
pub(super) fn assign_section_numbers(
    index: &ProjectIndex,
    universe: &BTreeSet<String>,
) -> BTreeMap<String, DocumentNumbers> {
    let mut walk = Walk {
        index,
        universe,
        numbers: BTreeMap::new(),
        numbered: BTreeSet::new(),
    };

    // Walk from the roots so numbering starts wherever the first `:numbered:`
    // toctree is, at whatever depth that turns out to be.
    let mut seeking = BTreeSet::new();
    for root in &index.root_documents {
        walk.seek_numbered_toctrees(root, &mut seeking);
    }

    // A document's own `.. sectnum::` numbers it independently, unless an
    // ancestor `:numbered:` toctree already claimed it above.
    let mut numbers = walk.numbers;
    for (doc_path, options) in &index.sectnum {
        if !numbers.contains_key(doc_path) {
            number_sectnum_document(doc_path, options, index, &mut numbers);
        }
    }

    numbers
}

/// Numbers `doc_path`'s own top-level outline sections (and their children)
/// per its `.. sectnum::` options, independently of every other document.
///
/// Reuses [`number_section`] verbatim for the recursion — `:start:` is simply
/// the counter [`number_section`] is first called with, and `:depth:` maps
/// onto the same [`NumberedDepth`] `:numbered:` already uses to stop appending
/// past a limit.
fn number_sectnum_document(
    doc_path: &str,
    options: &SectnumOptions,
    index: &ProjectIndex,
    numbers: &mut BTreeMap<String, DocumentNumbers>,
) {
    numbers
        .entry(doc_path.to_string())
        .or_default()
        .set_format(options.prefix.clone(), options.suffix.clone());

    let Some(outline) = index.document_outlines.get(doc_path) else {
        return;
    };
    let depth = options
        .depth
        .map_or(NumberedDepth::Unlimited, NumberedDepth::Levels);
    let start = options.start.map_or(1, |value| value.get() as usize);

    for (offset, section) in outline.sections.iter().enumerate() {
        number_section(doc_path, section, &[], start + offset, depth, numbers);
    }
}

/// The state of one project-wide walk of the toctrees.
struct Walk<'a> {
    index: &'a ProjectIndex,
    universe: &'a BTreeSet<String>,
    numbers: BTreeMap<String, DocumentNumbers>,
    /// The documents no toctree may number any more: those already covered by
    /// some numbering, which is what makes a nested `:numbered:` inside a
    /// numbered subtree a no-op, and those a numbering starts from.
    numbered: BTreeSet<String>,
}

impl Walk<'_> {
    /// Descends through `doc_path` looking for a toctree that starts numbering.
    ///
    /// `seeking` is every document this search has already descended through, so
    /// a cycle of unnumbered toctrees terminates instead of recursing forever.
    fn seek_numbered_toctrees(&mut self, doc_path: &str, seeking: &mut BTreeSet<String>) {
        if !seeking.insert(doc_path.to_string()) {
            return;
        }
        for placed in self.index.toctrees.get(doc_path).into_iter().flatten() {
            if let Some(depth) = placed.toctree.options.numbered {
                // Not to be numbered by its own toctree, through a cycle.
                self.numbered.insert(doc_path.to_string());
                self.number_toctree(doc_path, placed, &[], &mut 0, depth);
                continue;
            }
            for child in self.listed_documents(doc_path, placed) {
                if !self.numbered.contains(&child) {
                    self.seek_numbered_toctrees(&child, seeking);
                }
            }
        }
    }

    /// The documents that `placed`, a toctree of `owner`, lists.
    fn listed_documents(&self, owner: &str, placed: &DocumentToctree) -> Vec<String> {
        let (targets, _) =
            expand_toctree(&placed.toctree, self.index.written_in(owner), self.universe);
        let documents = targets.into_iter().filter_map(|target| match target {
            TocTarget::Document { doc_path, .. } => Some(doc_path),
            TocTarget::External { .. } => None,
        });
        documents.collect()
    }

    /// Numbers the documents that `placed`, a toctree of `owner`, lists. They
    /// go on from `counter` below `prefix`.
    fn number_toctree(
        &mut self,
        owner: &str,
        placed: &DocumentToctree,
        prefix: &[usize],
        counter: &mut usize,
        depth: NumberedDepth,
    ) {
        // Left to another toctree that may number them. Sphinx leaves them
        // only where the toctree stands directly at the limit; deeper, it
        // denies them any number.
        if !depth.covers(prefix.len() + 1) {
            return;
        }
        for child in self.listed_documents(owner, placed) {
            if self.numbered.insert(child.clone()) {
                let items = self.index.toc_of_page(&child);
                self.number_items(&child, &items, prefix, counter, depth);
            }
        }
    }

    /// Numbers `items`, which stand beside each other in the page at `doc_path`,
    /// and everything below them. They go on from `counter` below `prefix`.
    fn number_items(
        &mut self,
        doc_path: &str,
        items: &[TocItem<'_>],
        prefix: &[usize],
        counter: &mut usize,
        depth: NumberedDepth,
    ) {
        for item in items {
            let section = match item {
                TocItem::Toctree(placed) => {
                    self.number_toctree(doc_path, placed, prefix, counter, depth);
                    continue;
                }
                TocItem::Title(section) => *section,
                TocItem::Section(section) => Some(*section),
            };
            *counter += 1;
            let mut number = prefix.to_vec();
            number.push(*counter);
            if !depth.covers(number.len()) {
                continue;
            }
            let numbers = self.numbers.entry(doc_path.to_string()).or_default();
            if matches!(item, TocItem::Title(_)) {
                numbers.set_document(number.clone());
            }
            if let Some(section) = section {
                numbers.set_section(&section.id, number.clone());
            }
            let below = self.index.toc_below(doc_path, section);
            self.number_items(doc_path, &below, &number, &mut 0, depth);
        }
    }
}

/// Numbers one section and its subsections, for a `.. sectnum::`.
fn number_section(
    doc_path: &str,
    section: &OutlineSection,
    prefix: &[usize],
    counter: usize,
    depth: NumberedDepth,
    numbers: &mut BTreeMap<String, DocumentNumbers>,
) {
    let mut number = prefix.to_vec();
    number.push(counter);

    // Past the configured depth a section is left unnumbered rather than given
    // a number that would duplicate its parent's.
    if !depth.covers(number.len()) {
        return;
    }

    numbers
        .entry(doc_path.to_string())
        .or_default()
        .set_section(&section.id, number.clone());

    for (child_index, child) in section.children.iter().enumerate() {
        number_section(doc_path, child, &number, child_index + 1, depth, numbers);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{SectionId, TocEntry, Toctree, ToctreeOptions};
    use rinx_index::{DocumentOutline, ToctreeParent, ToctreePlace};
    use std::num::NonZeroUsize;

    fn toctree(docnames: &[&str], numbered: Option<NumberedDepth>) -> Toctree {
        let options = ToctreeOptions {
            numbered,
            ..ToctreeOptions::default()
        };
        Toctree {
            entries: docnames
                .iter()
                .map(|docname| TocEntry::Document {
                    title: None,
                    docname: (*docname).to_string(),
                    span: None,
                })
                .collect(),
            options,
        }
    }

    fn placed(toctree: Toctree) -> DocumentToctree {
        DocumentToctree {
            toctree,
            place: ToctreePlace::default(),
        }
    }

    fn section(title: &str, children: Vec<OutlineSection>) -> OutlineSection {
        OutlineSection {
            title: title.to_string(),
            id: SectionId::from_title(title),
            children,
        }
    }

    struct Fixture {
        index: ProjectIndex,
        universe: BTreeSet<String>,
    }

    impl Fixture {
        fn new(roots: &[&str], docs: &[&str]) -> Self {
            let index = ProjectIndex {
                root_documents: roots.iter().map(|r| format!("{r}.rst")).collect(),
                ..ProjectIndex::default()
            };
            let mut fixture = Self {
                index,
                universe: docs.iter().map(|d| format!("{d}.rst")).collect(),
            };
            for path in &fixture.universe {
                let title = path.clone();
                fixture.index.document_titles.insert(path.clone(), title);
            }
            fixture
        }

        fn with_toctree(mut self, owner: &str, toctree: Toctree) -> Self {
            self.index
                .toctrees
                .entry(format!("{owner}.rst"))
                .or_default()
                .push(placed(toctree));
            self
        }

        fn with_placed_toctree(
            mut self,
            owner: &str,
            docnames: &[&str],
            parent: ToctreeParent,
            sections_before: usize,
        ) -> Self {
            let placed = DocumentToctree {
                toctree: toctree(docnames, None),
                place: ToctreePlace {
                    parent,
                    sections_before,
                },
            };
            let toctrees = self.index.toctrees.entry(format!("{owner}.rst"));
            toctrees.or_default().push(placed);
            self
        }

        fn with_sections(mut self, docname: &str, sections: Vec<OutlineSection>) -> Self {
            self.index.document_outlines.insert(
                format!("{docname}.rst"),
                DocumentOutline {
                    sections,
                    title_section: None,
                    object_sections: Vec::new(),
                },
            );
            self
        }

        fn with_sectnum(mut self, docname: &str, options: SectnumOptions) -> Self {
            self.index.sectnum.insert(format!("{docname}.rst"), options);
            self
        }

        /// The number of each document and section that has one, as `a 1` and
        /// `a#one 1.1`.
        fn number_list(&self) -> Vec<String> {
            let numbers = self.numbers();
            let mut list = Vec::new();
            for path in &self.universe {
                let Some(numbers) = numbers.get(path) else {
                    continue;
                };
                let doc = path.trim_end_matches(".rst");
                if let Some(number) = numbers.document() {
                    list.push(format!("{doc} {}", rinx_index::join_number(number)));
                }
                for title in ["One", "Two", "Sub"] {
                    let id = SectionId::from_title(title);
                    if let Some(number) = numbers.section(&id) {
                        let number = rinx_index::join_number(number);
                        list.push(format!("{doc}#{} {number}", id.as_str()));
                    }
                }
            }
            list
        }

        fn numbers(&self) -> BTreeMap<String, DocumentNumbers> {
            assign_section_numbers(&self.index, &self.universe)
        }
    }

    #[test]
    fn test_numbered_toctree_numbers_its_entries_in_order() {
        // Given
        let fixture = Fixture::new(&["index"], &["index", "a", "b"]).with_toctree(
            "index",
            toctree(&["a", "b"], Some(NumberedDepth::Unlimited)),
        );

        // When
        let numbers = fixture.numbers();

        // Then
        assert_eq!(numbers["a.rst"].document(), Some([1].as_slice()));
        assert_eq!(numbers["b.rst"].document(), Some([2].as_slice()));
    }

    #[test]
    fn test_numbering_counts_documents_of_both_formats_together() {
        // Given
        let mut fixture = Fixture::new(&["index"], &["index", "b"]).with_toctree(
            "index",
            toctree(&["a", "b"], Some(NumberedDepth::Unlimited)),
        );
        fixture.universe.insert("a.md".to_string());
        fixture
            .index
            .document_titles
            .insert("a.md".to_string(), "A".to_string());
        fixture.index.document_outlines.insert(
            "a.md".to_string(),
            DocumentOutline {
                sections: vec![section("Install", vec![])],
                title_section: None,
                object_sections: Vec::new(),
            },
        );

        // When
        let numbers = fixture.numbers();

        // Then
        assert_eq!(numbers["a.md"].document(), Some([1].as_slice()));
        assert_eq!(
            numbers["a.md"].section(&SectionId::from_title("Install")),
            Some([1, 1].as_slice())
        );
        assert_eq!(numbers["b.rst"].document(), Some([2].as_slice()));
    }

    #[test]
    fn test_an_unnumbered_toctree_numbers_nothing() {
        // Given
        let fixture =
            Fixture::new(&["index"], &["index", "a"]).with_toctree("index", toctree(&["a"], None));

        // When
        let numbers = fixture.numbers();

        // Then
        assert!(numbers.is_empty());
    }

    #[test]
    fn test_numbering_continues_into_a_documents_sections() {
        // Given — a numbered chapter with two sections.
        let fixture = Fixture::new(&["index"], &["index", "a"])
            .with_toctree("index", toctree(&["a"], Some(NumberedDepth::Unlimited)))
            .with_sections(
                "a",
                vec![section("Install", vec![]), section("Use", vec![])],
            );

        // When
        let numbers = fixture.numbers();

        // Then — documents and sections share the counter.
        assert_eq!(numbers["a.rst"].document(), Some([1].as_slice()));
        assert_eq!(
            numbers["a.rst"].section(&SectionId::from_title("Install")),
            Some([1, 1].as_slice())
        );
        assert_eq!(
            numbers["a.rst"].section(&SectionId::from_title("Use")),
            Some([1, 2].as_slice())
        );
    }

    #[test]
    fn test_numbering_continues_into_subsections() {
        // Given
        let fixture = Fixture::new(&["index"], &["index", "a"])
            .with_toctree("index", toctree(&["a"], Some(NumberedDepth::Unlimited)))
            .with_sections(
                "a",
                vec![section("Install", vec![section("From Source", vec![])])],
            );

        // When
        let numbers = fixture.numbers();

        // Then
        assert_eq!(
            numbers["a.rst"].section(&SectionId::from_title("From Source")),
            Some([1, 1, 1].as_slice())
        );
    }

    #[test]
    fn test_numbering_crosses_document_boundaries() {
        // Given — index → a → a1, all numbered from one toctree.
        let fixture = Fixture::new(&["index"], &["index", "a", "a1"])
            .with_toctree("index", toctree(&["a"], Some(NumberedDepth::Unlimited)))
            .with_toctree("a", toctree(&["a1"], None));

        // When
        let numbers = fixture.numbers();

        // Then
        assert_eq!(numbers["a.rst"].document(), Some([1].as_slice()));
        assert_eq!(numbers["a1.rst"].document(), Some([1, 1].as_slice()));
    }

    /// `index` numbers `a`, which holds One, with Sub in it, and Two, `b` below
    /// its title, `c` below Sub in One and `d` at its end.
    fn toctrees_among_sections(depth: NumberedDepth) -> Fixture {
        let one = ToctreeParent::Section(SectionId::from_title("One"));
        Fixture::new(&["index"], &["index", "a", "b", "c", "d"])
            .with_toctree("index", toctree(&["a"], Some(depth)))
            .with_sections(
                "a",
                vec![
                    section("One", vec![section("Sub", vec![])]),
                    section("Two", vec![]),
                ],
            )
            .with_placed_toctree("a", &["b"], ToctreeParent::Title, 0)
            .with_placed_toctree("a", &["c"], one, 1)
            .with_placed_toctree("a", &["d"], ToctreeParent::Title, 2)
    }

    #[test]
    fn test_documents_and_sections_count_in_the_order_of_the_page() {
        // Given
        let fixture = toctrees_among_sections(NumberedDepth::Unlimited);

        // When
        let numbers = fixture.number_list();

        // Then
        assert_eq!(
            numbers,
            [
                "a 1",
                "a#one 1.2",
                "a#two 1.3",
                "a#sub 1.2.1",
                "b 1.1",
                "c 1.2.2",
                "d 1.4"
            ]
        );
    }

    #[test]
    fn test_numbered_depth_leaves_deeper_documents_to_another_toctree() {
        // Given a second toctree that numbers `c`
        let depth = NumberedDepth::Levels(NonZeroUsize::new(2).unwrap());
        let fixture = toctrees_among_sections(depth);

        // When
        let numbers = fixture.number_list();
        let again = fixture
            .with_toctree("index", toctree(&["c"], Some(depth)))
            .number_list();

        // Then
        let once = ["a 1", "a#one 1.2", "a#two 1.3", "b 1.1", "d 1.4"];
        assert_eq!(numbers, once);
        assert_eq!(again, [&once[..4], &["c 1", "d 1.4"]].concat());
    }

    #[test]
    fn test_several_titles_and_what_stands_beside_them_count_side_by_side() {
        // Given `a` with the titles One and Two and `b` above them, and `c` after
        let mut fixture = Fixture::new(&["index"], &["index", "a", "b", "c"])
            .with_toctree(
                "index",
                toctree(&["a", "c"], Some(NumberedDepth::Unlimited)),
            )
            .with_sections(
                "a",
                vec![
                    section("One", vec![section("Sub", vec![])]),
                    section("Two", vec![]),
                ],
            )
            .with_placed_toctree("a", &["b"], ToctreeParent::Page, 0);
        let outline = fixture.index.document_outlines.get_mut("a.rst").unwrap();
        outline.title_section = Some(SectionId::from_title("One"));

        // When
        let numbers = fixture.number_list();

        // Then
        assert_eq!(
            numbers,
            ["a 2", "a#one 2", "a#two 3", "a#sub 2.1", "b 1", "c 4"]
        );
    }

    #[test]
    fn test_a_page_without_a_title_takes_no_number() {
        // Given
        let mut fixture = Fixture::new(&["index"], &["index", "a", "b", "c"])
            .with_toctree(
                "index",
                toctree(&["a", "c"], Some(NumberedDepth::Unlimited)),
            )
            .with_placed_toctree("a", &["b"], ToctreeParent::Page, 0);
        fixture.index.document_titles.remove("a.rst");

        // When / Then
        assert_eq!(fixture.number_list(), ["b 1", "c 2"]);
    }

    #[test]
    fn test_a_document_is_not_numbered_by_its_own_toctree() {
        // Given `index` in its own toctree, and again in that of `a`; it asks for
        // numbers of its own, too
        let fixture = Fixture::new(&["index"], &["index", "a", "b"])
            .with_toctree(
                "index",
                toctree(&["index", "a"], Some(NumberedDepth::Unlimited)),
            )
            .with_toctree("a", toctree(&["index", "a", "b"], None))
            .with_sections("index", vec![section("One", vec![])])
            .with_sectnum("index", SectnumOptions::default());

        // When / Then
        assert_eq!(fixture.number_list(), ["a 1", "b 1.1", "index#one 1"]);
    }

    #[test]
    fn test_numbered_depth_stops_appending_past_its_limit() {
        // Given — `:numbered: 2`.
        let depth = NumberedDepth::Levels(NonZeroUsize::new(2).unwrap());
        let fixture = Fixture::new(&["index"], &["index", "a"])
            .with_toctree("index", toctree(&["a"], Some(depth)))
            .with_sections(
                "a",
                vec![section("Install", vec![section("From Source", vec![])])],
            );

        // When
        let numbers = fixture.numbers();

        // Then — the third level is left unnumbered, not truncated to `1.1`.
        assert_eq!(
            numbers["a.rst"].section(&SectionId::from_title("Install")),
            Some([1, 1].as_slice())
        );
        assert_eq!(
            numbers["a.rst"].section(&SectionId::from_title("From Source")),
            None
        );
    }

    #[test]
    fn test_a_nested_numbered_toctree_is_ignored_inside_a_numbered_subtree() {
        // Given — a's own toctree also says `:numbered:`.
        let fixture = Fixture::new(&["index"], &["index", "a", "a1"])
            .with_toctree("index", toctree(&["a"], Some(NumberedDepth::Unlimited)))
            .with_toctree("a", toctree(&["a1"], Some(NumberedDepth::Unlimited)));

        // When
        let numbers = fixture.numbers();

        // Then — a1 continues the outer numbering rather than restarting at 1.
        assert_eq!(numbers["a1.rst"].document(), Some([1, 1].as_slice()));
    }

    #[test]
    fn test_numbering_can_start_below_an_unnumbered_toctree() {
        // Given — the root's toctree is unnumbered; a's is numbered.
        let fixture = Fixture::new(&["index"], &["index", "a", "a1"])
            .with_toctree("index", toctree(&["a"], None))
            .with_toctree("a", toctree(&["a1"], Some(NumberedDepth::Unlimited)));

        // When
        let numbers = fixture.numbers();

        // Then — a is unnumbered, its child starts at 1.
        assert!(!numbers.contains_key("a.rst"));
        assert_eq!(numbers["a1.rst"].document(), Some([1].as_slice()));
    }

    #[test]
    fn test_numbering_terminates_on_a_cycle() {
        // Given — a references back to index.
        let fixture = Fixture::new(&["index"], &["index", "a"])
            .with_toctree("index", toctree(&["a"], Some(NumberedDepth::Unlimited)))
            .with_toctree("a", toctree(&["index"], None));

        // When
        let numbers = fixture.numbers();

        // Then
        assert_eq!(numbers["a.rst"].document(), Some([1].as_slice()));
    }

    #[test]
    fn test_sectnum_numbers_a_standalone_documents_sections() {
        // Given — no toctree at all, just a document with `.. sectnum::`.
        let fixture = Fixture::new(&["a"], &["a"])
            .with_sections(
                "a",
                vec![section("Install", vec![]), section("Use", vec![])],
            )
            .with_sectnum("a", SectnumOptions::default());

        // When
        let numbers = fixture.numbers();

        // Then — sections are numbered, but the document itself is not: plain
        // docutils has no notion of a document's own number.
        assert_eq!(numbers["a.rst"].document(), None);
        assert_eq!(
            numbers["a.rst"].section(&SectionId::from_title("Install")),
            Some([1].as_slice())
        );
        assert_eq!(
            numbers["a.rst"].section(&SectionId::from_title("Use")),
            Some([2].as_slice())
        );
    }

    #[test]
    fn test_sectnum_numbers_subsections_recursively() {
        // Given
        let fixture = Fixture::new(&["a"], &["a"])
            .with_sections(
                "a",
                vec![section("Install", vec![section("From Source", vec![])])],
            )
            .with_sectnum("a", SectnumOptions::default());

        // When
        let numbers = fixture.numbers();

        // Then
        assert_eq!(
            numbers["a.rst"].section(&SectionId::from_title("From Source")),
            Some([1, 1].as_slice())
        );
    }

    #[test]
    fn test_sectnum_start_offsets_the_first_top_level_number() {
        // Given — `:start: 5`.
        let options = SectnumOptions {
            start: std::num::NonZeroU32::new(5),
            ..SectnumOptions::default()
        };
        let fixture = Fixture::new(&["a"], &["a"])
            .with_sections(
                "a",
                vec![section("Install", vec![]), section("Use", vec![])],
            )
            .with_sectnum("a", options);

        // When
        let numbers = fixture.numbers();

        // Then
        assert_eq!(
            numbers["a.rst"].section(&SectionId::from_title("Install")),
            Some([5].as_slice())
        );
        assert_eq!(
            numbers["a.rst"].section(&SectionId::from_title("Use")),
            Some([6].as_slice())
        );
    }

    #[test]
    fn test_sectnum_depth_stops_appending_past_its_limit() {
        // Given — `:depth: 1`.
        let options = SectnumOptions {
            depth: NonZeroUsize::new(1),
            ..SectnumOptions::default()
        };
        let fixture = Fixture::new(&["a"], &["a"])
            .with_sections(
                "a",
                vec![section("Install", vec![section("From Source", vec![])])],
            )
            .with_sectnum("a", options);

        // When
        let numbers = fixture.numbers();

        // Then
        assert_eq!(
            numbers["a.rst"].section(&SectionId::from_title("Install")),
            Some([1].as_slice())
        );
        assert_eq!(
            numbers["a.rst"].section(&SectionId::from_title("From Source")),
            None
        );
    }

    #[test]
    fn test_sectnum_zero_depth_is_unlimited() {
        // Given — `:depth: 0` mirrors `.. contents::`'s own convention.
        let options = SectnumOptions {
            depth: None,
            ..SectnumOptions::default()
        };
        let fixture = Fixture::new(&["a"], &["a"])
            .with_sections(
                "a",
                vec![section("Install", vec![section("From Source", vec![])])],
            )
            .with_sectnum("a", options);

        // When
        let numbers = fixture.numbers();

        // Then
        assert_eq!(
            numbers["a.rst"].section(&SectionId::from_title("From Source")),
            Some([1, 1].as_slice())
        );
    }

    #[test]
    fn test_sectnum_records_prefix_and_suffix() {
        // Given
        let options = SectnumOptions {
            prefix: "Appendix ".to_string(),
            suffix: ".".to_string(),
            ..SectnumOptions::default()
        };
        let fixture = Fixture::new(&["a"], &["a"]).with_sectnum("a", options);

        // When
        let numbers = fixture.numbers();

        // Then
        assert_eq!(numbers["a.rst"].prefix(), "Appendix ");
        assert_eq!(numbers["a.rst"].suffix(), ".");
    }

    #[test]
    fn test_an_ancestor_numbered_toctree_wins_over_a_documents_own_sectnum() {
        // Given — `a` is reached by a `:numbered:` toctree *and* writes its
        // own `.. sectnum::`.
        let fixture = Fixture::new(&["index"], &["index", "a"])
            .with_toctree("index", toctree(&["a"], Some(NumberedDepth::Unlimited)))
            .with_sections("a", vec![section("Install", vec![])])
            .with_sectnum(
                "a",
                SectnumOptions {
                    prefix: "Ignored ".to_string(),
                    ..SectnumOptions::default()
                },
            );

        // When
        let numbers = fixture.numbers();

        // Then — the toctree's numbering wins: `a` gets a document number
        // (which plain `.. sectnum::` alone never assigns) and no prefix.
        assert_eq!(numbers["a.rst"].document(), Some([1].as_slice()));
        assert_eq!(numbers["a.rst"].prefix(), "");
    }
}
