//! What a parse records on the side: the problems it found, the `.. noqa:`
//! comments excusing some of them, and the files it spliced text in from.

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{Diagnostic, FileId, IncludeSite, Suppression};

use crate::expansion_budget::ExpansionBudget;

/// The least one repeated include counts for, in bytes: finding and reading a
/// file takes time however little it holds.
const MIN_INCLUDE_COST: usize = 1024;

/// The collector every block-level parser is handed.
///
/// Diagnostics and suppressions travel together because they are produced by
/// the same pass and are meaningless apart — a suppression is only ever read
/// to decide whether a diagnostic is shown. Bundling them is also what keeps
/// the parser's signatures unchanged: [`Self::push`] is deliberately named
/// and shaped like `Vec::push`, so the several dozen call sites that report a
/// diagnostic read exactly as they did when this was a plain `Vec`.
///
/// The included-file table joined them for the same reason: it is produced by
/// the same pass, it is meaningless on its own, and it is what the other two
/// are read *against* — a [`Span`](rinx_ast::Span) from an
/// `.. include::` names its file by an index into it, and a `.. noqa:` in that
/// file matches only diagnostics carrying the same index.
#[derive(Debug, Default)]
pub(crate) struct Diagnostics {
    entries: Vec<Diagnostic>,
    suppressions: Vec<Suppression>,
    source_files: Vec<String>,
    /// Where each path stands in `source_files`.
    source_file_ids: BTreeMap<String, FileId>,
    include_sites: Vec<IncludeSite>,
    include_budget: ExpansionBudget,
}

impl Diagnostics {
    /// Records a problem found while parsing.
    pub(crate) fn push(&mut self, diagnostic: Diagnostic) {
        self.entries.push(diagnostic);
    }

    /// Records several problems found while parsing.
    pub(crate) fn extend(&mut self, diagnostics: impl IntoIterator<Item = Diagnostic>) {
        self.entries.extend(diagnostics);
    }

    /// How many problems were recorded so far.
    pub(crate) const fn count(&self) -> usize {
        self.entries.len()
    }

    /// Leaves out what is recorded twice among the problems from the one at
    /// `start` on.
    pub(crate) fn drop_repeated_from(&mut self, start: usize) {
        let added = self.entries.split_off(start.min(self.entries.len()));
        let mut known = BTreeSet::new();
        let is_first: Vec<bool> = added
            .iter()
            .map(|found| known.insert((found.span, found.code.as_str(), &found.message)))
            .collect();
        let added = added.into_iter().zip(is_first);
        self.entries
            .extend(added.filter_map(|(found, is_first)| is_first.then_some(found)));
    }

    /// Records a `.. noqa:` comment's resolved range.
    pub(crate) fn suppress(&mut self, suppression: Suppression) {
        self.suppressions.push(suppression);
    }

    /// Records `path` as a file whose text was spliced into the document, and
    /// returns the id spans in it carry.
    ///
    /// Deduplicating, so a fragment included in twenty places costs one entry
    /// and every span in it compares equal on its file — see
    /// [`rinx_ast::Document::intern_source_file`], whose contract this
    /// mirrors for the parse that builds one.
    pub(crate) fn intern_source_file(&mut self, path: &str) -> FileId {
        if let Some(id) = self.source_file_ids.get(path) {
            return *id;
        }
        let id = FileId::new(u32::try_from(self.source_files.len()).unwrap_or(u32::MAX));
        self.source_files.push(path.to_string());
        self.source_file_ids.insert(path.to_string(), id);
        id
    }

    /// Records an `.. include::` whose file is about to be parsed in.
    pub(crate) fn record_include_site(&mut self, site: IncludeSite) {
        self.include_sites.push(site);
    }

    /// Counts an include of `length` bytes of `file` against what may be
    /// included repeatedly, or returns `false` when it is too much. The first
    /// include of a file, before [`Self::intern_source_file`] records it,
    /// always fits.
    pub(crate) fn spend_include_budget(&mut self, file: &str, length: usize) -> bool {
        let repeated = self.source_file_ids.contains_key(file);
        !repeated || self.include_budget.spend(length.max(MIN_INCLUDE_COST))
    }

