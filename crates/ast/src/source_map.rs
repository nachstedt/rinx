//! Where a document's markup was written, as only the process that parsed it
//! knows.
//!
//! A [`Document`](crate::Document) is what every later build phase reads, and
//! all of it is written to the `.ast`: reading one back yields exactly what
//! was written. What only an editor asks of a parse — where each block runs,
//! which characters each name takes, which `.. include::` brought a file in —
//! lives here instead, beside the document rather than in it. A `SourceMap`
//! has no `Serialize` or `Deserialize` on purpose, so a build phase, which
//! holds nothing but what it read from a `.ast`, cannot have one: code that
//! needs it there does not compile.

use std::collections::BTreeMap;

use crate::block_id::BlockId;
use crate::entity::EntityId;
use crate::include_site::IncludeSite;
use crate::named::NameId;
use crate::span::{Position, Span};
use crate::suppression::SuppressionSite;
use crate::syntax::SyntaxTable;

/// One use of a role the library's parse configuration ignores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoredRoleUse {
    /// The role's name as written, domain prefix included.
    pub name: String,
    /// Where its `:name:` stands.
    pub span: Span,
}

/// A link of raw HTML, which goes to the page as written, so that no rename
/// edits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlLink {
    /// The `href` of its tag, character references read.
    pub href: String,
    /// Where the tag stands.
    pub span: Span,
}

/// What the parser recorded about where a document's markup was written,
/// beside the [`Document`](crate::Document) it parsed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceMap {
    /// The blocks an editor folds and the names it colours, as the parser
    /// read them.
    pub syntax: SyntaxTable,
    /// Every `.. include::` whose file was parsed in, in the order they were
    /// met — what an editor needs to point at the line that included a
    /// problem.
    pub include_sites: Vec<IncludeSite>,
    /// Every use of a role the library's parse configuration ignores, in the
    /// order they were read — which the document does not show, an ignored
    /// role being plain text there.
    pub ignored_roles: Vec<IgnoredRoleUse>,
    /// Every link that raw HTML of the document writes, in the order they
    /// were read.
    pub html_links: Vec<HtmlLink>,
    /// Exactly the characters of each name the document was written with, by
    /// the [`NameId`] its [`Named`](crate::Named) value carries.
    names: Vec<Span>,
    /// The lines of each block a definition was written as, by the
    /// [`BlockId`] its node carries.
    block_lines: Vec<Span>,
    /// Every block a `.. noqa:` written before it would cover, in the order
    /// the parser resolved them — an enclosing block after the blocks nested
    /// in it.
    suppression_sites: Vec<SuppressionSite>,
    /// Where the destination of each link of Markdown into the project stands,
    /// by the place of the link: between its own parentheses or brackets, or in
    /// the link definition it names. Where that of an image is: the value of its
    /// `:target:`, when it names one.
    link_destinations: BTreeMap<Span, Span>,
    /// The ids each relation option of an entity lists, by the place of the
    /// option.
    listed_ids: BTreeMap<Span, Vec<ListedId>>,
}

/// An entity id among those a relation option lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedId {
    pub id: EntityId,
    /// Exactly its characters — `None` when an escape of YAML writes some of
    /// them, so that they do not stand together.
    pub span: Option<Span>,
}

impl SourceMap {
    /// Records that a name was written as exactly the characters of `span`,
    /// yielding the id its value carries — the one way an id is made.
    ///
    /// # Panics
    ///
    /// When a document records more than `u32::MAX` names.
    pub fn record_name(&mut self, span: Span) -> NameId {
        let index = u32::try_from(self.names.len()).expect("fewer than 2^32 names");
        self.names.push(span);
        NameId::new(index)
    }

    /// Exactly the characters the name recorded under `id` was written as —
    /// `None` when `id` came from a different parse, whose map holds fewer
    /// names.
    #[must_use]
    pub fn name_span(&self, id: NameId) -> Option<Span> {
        self.names.get(id.index()).copied()
    }

    /// Records that a block was written over `lines`, yielding the id its node
    /// carries — the one way an id is made.
    ///
    /// # Panics
    ///
    /// When a document records more than `u32::MAX` blocks.
    pub fn record_block_lines(&mut self, lines: Span) -> BlockId {
        let index = u32::try_from(self.block_lines.len()).expect("fewer than 2^32 blocks");
        self.block_lines.push(lines);
        BlockId::new(index)
    }

    /// The lines the block recorded under `id` was written over — `None` when
    /// `id` came from a different parse, whose map holds fewer blocks.
    #[must_use]
    pub fn block_lines(&self, id: BlockId) -> Option<Span> {
        self.block_lines.get(id.index()).copied()
    }

