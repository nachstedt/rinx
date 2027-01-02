//! A glossary term, equation label, domain object or entity id one document
//! defines more than once.
//!
//! As a name two documents claim, such a name defines nothing
//! (`docs/decisions/039-duplicate-definitions.md`): the analysis takes it out
//! of its family's map and records it as contested, with its document the one
//! claimant, so a reference to it is `link.ambiguous-target` and the fold
//! treats it exactly as a cross-document clash. Which names those are is
//! read off [`DefinitionSpans`], where the indexing walk records every
//! definition under the key the index names it by — after scope
//! qualification and `:no-index:` — so the analysis contests, and the parse
//! warns about, exactly the same names. Explicit targets (labels, `:name:`)
//! are `rinx_ast::duplicate_explicit_targets`' concern, not this module's.

use rinx_ast::{
    Diagnostic, DiagnosticCode, Document, ObjectType, Position, PyObjectType, SourceMap, Span,
    TargetName, where_defined,
};
use rinx_index::{DefinedNames, DefinitionKey, ProjectIndex};

use super::definition_spans::Placement;
use super::document_index::analyze_with_definitions;

/// Takes each of `duplicates` — keys `doc_path` defines more than once — out
/// of `index`'s family map and records it as contested by `doc_path` alone.
/// An entity's id leaves the `:ref:` namespace with it, as a contested
/// entity's does in [`ProjectIndex::merge`].
pub(crate) fn contest_duplicates(
    duplicates: &[(DefinitionKey, Vec<Placement>)],
    doc_path: &str,
    index: &mut ProjectIndex,
    names: &mut DefinedNames,
) {
    let claimant = || std::iter::once(doc_path.to_string());
    for (key, _) in duplicates {
        let contested = &mut names.ambiguous_definitions;
        match key {
            DefinitionKey::Term(term) => {
                if let Some(location) = names.glossary_terms.remove(term) {
                    contested
                        .glossary_terms
                        .entry(term.clone())
                        .or_default()
                        .insert(location.doc_path, location.anchor);
                }
            }
            DefinitionKey::Equation(label) => {
                names.equations.remove(label);
                contested
                    .equations
                    .entry(label.clone())
                    .or_default()
                    .extend(claimant());
            }
            DefinitionKey::Object(object_type, name) => {
                if let Some(by_type) = names.domain_objects.get_mut(name) {
                    by_type.remove(object_type);
                    if by_type.is_empty() {
                        names.domain_objects.remove(name);
                    }
                }
                if *object_type == ObjectType::Py(PyObjectType::Module) {
                    names.modules.remove(name);
                }
                contested
                    .domain_objects
                    .entry(name.clone())
                    .or_default()
                    .entry(*object_type)
                    .or_default()
                    .extend(claimant());
            }
            DefinitionKey::Entity(id) => {
                index.entities.remove(id);
                index
                    .contested_entities
                    .entry(id.clone())
                    .or_default()
                    .extend(claimant());
                let target = TargetName::new(id.as_str());
                names.targets.remove(&target);
                names.target_titles.remove(&target);
                names.target_anchors.remove(&target);
                names.numref_targets.remove(&target);
                contested
                    .targets
                    .entry(target)
                    .or_default()
                    .extend(claimant());
            }
            // Recorded once per name: an explicit target defined twice is
            // found by `duplicate_explicit_targets`, and every section has
            // an id of its own.
            DefinitionKey::Label(_) | DefinitionKey::Section(_) => {}
        }
    }
}

/// One warning on every definition but the first of each glossary term,
/// equation label, domain object and entity id `doc` defines more than once,
/// at that definition, saying where the first one stands. `source_map` is
/// the map of the parse that produced `doc`, which places each definition.
///
/// Called where a document is parsed — by `rinx parse` and by the language
/// server alike — since only that process holds the source map; the index
/// phase, which reads `doc` back from a `.ast`, contests the same names
/// without warning a second time.
#[must_use]
pub fn report_duplicate_definitions(doc: &Document, source_map: &SourceMap) -> Vec<Diagnostic> {
    let (_, spans) = analyze_with_definitions(doc, Some(source_map));
    let mut diagnostics: Vec<Diagnostic> = spans
        .duplicates()
        .iter()
        .flat_map(|(key, placements)| duplicate_warnings(key, placements, &doc.source_files))
        .collect();
    diagnostics.sort_by_key(|diagnostic| {
        diagnostic
            .span
            .map(|span| (span.file.map(rinx_ast::FileId::index), span.start))
    });
    diagnostics
}