    /// The include sites recorded so far, leaving none behind — for the
    /// caller that builds the `Document`, alongside [`Self::into_parts`].
    pub(crate) fn take_include_sites(&mut self) -> Vec<IncludeSite> {
        std::mem::take(&mut self.include_sites)
    }

    /// Everything recorded, for the caller that builds the `Document`.
    pub(crate) fn into_parts(self) -> (Vec<Diagnostic>, Vec<Suppression>, Vec<String>) {
        (self.entries, self.suppressions, self.source_files)
    }

    /// The diagnostics recorded so far.
    #[cfg(test)]
    pub(crate) fn entries(&self) -> &[Diagnostic] {
        &self.entries
    }

    /// Iterates the diagnostics recorded so far.
    #[cfg(test)]
    pub(crate) fn iter(&self) -> std::slice::Iter<'_, Diagnostic> {
        self.entries.iter()
    }

    /// The included files recorded so far.
    #[cfg(test)]
    pub(crate) fn source_files(&self) -> &[String] {
        &self.source_files
    }

    /// The suppressions recorded so far.
    #[cfg(test)]
    pub(crate) fn suppressions(&self) -> &[Suppression] {
        &self.suppressions
    }

    /// Whether nothing at all was recorded.
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.suppressions.is_empty()
    }

    /// How many diagnostics were recorded.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
impl std::ops::Index<usize> for Diagnostics {
    type Output = Diagnostic;

    fn index(&self, index: usize) -> &Diagnostic {
        &self.entries[index]
    }
}