    /// Where `span` lies in the document: the span itself when the document
    /// wrote it, or else the `.. include::` the document wrote that brought
    /// its file in, directly or through nested includes — `None` for a file
    /// no such include brought in (`rst_prolog`, `rst_epilog`).
    #[must_use]
    pub fn place_in_document(&self, span: Span) -> Option<Span> {
        let Some(file) = span.file else {
            return Some(span);
        };
        let sites = &self.include_sites;
        sites
            .iter()
            .filter(|site| {
                site.directive
                    .is_some_and(|directive| directive.file.is_none())
            })
            .find(|site| site.reached_files(sites).contains(&file))
            .and_then(|site| site.directive)
    }

    /// Records that the link at `link` has its destination written at
    /// `destination`.
    pub fn record_link_destination(&mut self, link: Span, destination: Span) {
        self.link_destinations.insert(link, destination);
    }

    /// Where the destination of the link at `link` is written, its angle
    /// brackets included — `None` when no such link was recorded.
    #[must_use]
    pub fn link_destination(&self, link: Span) -> Option<Span> {
        self.link_destinations.get(&link).copied()
    }

    /// Records that the relation option at `option` lists `ids`. Options in what
    /// a substitution inserts are all at one place, which then has the ids of
    /// each.
    pub fn record_listed_ids(&mut self, option: Span, ids: Vec<ListedId>) {
        self.listed_ids.entry(option).or_default().extend(ids);
    }

    /// The ids the relation option at `option` lists, in their order — none
    /// when no such option was recorded.
    #[must_use]
    pub fn listed_ids(&self, option: Span) -> &[ListedId] {
        self.listed_ids.get(&option).map_or(&[], Vec::as_slice)
    }

    /// The listed id at `position` of the document's own text, or right behind
    /// its last character, and its characters.
    #[must_use]
    pub fn listed_id_at(&self, position: Position) -> Option<(&EntityId, Span)> {
        let own = self.listed_ids.values().flatten().filter_map(|listed| {
            let span = listed.span.filter(|span| span.file.is_none())?;
            Some((&listed.id, span))
        });
        own.into_iter()
            .find(|(_, span)| span.start <= position && position <= span.end)
    }

    /// Records that a `.. noqa:` written before a block would cover `site`.
    pub fn record_suppression_site(&mut self, site: SuppressionSite) {
        self.suppression_sites.push(site);
    }