/// The warnings on every definition of `key` but the first of `placements`,
/// none for a key [`contest_duplicates`] leaves alone.
fn duplicate_warnings(
    key: &DefinitionKey,
    placements: &[Placement],
    source_files: &[String],
) -> Vec<Diagnostic> {
    let Some((first, later)) = placements.split_first() else {
        return Vec::new();
    };
    later
        .iter()
        .filter_map(|placement| {
            let at = placement.name.or(placement.span.map(first_line));
            let place = where_defined(first.name.or(first.span), at, source_files);
            let (code, message) = match key {
                DefinitionKey::Term(term) => (
                    DiagnosticCode::GlossaryDuplicateTerm,
                    format!(
                        "Glossary term '{}' is already defined{place}, so a reference to it reaches neither; keep one definition.",
                        term.as_str()
                    ),
                ),
                DefinitionKey::Equation(label) => (
                    DiagnosticCode::MathDuplicateLabel,
                    format!(
                        "Equation label '{}' is already used{place}, so neither equation can be referenced.",
                        label.as_str()
                    ),
                ),
                DefinitionKey::Object(object_type, name) => (
                    DiagnosticCode::ObjectDuplicateDescription,
                    format!(
                        "{}:{} '{}' is already described{place}, so neither description is a target; mark all but one with :no-index:.",
                        object_type.domain().as_str(),
                        object_type.as_str(),
                        name.as_str()
                    ),
                ),
                DefinitionKey::Entity(id) => (
                    DiagnosticCode::EntityDuplicateId,
                    format!(
                        "Entity id '{}' is already declared{place}, so neither entity is indexed.",
                        id.as_str()
                    ),
                ),
                DefinitionKey::Label(_) | DefinitionKey::Section(_) => return None,
            };
            Some(Diagnostic::at(code, message, at))
        })
        .collect()
}

