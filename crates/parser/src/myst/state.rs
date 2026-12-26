//! What a document's Markdown has defined and used up so far.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};

use rinx_ast::{Diagnostic, DiagnosticCode, Position, Span};
use rinx_markdown::{LinkDefinition, LinkDefinitions, LinkLabel, normalize_link};

use super::slugs::SlugNumbers;
use super::substitutions::Substitutions;
use crate::expansion_budget::ExpansionBudget;
use crate::parser_config::MystConfig;

/// What one cell added to a table counts for, in bytes: about what it takes
/// in the `.ast`.
const CELL_COST: usize = 64;

/// One document's state, which every text of it read as Markdown shares. It is
/// filled in through a shared reference, as
/// [`DocumentRoles`](crate::document_roles::DocumentRoles) is.
#[derive(Debug, Default)]
pub(crate) struct MarkdownState {
    definitions: RefCell<LinkDefinitions>,
    /// Where the destination of each of them stands. That of a definition left
    /// behind is replaced by the next one with its label.
    destinations: RefCell<BTreeMap<LinkLabel, Span>>,
    /// The labels entered in the text that is read apart, or in the page, each
    /// with the destination it replaced.
    entered: RefCell<Vec<(LinkLabel, Option<Span>)>>,
    links: RefCell<ExpansionBudget>,
    /// What a link through a definition costs, by its label: measured once, or
    /// each of many links would go through a long address again.
    link_costs: RefCell<BTreeMap<LinkLabel, usize>>,
    cells: RefCell<ExpansionBudget>,
    pub(super) substitutions: Substitutions,
    slugs: RefCell<SlugNumbers>,
    /// The language the last `{highlight}` names, as written.
    highlighted: RefCell<Option<String>>,
    /// How the page is read, if it has settings of its own.
    page_config: RefCell<Option<MystConfig>>,
    reports: RefCell<Vec<Diagnostic>>,
    /// What was reported so far, and where.
    reported: RefCell<HashSet<ReportKey>>,
}

/// What a place of a page knows of the Markdown above it.
#[derive(Debug)]
pub(crate) struct MarkdownAbove {
    /// The link definitions. Those of the page's own text are all in it, also
    /// the ones below the place, as they count in the whole text.
    definitions: LinkDefinitions,
    /// The language the last `{highlight}` names.
    highlighted: Option<String>,
}

/// What tells two reports apart: the code, the message, and the first and the
/// last place.
type ReportKey = (
    DiagnosticCode,
    String,
    [(u32, u32); 2],
    Option<rinx_ast::FileId>,
);

impl MarkdownState {
    /// Enters `definition`, whose destination stands at `destination`, or gives it
    /// back when its label is defined already.
    pub(super) fn enter(
        &self,
        definition: LinkDefinition,
        destination: Option<Span>,
    ) -> Option<LinkDefinition> {
        let label = definition.label.clone();
        let repeated = self.definitions.borrow_mut().enter(definition);
        if repeated.is_none() {
            let mut destinations = self.destinations.borrow_mut();
            let replaced = match destination {
                Some(place) => destinations.insert(label.clone(), place),
                None => destinations.remove(&label),
            };
            // A definition left behind may have had this label.
            self.link_costs.borrow_mut().remove(&label);
            self.entered.borrow_mut().push((label, replaced));
        }
        repeated
    }

    /// Where the destination of the definition of `label` stands.
    pub(super) fn destination_place(&self, label: &LinkLabel) -> Option<Span> {
        self.destinations.borrow().get(label).copied()
    }

    /// The link definitions as they stand. What is entered later is not in it.
    pub(super) fn definitions(&self) -> LinkDefinitions {
        self.definitions.borrow().clone()
    }

    /// Keeps `config`, which the settings of the page itself make of the library's.
    pub(super) fn set_page_config(&self, config: &MystConfig) {
        self.page_config.replace(Some(config.clone()));
    }

    /// How the page is read, if it has settings of its own.
    pub(crate) fn into_page_config(self) -> Option<MystConfig> {
        self.page_config.into_inner()
    }