    /// Every block a `.. noqa:` written before it would cover.
    #[must_use]
    pub fn suppression_sites(&self) -> &[SuppressionSite] {
        &self.suppression_sites
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_format::SourceFormat;
    use crate::span::{FileId, Position};
    use std::path::Path;

    #[test]
    fn test_a_default_source_map_records_nothing() {
        // Given / When
        let map = SourceMap::default();

        // Then
        assert_eq!(map.syntax, SyntaxTable::new());
        assert!(map.include_sites.is_empty());
        assert!(map.ignored_roles.is_empty());
        assert_eq!(map.name_span(NameId::new(0)), None);
        assert_eq!(map.block_lines(BlockId::new(0)), None);
        assert!(map.suppression_sites().is_empty());
    }

    #[test]
    fn test_listed_ids_are_found_by_their_option_and_by_a_position_on_one() {
        // Given `:links: A_1, B_2`, the second written with an escape, and an
        // option of an included file
        let mut map = SourceMap::default();
        let span = |from, to| Span::new(Position::new(3, from), Position::new(3, to));
        let listed = |id: &str, span| ListedId {
            id: EntityId::new(id).unwrap(),
            span,
        };
        let ids = vec![listed("A_1", Some(span(9, 12))), listed("B_2", None)];
        let included = Span {
            file: Some(crate::FileId::new(0)),
            ..span(20, 23)
        };

        // When
        map.record_listed_ids(span(1, 17), ids.clone());
        map.record_listed_ids(included, vec![listed("C_3", Some(included))]);

        // Then
        assert_eq!(map.listed_ids(span(1, 17)), ids);
        assert_eq!(map.listed_ids(span(1, 18)), []);
        let at = |column| map.listed_id_at(Position::new(3, column));
        for column in [9, 12] {
            assert_eq!(at(column), Some((&ids[0].id, span(9, 12))));
        }
        for column in [8, 13, 14, 21] {
            assert_eq!(at(column), None);
        }
    }

    #[test]
    fn test_a_link_destination_is_found_by_the_place_of_its_link() {
        // Given
        let at = |line| Span::new(Position::new(line, 1), Position::new(line, 9));
        let mut map = SourceMap::default();

        // When
        map.record_link_destination(at(1), at(7));

        // Then
        assert_eq!(map.link_destination(at(1)), Some(at(7)));
        assert_eq!(map.link_destination(at(7)), None);
    }

    #[test]
    fn test_recorded_suppression_sites_are_listed_in_order() {
        // Given
        let mut map = SourceMap::default();
        let site = |line| SuppressionSite {
            block: Span::new(Position::new(line, 1), Position::new(line, 9)),
            comment: None,
            format: SourceFormat::Rst,
        };

        // When
        map.record_suppression_site(site(3));
        map.record_suppression_site(site(1));

        // Then
        assert_eq!(map.suppression_sites(), [site(3), site(1)]);
    }

    #[test]
    fn test_recorded_block_lines_are_found_by_their_id() {
        // Given
        let mut map = SourceMap::default();
        let title = Span::new(Position::new(1, 1), Position::new(1, 13));
        let marker = Span::new(Position::new(4, 1), Position::new(4, 21));

        // When
        let title_id = map.record_block_lines(title);
        let marker_id = map.record_block_lines(marker);

        // Then
        assert_ne!(title_id, marker_id);
        assert_eq!(map.block_lines(title_id), Some(title));
        assert_eq!(map.block_lines(marker_id), Some(marker));
    }

    #[test]
    fn test_names_and_blocks_are_counted_apart() {
        // Given
        let mut map = SourceMap::default();
        let line = Span::new(Position::new(2, 1), Position::new(2, 9));

        // When — a name recorded first does not offset the first block's id
        map.record_name(line);
        let block = map.record_block_lines(line);

        // Then
        assert_eq!(block, BlockId::new(0));
    }

    #[test]
    fn test_a_recorded_name_is_found_by_its_id() {
        // Given
        let mut map = SourceMap::default();
        let first = Span::new(Position::new(4, 5), Position::new(4, 12));
        let second = Span::new(Position::new(9, 8), Position::new(9, 13));

        // When
        let first_id = map.record_name(first);
        let second_id = map.record_name(second);

        // Then
        assert_ne!(first_id, second_id);
        assert_eq!(map.name_span(first_id), Some(first));
        assert_eq!(map.name_span(second_id), Some(second));
    }

    /// An include site on `line` of `within` (`None` for the document)
    /// bringing in `file`.
    fn include_site(within: Option<u32>, line: u32, file: u32) -> IncludeSite {
        IncludeSite {
            directive: Some(
                Span::new(Position::new(line, 1), Position::new(line, 12))
                    .with_file(within.map(FileId::new)),
            ),
            file: FileId::new(file),
        }
    }

    /// Lines 1 to 2 of `file` (`None` for the document).
    fn lines_in(file: Option<u32>) -> Span {
        Span::new(Position::new(1, 1), Position::new(2, 5)).with_file(file.map(FileId::new))
    }

    #[test]
    fn test_place_in_document_keeps_a_span_of_the_document() {
        // Given
        let map = SourceMap::default();

        // When
        let placed = map.place_in_document(lines_in(None));

        // Then
        assert_eq!(placed, Some(lines_in(None)));
    }

    #[test]
    fn test_place_in_document_places_a_fragment_on_its_include() {
        // Given the document includes file 0 on line 7
        let map = SourceMap {
            include_sites: vec![include_site(None, 7, 0)],
            ..SourceMap::default()
        };

        // When
        let placed = map.place_in_document(lines_in(Some(0)));

        // Then
        assert_eq!(placed, include_site(None, 7, 0).directive);
    }

    #[test]
    fn test_place_in_document_places_a_nested_fragment_on_the_documents_include() {
        // Given the document includes file 0 on line 7, which includes file 1
        let map = SourceMap {
            include_sites: vec![include_site(None, 7, 0), include_site(Some(0), 2, 1)],
            ..SourceMap::default()
        };

        // When
        let placed = map.place_in_document(lines_in(Some(1)));

        // Then
        assert_eq!(placed, include_site(None, 7, 0).directive);
    }

    #[test]
    fn test_place_in_document_places_no_file_an_include_did_not_bring_in() {
        // Given — file 1 is a prolog, which no `.. include::` brought in
        let map = SourceMap {
            include_sites: vec![include_site(None, 7, 0)],
            ..SourceMap::default()
        };

        // When
        let placed = map.place_in_document(lines_in(Some(1)));

        // Then
        assert_eq!(placed, None);
    }

    /// Every `.rs` file under `dir`, recursively.
    fn rust_files(dir: &Path) -> Vec<std::path::PathBuf> {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(dir).expect("reads the source directory") {
            let path = entry.expect("reads an entry").path();
            if path.is_dir() {
                files.extend(rust_files(&path));
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                files.push(path);
            }
        }
        files
    }

    #[test]
    fn test_no_ast_field_is_left_out_of_the_ast_file() {
        // Given every source file of this crate. The attribute is spelled in
        // pieces so this file does not find itself.
        let needle = format!("serde({})", "skip");
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");

        // When
        let skipping: Vec<String> = rust_files(&src)
            .into_iter()
            .filter(|path| {
                std::fs::read_to_string(path)
                    .expect("reads a source file")
                    .contains(&needle)
            })
            .map(|path| path.display().to_string())
            .collect();

        // Then — what only an editor reads belongs in `SourceMap`, so that a
        // document read back from a `.ast` is the document that was written
        assert_eq!(skipping, Vec::<String>::new());
    }
}
