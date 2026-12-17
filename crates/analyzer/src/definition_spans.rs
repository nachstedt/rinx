//! The spans of one document's definitions, collected by the indexing walk
//! as it records each name, and resolved into the [`DefinitionSites`] a
//! [`crate::DocumentAnalysis`] keeps beside its index fragment.
//!
//! Recorded at the very place the walk inserts a name into the index, so a
//! site exists under exactly the key the index names the definition by —
//! scope qualification, an option's several names and `:no-index:` included
//! — without a second copy of those rules (`docs/decisions/045-definition-spans.md`).

use std::collections::BTreeMap;

use rinx_ast::{BlockId, Document, Named, SourceMap, Span};
use rinx_index::{DefinitionKey, DefinitionSite, DefinitionSites, NameRange};

/// Every definition met so far, by what the index names it, in the order
/// the walk met them: where each was written, and its name's characters
/// when it has one. Both are looked up in the source map of the parse,
/// which a build, holding a document read from a `.ast`, does not have —
/// a definition is recorded all the same, so a key recorded twice is a
/// name the document defines twice in every phase alike.
#[derive(Debug, Default)]
pub(crate) struct DefinitionSpans<'m> {
    source_map: Option<&'m SourceMap>,
    definitions: BTreeMap<DefinitionKey, Vec<Placement>>,
}

/// Where one definition was written, as far as the parse placed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Placement {
    /// The definition's own lines.
    pub(crate) span: Option<Span>,
    /// Its name's characters within them.
    pub(crate) name: Option<Span>,
}

impl<'m> DefinitionSpans<'m> {
    /// No spans yet, finding names' characters in `source_map` when there is
    /// one.
    pub(crate) fn new(source_map: Option<&'m SourceMap>) -> Self {
        Self {
            source_map,
            definitions: BTreeMap::new(),
        }
    }

    /// Exactly the characters `name` was written as, when the parse recorded
    /// them and its source map is at hand.
    pub(crate) fn name_span<T>(&self, name: &Named<T>) -> Option<Span> {
        self.source_map?.name_span(name.id()?)
    }

    /// The lines the block `block` was written over, when the parse recorded
    /// them and its source map is at hand.
    pub(crate) fn block_lines(&self, block: Option<BlockId>) -> Option<Span> {
        self.source_map?.block_lines(block?)
    }

    /// Records a definition of `key`, written at `span`.
    pub(crate) fn record(&mut self, key: DefinitionKey, span: Option<Span>) {
        self.record_at(key, span, None);
    }

    /// Records a definition of `key`, as [`Self::record`] does, and where
    /// its `name` was written within that.
    pub(crate) fn record_named<T>(
        &mut self,
        key: DefinitionKey,
        span: Option<Span>,
        name: &Named<T>,
    ) {
        let name = self.name_span(name);
        self.record_at(key, span, name);
    }

    /// Records a definition of `key`, as [`Self::record`] does, and where
    /// its name was written within that (`name`), for a definition whose
    /// spans were already looked up.
    pub(crate) fn record_at(&mut self, key: DefinitionKey, span: Option<Span>, name: Option<Span>) {
        self.definitions
            .entry(key)
            .or_default()
            .push(Placement { span, name });
    }

    /// Every key recorded more than once, with all its definitions in the
    /// order they were recorded: what the document defines twice.
    pub(crate) fn duplicates(&self) -> Vec<(DefinitionKey, Vec<Placement>)> {
        self.definitions
            .iter()
            .filter(|(_, placements)| placements.len() > 1)
            .map(|(key, placements)| (key.clone(), placements.clone()))
            .collect()
    }