    /// Counts a copy of what a link takes from `definition`, or returns `false`
    /// when that is more than a document may copy.
    pub(super) fn spend_on_link(&self, definition: &LinkDefinition) -> bool {
        let mut costs = self.link_costs.borrow_mut();
        let known = costs.get(&definition.label).copied();
        let cost = known.unwrap_or_else(|| {
            let cost = link_cost(definition);
            costs.insert(definition.label.clone(), cost);
            cost
        });
        self.links.borrow_mut().spend(cost)
    }

    /// Counts `length` bytes put in front of the path of a link, as
    /// [`Self::spend_on_link`] does.
    pub(super) fn spend_on_path(&self, length: usize) -> bool {
        self.links.borrow_mut().spend(length)
    }

    /// Has `read` read a text that is a document of its own as far as link
    /// definitions go: none of those above counts in it, and none of its own
    /// below it.
    pub(crate) fn with_own_definitions<T>(&self, read: impl FnOnce() -> T) -> T {
        let definitions = self.definitions.take();
        let destinations = self.destinations.take();
        let link_costs = self.link_costs.take();
        let entered = self.entered.take();
        let result = read();
        self.definitions.replace(definitions);
        self.destinations.replace(destinations);
        self.link_costs.replace(link_costs);
        self.entered.replace(entered);
        result
    }

    /// What a text that stands here knows of the page, to read it later by
    /// [`Self::apart`].
    pub(crate) fn above(&self) -> MarkdownAbove {
        MarkdownAbove {
            definitions: self.definitions(),
            highlighted: self.highlighted.borrow().clone(),
        }
    }

    /// Has `read` read a text that leaves nothing behind but its reports and
    /// what it counts against the limits of the document. Of the page it knows
    /// the link definitions and the language in `above`, but no heading.
    ///
    /// The time it takes does not depend on how much the page defines.
    pub(crate) fn apart<T>(&self, above: &MarkdownAbove, read: impl FnOnce() -> T) -> T {
        let own = LinkDefinitions::within(above.definitions.clone());
        let definitions = self.definitions.replace(own);
        let entered = self.entered.take();
        let slugs = self.slugs.take();
        let highlighted = self.highlighted.replace(above.highlighted.clone());
        let result = read();
        self.forget_entered();
        self.definitions.replace(definitions);
        self.entered.replace(entered);
        self.slugs.replace(slugs);
        self.highlighted.replace(highlighted);
        result
    }

    /// Undoes what [`Self::enter`] did beside entering the definitions.
    fn forget_entered(&self) {
        let mut destinations = self.destinations.borrow_mut();
        let mut link_costs = self.link_costs.borrow_mut();
        for (label, replaced) in self.entered.take().into_iter().rev() {
            link_costs.remove(&label);
            match replaced {
                Some(place) => destinations.insert(label, place),
                None => destinations.remove(&label),
            };
        }
    }

    /// Counts `cells` added to a table, or returns `false` when that is more
    /// than may be added to a document.
    pub(super) fn spend_on_cells(&self, cells: usize) -> bool {
        self.cells
            .borrow_mut()
            .spend(cells.saturating_mul(CELL_COST))
    }

    /// `slug`, that of the next heading, with a number if an earlier heading
    /// has the same.
    pub(super) fn number_slug(&self, slug: String) -> String {
        self.slugs.borrow_mut().number(slug)
    }

    /// Takes `language` for that of the code below that names none.
    pub(crate) fn highlight(&self, language: &str) {
        self.highlighted.replace(Some(language.to_string()));
    }

    /// The language of code that names none: that of the last `{highlight}`, or
    /// what Sphinx calls the one of a project that sets none.
    pub(crate) fn highlighted(&self) -> String {
        let highlighted = self.highlighted.borrow();
        highlighted.as_deref().unwrap_or("default").to_string()
    }

    /// Records a problem found in inline text, which is read where no
    /// diagnostic can be reported.
    ///
    /// A text may be read twice, by an interpreter that shows it in two places,
    /// and then has its problems twice: only the first is kept.
    pub(super) fn report(&self, diagnostic: Diagnostic) {
        let key = diagnostic.span.map(|span| {
            let place = |at: Position| (at.line, at.column);
            (
                diagnostic.code,
                diagnostic.message.clone(),
                [place(span.start), place(span.end)],
                span.file,
            )
        });
        if key.is_none_or(|key| self.reported.borrow_mut().insert(key)) {
            self.reports.borrow_mut().push(diagnostic);
        }
    }