/// The first line of `span`, through to the start of the next: where a
/// warning about a whole directive — a domain object, whose name the parse
/// does not place — is shown, rather than over every line of its body.
fn first_line(span: Span) -> Span {
    if span.end.line <= span.start.line {
        return span;
    }
    Span::new(span.start, Position::line_start(span.start.line + 1)).with_file(span.file)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;
    use rinx_ast::{EntityId, ObjectName, TermName};
    use rinx_index::{EntityRecord, EquationLocation, TermLocation};

    /// The `(line, code, message)` of every warning
    /// [`report_duplicate_definitions`] gives `source`, parsed as `page.rst`.
    fn reported(source: &str) -> Vec<(u32, String, String)> {
        let parsed = rinx_parser::parse("page.rst", source, &rinx_parser::ParseCtx::default());
        report_duplicate_definitions(&parsed.document, &parsed.source_map)
            .into_iter()
            .map(|diagnostic| {
                (
                    diagnostic.span.map_or(0, |span| span.start.line),
                    diagnostic.code.as_str().to_string(),
                    diagnostic.message,
                )
            })
            .collect()
    }

    fn twice() -> Vec<Placement> {
        vec![
            Placement {
                span: None,
                name: None,
            };
            2
        ]
    }

    fn page_alone() -> BTreeSet<String> {
        BTreeSet::from(["page.rst".to_string()])
    }

    #[test]
    fn test_report_warns_a_glossary_term_at_its_later_definition() {
        // When
        let warnings = reported(".. glossary::\n\n   foo\n      First.\n\n   foo\n      Second.\n");

        // Then
        assert_eq!(
            warnings,
            [(
                6,
                "glossary.duplicate-term".to_string(),
                "Glossary term 'foo' is already defined on line 3, so a reference to it reaches neither; keep one definition."
                    .to_string()
            )]
        );
    }

    #[test]
    fn test_report_warns_an_equation_label_at_the_later_label() {
        // When
        let warnings = reported(
            ".. math::\n   :label: eq1\n\n   a = b\n\n.. math::\n   :label: eq1\n\n   c = d\n",
        );

        // Then
        assert_eq!(
            warnings,
            [(
                7,
                "math.duplicate-label".to_string(),
                "Equation label 'eq1' is already used on line 2, so neither equation can be referenced."
                    .to_string()
            )]
        );
    }

    #[test]
    fn test_report_warns_a_domain_object_at_the_later_description() {
        // When
        let warnings =
            reported(".. py:function:: f()\n\n   One.\n\n.. py:function:: f()\n\n   Two.\n");

        // Then
        assert_eq!(
            warnings,
            [(
                5,
                "object.duplicate-description".to_string(),
                "py:function 'f' is already described on line 1, so neither description is a target; mark all but one with :no-index:."
                    .to_string()
            )]
        );
    }

    #[test]
    fn test_report_warns_every_later_definition_of_a_term_written_thrice() {
        // When
        let warnings = reported(
            ".. glossary::\n\n   foo\n      One.\n\n   foo\n      Two.\n\n   foo\n      Three.\n",
        );

        // Then
        let lines: Vec<u32> = warnings.iter().map(|(line, _, _)| *line).collect();
        assert_eq!(lines, [6, 9]);
    }

    #[test]
    fn test_report_warns_nothing_for_a_description_marked_no_index() {
        // When / Then
        assert!(
            reported(".. py:function:: f()\n\n.. py:function:: f()\n   :no-index:\n").is_empty()
        );
    }

    #[test]
    fn test_duplicate_warnings_leaves_labels_and_sections_alone() {
        // When / Then
        let label = DefinitionKey::Label(TargetName::new("intro"));
        assert!(duplicate_warnings(&label, &twice(), &[]).is_empty());
    }

    #[test]
    fn test_duplicate_warnings_names_an_entity_id() {
        // Given
        let key = DefinitionKey::Entity(EntityId::new("REQ_001").unwrap());

        // When
        let warnings = duplicate_warnings(&key, &twice(), &[]);

        // Then
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].code, DiagnosticCode::EntityDuplicateId);
        assert_eq!(
            warnings[0].message,
            "Entity id 'REQ_001' is already declared, so neither entity is indexed."
        );
    }

    #[test]
    fn test_first_line_narrows_a_span_to_its_first_line() {
        // Given
        let directive = Span::new(Position::new(5, 1), Position::new(9, 4));
        let line = Span::new(Position::new(3, 1), Position::new(3, 12));

        // When / Then
        assert_eq!(
            first_line(directive),
            Span::new(Position::new(5, 1), Position::line_start(6))
        );
        assert_eq!(first_line(line), line);
    }

    #[test]
    fn test_contest_duplicates_takes_each_family_out_of_its_map() {
        // Given
        let term = TermName::new("foo");
        let label = TargetName::new("eq1");
        let name = ObjectName::new("pkg");
        let module = ObjectType::Py(PyObjectType::Module);
        let mut index = ProjectIndex::default();
        let mut names = DefinedNames::default();
        names
            .glossary_terms
            .insert(term.clone(), TermLocation::new("page.rst", "term-foo"));
        names.equations.insert(
            label.clone(),
            EquationLocation::new("page.rst", 1, "equation-eq1"),
        );
        names.insert_domain_object(module, "pkg", "page.rst");
        let duplicates = [
            (DefinitionKey::Term(term.clone()), twice()),
            (DefinitionKey::Equation(label.clone()), twice()),
            (DefinitionKey::Object(module, name.clone()), twice()),
        ];

        // When
        contest_duplicates(&duplicates, "page.rst", &mut index, &mut names);

        // Then
        assert!(names.glossary_terms.is_empty());
        assert!(names.equations.is_empty());
        assert!(names.domain_objects.is_empty());
        let contested = &names.ambiguous_definitions;
        assert_eq!(
            contested.glossary_terms[&term],
            BTreeMap::from([("page.rst".to_string(), "term-foo".to_string())])
        );
        assert_eq!(contested.equations.get(&label), Some(&page_alone()));
        assert_eq!(contested.domain_object(&name, module), Some(&page_alone()));
    }

    #[test]
    fn test_contest_duplicates_takes_an_entity_out_of_the_ref_namespace_too() {
        // Given
        let id = EntityId::new("REQ_001").unwrap();
        let target = TargetName::new("REQ_001");
        let mut index = ProjectIndex::default();
        let mut names = DefinedNames::default();
        index.entities.insert(
            id.clone(),
            EntityRecord {
                type_name: "req".to_string(),
                doc_path: "page.rst".to_string(),
                title: None,
                attributes: std::collections::BTreeMap::new(),
                outgoing: std::collections::BTreeMap::new(),
                uml: std::collections::BTreeMap::new(),
                relation_spans: std::collections::BTreeMap::new(),
            },
        );
        names.targets.insert(target.clone(), "page.rst".to_string());
        names
            .target_anchors
            .insert(target.clone(), "entity-REQ_001".to_string());

        // When
        contest_duplicates(
            &[(DefinitionKey::Entity(id.clone()), twice())],
            "page.rst",
            &mut index,
            &mut names,
        );

        // Then
        assert!(index.entities.is_empty());
        assert!(names.targets.is_empty());
        assert!(names.target_anchors.is_empty());
        let contested = &names.ambiguous_definitions;
        assert_eq!(index.contested_entities.get(&id), Some(&page_alone()));
        assert_eq!(contested.targets.get(&target), Some(&page_alone()));
    }

    #[test]
    fn test_contest_duplicates_leaves_a_label_to_the_explicit_targets() {
        // Given
        let label = TargetName::new("intro");
        let mut index = ProjectIndex::default();
        let mut names = DefinedNames::default();
        names.targets.insert(label.clone(), "page.rst".to_string());

        // When
        contest_duplicates(
            &[(DefinitionKey::Label(label.clone()), twice())],
            "page.rst",
            &mut index,
            &mut names,
        );

        // Then
        assert!(names.targets.contains_key(&label));
        assert!(names.ambiguous_definitions.is_empty());
    }
}