    /// The sites of `doc`'s definitions, each the first definition of its
    /// key the parse placed — a name defined twice leads to where it was
    /// defined first. Each names the fragment it was written in by its path
    /// rather than by `doc`'s file id, which means nothing outside `doc`. A
    /// span naming a file `doc` does not list is dropped: there would be
    /// nowhere to lead.
    pub(crate) fn into_sites(self, doc: &Document) -> DefinitionSites {
        let mut sites = DefinitionSites::default();
        for (key, placements) in self.definitions {
            let Some((span, name)) = placements
                .into_iter()
                .find_map(|placement| placement.span.map(|span| (span, placement.name)))
            else {
                continue;
            };
            let file = match span.file {
                None => None,
                Some(_) => match doc.span_path(Some(span)) {
                    Some(path) => Some(path.to_string()),
                    None => continue,
                },
            };
            sites.insert(
                key,
                DefinitionSite {
                    file,
                    start: span.start,
                    end: span.end,
                    // A name is written within its definition, so in its file.
                    name: name
                        .filter(|name| name.file == span.file)
                        .map(|name| NameRange {
                            start: name.start,
                            end: name.end,
                        }),
                },
            );
        }
        sites
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{FileId, Position, TargetName};

    fn span(line: u32) -> Span {
        Span::new(Position::new(line, 1), Position::new(line, 8))
    }

    fn label(name: &str) -> DefinitionKey {
        DefinitionKey::Label(TargetName::new(name))
    }

    #[test]
    fn test_record_ignores_a_definition_without_a_span() {
        // Given
        let mut spans = DefinitionSpans::new(None);

        // When
        spans.record(label("install"), None);

        // Then
        let doc = Document::new("guide.rst".to_string(), vec![]);
        assert!(spans.into_sites(&doc).is_empty());
    }

    #[test]
    fn test_record_at_keeps_the_definition_and_its_name() {
        // Given
        let mut spans = DefinitionSpans::new(None);

        // When
        spans.record_at(label("install"), Some(span(2)), Some(span(3)));
        spans.record_at(label("missing"), None, Some(span(5)));

        // Then
        let doc = Document::new("guide.rst".to_string(), vec![]);
        let sites = spans.into_sites(&doc);
        assert!(sites.get(&label("missing")).is_none());
        let site = sites.get(&label("install")).expect("recorded");
        assert_eq!(site.start, Position::new(2, 1));
        assert_eq!(
            site.name,
            Some(NameRange {
                start: Position::new(3, 1),
                end: Position::new(3, 8),
            })
        );
    }

    #[test]
    fn test_record_keeps_the_first_span_of_a_key_recorded_twice() {
        // Given
        let mut spans = DefinitionSpans::new(None);

        // When
        spans.record(label("install"), Some(span(2)));
        spans.record(label("install"), Some(span(9)));

        // Then
        let doc = Document::new("guide.rst".to_string(), vec![]);
        let sites = spans.into_sites(&doc);
        assert_eq!(
            sites.get(&label("install")).map(|site| site.start.line),
            Some(2)
        );
    }

    #[test]
    fn test_record_leads_to_the_first_placed_definition_of_a_key() {
        // Given
        let mut spans = DefinitionSpans::new(None);

        // When
        spans.record(label("install"), None);
        spans.record(label("install"), Some(span(9)));

        // Then
        let doc = Document::new("guide.rst".to_string(), vec![]);
        let sites = spans.into_sites(&doc);
        assert_eq!(
            sites.get(&label("install")).map(|site| site.start.line),
            Some(9)
        );
    }

    #[test]
    fn test_duplicates_lists_every_definition_of_a_key_recorded_twice() {
        // Given
        let mut spans = DefinitionSpans::new(None);
        spans.record_at(label("install"), Some(span(2)), Some(span(3)));
        spans.record(label("setup"), Some(span(4)));
        spans.record(label("install"), None);
        spans.record(label("install"), Some(span(9)));

        // When
        let duplicates = spans.duplicates();

        // Then
        assert_eq!(
            duplicates,
            vec![(
                label("install"),
                vec![
                    Placement {
                        span: Some(span(2)),
                        name: Some(span(3)),
                    },
                    Placement {
                        span: None,
                        name: None,
                    },
                    Placement {
                        span: Some(span(9)),
                        name: None,
                    },
                ],
            )]
        );
    }

    #[test]
    fn test_duplicates_is_empty_when_every_key_is_recorded_once() {
        // Given
        let mut spans = DefinitionSpans::new(None);
        spans.record(label("install"), Some(span(2)));
        spans.record(label("setup"), None);

        // When / Then
        assert!(spans.duplicates().is_empty());
    }

    #[test]
    fn test_into_sites_names_a_fragment_by_its_path_and_the_document_by_none() {
        // Given
        let mut doc = Document::new("guide.rst".to_string(), vec![]);
        let fragment = doc.intern_source_file("shared/install.rst");
        let mut spans = DefinitionSpans::new(None);
        spans.record(label("own"), Some(span(1)));
        spans.record(label("included"), Some(span(4).with_file(Some(fragment))));

        // When
        let sites = spans.into_sites(&doc);

        // Then
        assert_eq!(
            sites.get(&label("own")),
            Some(&DefinitionSite {
                file: None,
                start: Position::new(1, 1),
                end: Position::new(1, 8),
                name: None,
            })
        );
        assert_eq!(
            sites
                .get(&label("included"))
                .and_then(|site| site.file.as_deref()),
            Some("shared/install.rst")
        );
    }

    #[test]
    fn test_record_named_keeps_where_the_name_was_written() {
        // Given — `.. _install:` with its name in columns 5 to 12
        let mut map = SourceMap::default();
        let name = map.record_name(Span::new(Position::new(2, 5), Position::new(2, 12)));
        let mut spans = DefinitionSpans::new(Some(&map));

        // When
        spans.record_named(
            label("install"),
            Some(span(2)),
            &Named::new(TargetName::new("install"), Some(name)),
        );

        // Then
        let doc = Document::new("guide.rst".to_string(), vec![]);
        assert_eq!(
            spans
                .into_sites(&doc)
                .get(&label("install"))
                .and_then(|site| site.name),
            Some(NameRange {
                start: Position::new(2, 5),
                end: Position::new(2, 12),
            })
        );
    }

    #[test]
    fn test_record_named_records_no_name_without_a_source_map() {
        // Given — a name the parse recorded, but no map to find it in, as in
        // a build reading its document from a `.ast`
        let mut map = SourceMap::default();
        let name = map.record_name(Span::new(Position::new(2, 5), Position::new(2, 12)));
        let mut spans = DefinitionSpans::new(None);

        // When
        spans.record_named(
            label("install"),
            Some(span(2)),
            &Named::new(TargetName::new("install"), Some(name)),
        );

        // Then
        let doc = Document::new("guide.rst".to_string(), vec![]);
        let sites = spans.into_sites(&doc);
        let site = sites.get(&label("install")).expect("a site");
        assert_eq!((site.start.line, site.name), (2, None));
    }

    #[test]
    fn test_record_named_records_no_name_the_parser_did_not_place() {
        // Given
        let mut spans = DefinitionSpans::new(None);

        // When
        spans.record_named(
            label("install"),
            Some(span(2)),
            &Named::unplaced(TargetName::new("install")),
        );

        // Then
        let doc = Document::new("guide.rst".to_string(), vec![]);
        let sites = spans.into_sites(&doc);
        let site = sites.get(&label("install")).expect("a site");
        assert_eq!((site.start.line, site.name), (2, None));
    }

    #[test]
    fn test_record_named_ignores_a_definition_without_a_span() {
        // Given
        let mut spans = DefinitionSpans::new(None);

        // When
        spans.record_named(
            label("install"),
            None,
            &Named::unplaced(TargetName::new("install")),
        );

        // Then
        let doc = Document::new("guide.rst".to_string(), vec![]);
        assert!(spans.into_sites(&doc).is_empty());
    }

    #[test]
    fn test_into_sites_drops_a_span_naming_a_file_the_document_does_not_list() {
        // Given
        let doc = Document::new("guide.rst".to_string(), vec![]);
        let mut spans = DefinitionSpans::new(None);
        spans.record(label("lost"), Some(span(1).with_file(Some(FileId::new(3)))));

        // When / Then
        assert!(spans.into_sites(&doc).is_empty());
    }
}