    /// The problems recorded since they were last taken. The lowering takes
    /// them after each block, so that those of a text a directive's interpreter
    /// read come with that directive.
    pub(super) fn take_reports(&self) -> Vec<Diagnostic> {
        self.reports.take()
    }
}

/// What a link through `definition` takes in the `.ast`: its address, encoded,
/// and its title, both as JSON strings.
///
/// An image keeps the path of a file unencoded and may take less.
fn link_cost(definition: &LinkDefinition) -> usize {
    let title = definition.title.as_ref();
    json_length(&normalize_link(&definition.destination))
        + title.map_or(0, |title| json_length(&title.text))
}

/// How many bytes `text` takes within a JSON string.
fn json_length(text: &str) -> usize {
    text.bytes()
        .map(|byte| match byte {
            b'"' | b'\\' | b'\n' | b'\r' | b'\t' | 0x08 | 0x0c => 2,
            0..0x20 => 6,
            _ => 1,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::DiagnosticCode;
    use rinx_markdown::Options;

    fn definition(text: &str) -> LinkDefinition {
        rinx_markdown::parse(text, &Options::myst(1))
            .definitions
            .remove(0)
    }

    #[test]
    fn test_definitions_do_not_change_once_taken() {
        // Given
        let state = MarkdownState::default();
        assert_eq!(state.enter(definition("[a]: /1\n"), None), None);
        let taken = state.definitions();

        // When
        let entered = state.enter(definition("[b]: /2\n"), None);
        let refused = state.enter(definition("[A]: /3\n"), None);

        // Then
        assert_eq!(entered, None);
        assert_eq!(
            refused.map(|found| found.destination).as_deref(),
            Some("/3")
        );
        let b = LinkLabel::new("b").expect("a label");
        assert!(taken.get(&b).is_none());
        assert!(state.definitions().get(&b).is_some());
    }

    #[test]
    fn test_with_own_definitions_keeps_those_of_two_texts_apart() {
        // Given
        let state = MarkdownState::default();
        let _ = state.enter(definition("[a]: /1\n"), None);
        assert!(state.spend_on_link(&definition("[a]: /1\n")));
        let a = LinkLabel::new("a").expect("a label");

        // When
        let (before, refused) = state.with_own_definitions(|| {
            let before = state.definitions().get(&a).is_some();
            let refused = state.enter(definition("[a]: /2\n"), None);
            assert!(state.spend_on_link(&definition("[a]: /longer\n")));
            assert_eq!(state.link_costs.borrow()[&a], "/longer".len());
            (before, refused)
        });

        // Then
        assert_eq!((before, refused), (false, None));
        let after = state.definitions();
        assert_eq!(after.get(&a).expect("the first").destination, "/1");
        assert_eq!(state.link_costs.borrow()[&a], "/1".len());
    }

    #[test]
    fn test_apart_leaves_nothing_behind() {
        // Given
        let state = MarkdownState::default();
        state.highlight("c");
        let above = state.above();
        state.highlight("python");
        state.number_slug("a".to_string());

        // When
        let (language, slug) = state.apart(&above, || {
            let language = state.highlighted();
            state.highlight("rust");
            let _ = state.enter(definition("[a]: /1\n"), None);
            state.number_slug("b".to_string());
            (language, state.number_slug("a".to_string()))
        });

        // Then
        assert_eq!((language.as_str(), slug.as_str()), ("c", "a"));
        assert_eq!(state.highlighted(), "python");
        assert!(state.definitions().is_empty());
        assert_eq!(state.number_slug("a".to_string()), "a-1");
        assert_eq!(state.number_slug("b".to_string()), "b");
    }

    #[test]
    fn test_apart_knows_the_definitions_above_and_restores_what_they_have() {
        // Given
        let state = MarkdownState::default();
        let place = |line| Span::new(Position::new(line, 1), Position::new(line, 2));
        let label = |text| LinkLabel::new(text).expect("a label");
        let _ = state.enter(definition("[a]: /1\n"), Some(place(1)));
        let above = state.above();
        let _ = state.enter(definition("[b]: /2\n"), Some(place(2)));
        assert!(state.spend_on_link(&definition("[b]: /2\n")));

        // When
        let entered = state.apart(&above, || {
            let known = state.enter(definition("[a]: /3\n"), None);
            let new = state.enter(definition("[b]: /longer\n"), Some(place(3)));
            assert!(state.spend_on_link(&definition("[b]: /longer\n")));
            assert_eq!(state.link_costs.borrow()[&label("b")], "/longer".len());
            assert_eq!(state.destination_place(&label("b")), Some(place(3)));
            assert_eq!(state.destination_place(&label("a")), Some(place(1)));
            state.with_own_definitions(|| state.enter(definition("[a]: /4\n"), None));
            (known.is_some(), new.is_some())
        });

        // Then
        assert_eq!(entered, (true, false));
        assert_eq!(state.destination_place(&label("a")), Some(place(1)));
        assert_eq!(state.destination_place(&label("b")), Some(place(2)));
        assert!(!state.link_costs.borrow().contains_key(&label("b")));
        let b = state.definitions().get(&label("b")).expect("a definition");
        assert_eq!(b.destination, "/2");
    }

    #[test]
    fn test_the_language_is_that_of_the_last_highlight() {
        // Given
        let state = MarkdownState::default();
        let before = state.highlighted();

        // When
        state.highlight("c");
        state.highlight("Python");

        // Then
        assert_eq!(
            (before.as_str(), state.highlighted().as_str()),
            ("default", "Python")
        );
    }

    #[test]
    fn test_paths_and_links_share_a_budget() {
        // Given
        let state = MarkdownState::default();

        // When / Then
        assert!(state.spend_on_path(16 * 1024 * 1024));
        assert!(!state.spend_on_link(&definition("[b]: /\n")));
    }

    #[test]
    fn test_links_and_cells_have_a_budget_each() {
        // Given
        let state = MarkdownState::default();

        // When / Then
        let megabyte = definition(&format!("[a]: /{}\n", "x".repeat(1024 * 1024 - 1)));
        assert!((0..16).all(|_| state.spend_on_link(&megabyte)));
        assert!(!state.spend_on_link(&definition("[b]: /\n")));
        assert!(state.spend_on_cells(16 * 1024 * 1024 / CELL_COST));
        assert!(!state.spend_on_cells(1));
        assert!(!MarkdownState::default().spend_on_cells(usize::MAX));
    }

    #[test]
    fn test_a_link_costs_what_the_ast_holds() {
        // Given
        let plain = definition("[a]: /ä \"q \\\" \u{1}\"\n");

        // When / Then
        let title = plain.title.as_ref().map(|title| title.text.as_str());
        assert_eq!(title, Some("q \" \u{1}"));
        assert_eq!(link_cost(&plain), "/%C3%A4".len() + r#"q \" \u0001"#.len());
        assert_eq!(link_cost(&definition("[a]: /\n")), 1);
    }

    #[test]
    fn test_json_length_is_that_of_serde_json() {
        // Given
        let text: String = (0..0x100).filter_map(char::from_u32).collect();

        // When
        let json = serde_json::to_string(&text).expect("a string serializes");

        // Then
        assert_eq!(json_length(&text), json.len() - 2);
    }

    #[test]
    fn test_a_problem_at_one_place_is_reported_once() {
        // Given
        let state = MarkdownState::default();
        let at = |line| {
            let place = |column| Position { line, column };
            Diagnostic::at(
                DiagnosticCode::InlineDepthExceeded,
                "x",
                Some(rinx_ast::Span {
                    start: place(1),
                    end: place(2),
                    file: None,
                }),
            )
        };

        // When
        state.report(at(1));
        state.report(at(1));
        let first = state.take_reports();
        state.report(at(1));
        state.report(at(2));

        // Then
        assert_eq!(first, [at(1)]);
        assert_eq!(state.take_reports(), [at(2)]);
    }

    #[test]
    fn test_take_reports_leaves_none_behind() {
        // Given
        let state = MarkdownState::default();
        state.report(Diagnostic::at(
            DiagnosticCode::InlineDepthExceeded,
            "x",
            None,
        ));

        // When
        let taken = state.take_reports();

        // Then
        assert_eq!(taken.len(), 1);
        assert!(state.take_reports().is_empty());
    }
}