/// The lines `code` is reported on when `input` is parsed as a document, for
/// a test about where a diagnostic points rather than whether it is raised.
#[cfg(test)]
pub(crate) fn lines_reported(input: &str, code: rinx_ast::DiagnosticCode) -> Vec<u32> {
    crate::parse_document("index.rst", input)
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == code)
        .filter_map(|diagnostic| diagnostic.span.map(|span| span.start.line))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{DiagnosticCode, SuppressionCodes};

    #[test]
    fn test_drop_repeated_from_keeps_the_first_and_all_above() {
        // Given
        let found =
            |message: &str| Diagnostic::at(DiagnosticCode::SubstitutionUndefined, message, None);
        let mut diagnostics = Diagnostics::default();
        diagnostics.extend(["a", "a", "a", "b", "a"].map(found));

        // When
        diagnostics.drop_repeated_from(2);
        diagnostics.drop_repeated_from(9);

        // Then
        assert_eq!(diagnostics.entries(), ["a", "a", "a", "b"].map(found));
        assert_eq!(diagnostics.count(), 4);
    }

    #[test]
    fn test_lines_reported_names_the_lines_of_one_code_only() {
        // Given — an unknown directive on line 3, after a paragraph
        let input = "Intro.\n\n.. bogus::\n";

        // When / Then
        assert_eq!(lines_reported(input, DiagnosticCode::DirectiveUnknown), [3]);
        assert!(lines_reported(input, DiagnosticCode::TableDirectiveNotATable).is_empty());
    }

    #[test]
    fn test_a_new_collector_is_empty() {
        // Given / When
        let diagnostics = Diagnostics::default();

        // Then
        assert!(diagnostics.is_empty());
        assert_eq!(diagnostics.len(), 0);
    }

    #[test]
    fn test_push_records_a_diagnostic() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When
        diagnostics.push(Diagnostic::without_span(
            DiagnosticCode::CsvNoData,
            "no data",
        ));

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, DiagnosticCode::CsvNoData);
    }

    #[test]
    fn test_suppress_records_a_suppression_without_touching_diagnostics() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When
        diagnostics.suppress(Suppression {
            start_line: 1,
            end_line: 2,
            codes: SuppressionCodes::All,
            file: None,
        });

        // Then — the two collections are independent
        assert_eq!(diagnostics.suppressions().len(), 1);
        assert_eq!(diagnostics.len(), 0);
        assert!(!diagnostics.is_empty());
    }

    #[test]
    fn test_the_first_include_of_a_file_fits_whatever_its_length() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When / Then
        assert!(diagnostics.spend_include_budget("a.rst", usize::MAX));
        diagnostics.intern_source_file("a.rst");
        assert!(diagnostics.spend_include_budget("a.rst", 1));
        assert!(!diagnostics.spend_include_budget("a.rst", usize::MAX));
        assert!(diagnostics.spend_include_budget("b.rst", usize::MAX));
    }

    #[test]
    fn test_the_number_of_empty_includes_is_bounded() {
        // Given
        let mut diagnostics = Diagnostics::default();
        diagnostics.intern_source_file("a.rst");

        // When
        let accepted = std::iter::repeat_with(|| diagnostics.spend_include_budget("a.rst", 0))
            .take_while(|accepted| *accepted)
            .count();

        // Then
        assert_eq!(accepted, 16 * 1024);
    }

    #[test]
    fn test_into_parts_yields_both_collections() {
        // Given one of each
        let mut diagnostics = Diagnostics::default();
        diagnostics.push(Diagnostic::without_span(
            DiagnosticCode::CsvNoData,
            "no data",
        ));
        diagnostics.suppress(Suppression {
            start_line: 1,
            end_line: 2,
            codes: SuppressionCodes::All,
            file: None,
        });

        // When
        let (entries, suppressions, source_files) = diagnostics.into_parts();

        // Then
        assert_eq!(entries.len(), 1);
        assert_eq!(suppressions.len(), 1);
        assert!(source_files.is_empty());
    }

    #[test]
    fn test_entries_returns_them_in_the_order_they_were_pushed() {
        // Given
        let mut diagnostics = Diagnostics::default();
        diagnostics.push(Diagnostic::without_span(DiagnosticCode::CsvNoData, "first"));
        diagnostics.push(Diagnostic::without_span(
            DiagnosticCode::CsvMalformedData,
            "second",
        ));

        // When / Then — document order is what a reader expects of a report
        assert_eq!(diagnostics.entries()[0].message, "first");
        assert_eq!(diagnostics.entries()[1].message, "second");
    }

    #[test]
    fn test_intern_source_file_assigns_ids_in_order() {
        // Given
        let mut diagnostics = Diagnostics::default();

        // When
        let first = diagnostics.intern_source_file("shared/params.rst");
        let second = diagnostics.intern_source_file("shared/returns.rst");

        // Then
        assert_eq!(first, rinx_ast::FileId::new(0));
        assert_eq!(second, rinx_ast::FileId::new(1));
    }

    #[test]
    fn test_intern_source_file_reuses_the_id_of_a_known_path() {
        // Given a fragment already included once
        let mut diagnostics = Diagnostics::default();
        let first = diagnostics.intern_source_file("shared/params.rst");

        // When it is included again
        let again = diagnostics.intern_source_file("shared/params.rst");

        // Then — one entry, so spans in it compare equal on their file
        assert_eq!(again, first);
        assert_eq!(diagnostics.source_files().len(), 1);
    }

    #[test]
    fn test_intern_source_file_is_as_fast_among_many_files() {
        // Given — a collector of some files, and one of 64 times as many
        let mut collectors = [100, 6400].map(|count| {
            let mut diagnostics = Diagnostics::default();
            for number in 0..count {
                diagnostics.intern_source_file(&format!("{number}.rst"));
            }
            (diagnostics, format!("{}.rst", count - 1))
        });
        let mut shortest = [std::time::Duration::MAX; 2];

        // When — the last file is asked for often in each, in turn, so that a load
        // on the machine meets both. There are more rounds while a load may be to
        // blame.
        for round in 0..50 {
            if round >= 3 && shortest[1] < shortest[0] * 16 {
                break;
            }
            for ((diagnostics, last), shortest) in collectors.iter_mut().zip(&mut shortest) {
                let start = std::time::Instant::now();
                for _ in 0..500 {
                    std::hint::black_box(diagnostics.intern_source_file(last));
                    std::hint::black_box(diagnostics.spend_include_budget(last, 0));
                }
                *shortest = start.elapsed().min(*shortest);
            }
        }

        // Then — a search in a sorted map takes about twice as long, and going
        // through all of them 64 times
        let [few, many] = shortest;
        assert!(many < few * 16, "{few:?} and {many:?}");
    }

    #[test]
    fn test_a_new_collector_has_included_nothing() {
        // Given / When
        let diagnostics = Diagnostics::default();

        // Then
        assert!(diagnostics.source_files().is_empty());
    }
}
