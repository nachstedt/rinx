//! Reporting the definitions several documents claim.
//!
//! [`ProjectIndex::merge`] leaves such a definition out of the index rather
//! than let one claimant win, and records every claimant in
//! [`rinx_index::AmbiguousDefinitions`]. This phase turns that record into
//! warnings: one on *every* claiming document, each naming the others, so the
//! report reads the same whichever order the documents were read in — and an
//! author looking at any of the pages learns where the clash is.

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{Diagnostic, DiagnosticCode, TargetName};
use rinx_index::{ContestedLabel, LABEL_TYPE, ProjectIndex};

use super::DocumentDiagnostics;

/// One warning per document claiming each contested definition in `index`,
/// grouped by document.
pub(super) fn collect_duplicate_definition_diagnostics(
    index: &ProjectIndex,
) -> Vec<DocumentDiagnostics> {
    let mut by_document: BTreeMap<String, Vec<Diagnostic>> = BTreeMap::new();
    // A name only its own document claims is one that document defines
    // twice: its parse reported each later definition where it stands.
    let mut report =
        |claimants: &BTreeSet<&str>, code: DiagnosticCode, message: &dyn Fn(&str) -> String| {
            if claimants.len() < 2 {
                return;
            }
            for document in claimants {
                let others: Vec<&str> = claimants
                    .iter()
                    .copied()
                    .filter(|other| other != document)
                    .collect();
                by_document
                    .entry((*document).to_string())
                    .or_default()
                    .push(Diagnostic::at(code, message(&quote_all(&others)), None).naming(others));
            }
        };

    // An entity is a `:ref:` target too, so a contested id contests its
    // target as well; it is reported once, as the entity it is.
    let entity_targets: BTreeSet<TargetName> = index
        .contested_entities
        .keys()
        .map(|id| TargetName::new(id.as_str()))
        .collect();
    for contested in index.contested_labels() {
        if entity_targets.contains(contested.name) {
            continue;
        }
        let code = DiagnosticCode::TargetDuplicateName;
        report(&contested.documents, code, &|others| {
            duplicate_label(&contested, others)
        });
    }
    for (_, names) in index.names_by_namespace() {
        let contested = &names.ambiguous_definitions;
        for (term, claimants) in &contested.glossary_terms {
            report(
                &claimants.keys().map(String::as_str).collect(),
                DiagnosticCode::GlossaryDuplicateTerm,
                &|others| {
                    format!(
                        "Glossary term '{}' is also defined in {others}, so a reference to it reaches neither; keep one definition.",
                        term.as_str()
                    )
                },
            );
        }
        for (name, by_type) in &contested.domain_objects {
            for (object_type, claimants) in by_type {
                report(
                    &borrowed(claimants),
                    DiagnosticCode::ObjectDuplicateDescription,
                    &|others| {
                        format!(
                            "{}:{} '{}' is also described in {others}, so neither description is a target; mark all but one with :no-index:.",
                            object_type.domain().as_str(),
                            object_type.as_str(),
                            name.as_str()
                        )
                    },
                );
            }
        }
        for (label, claimants) in &contested.equations {
            report(
                &borrowed(claimants),
                DiagnosticCode::MathDuplicateLabel,
                &|others| {
                    format!(
                        "Equation label '{}' is also used in {others}, so neither equation can be referenced.",
                        label.as_str()
                    )
                },
            );
        }
    }
    for (id, claimants) in &index.contested_entities {
        report(
            &borrowed(claimants),
            DiagnosticCode::EntityDuplicateId,
            &|others| {
                format!(
                    "Entity id '{}' is also declared in {others}, so neither entity is indexed.",
                    id.as_str()
                )
            },
        );
    }

    by_document
        .into_iter()
        .map(|(source_path, diagnostics)| DocumentDiagnostics {
            source_path,
            diagnostics,
        })
        .collect()
}

/// What is said of `contested` in one of its documents, `others` being the rest.
fn duplicate_label(contested: &ContestedLabel<'_>, others: &str) -> String {
    let name = contested.name.as_str();
    if contested.is_across_namespaces {
        format!(
            "Target '{name}' is also defined in {others}, and unprefixed_types lists \
             '{LABEL_TYPE}', so it links to neither without a prefix; rename one of them, \
             or write the prefix and do not list the type."
        )
    } else {
        format!(
            "Target '{name}' is also defined in {others}, so it links to neither; rename one of them."
        )
    }
}

fn borrowed(documents: &BTreeSet<String>) -> BTreeSet<&str> {
    documents.iter().map(String::as_str).collect()
}

/// `documents`, each quoted, joined into a phrase: `'a.rst'`,
/// `'a.rst' and 'b.rst'`, `'a.rst', 'b.rst' and 'c.rst'`.
fn quote_all(documents: &[&str]) -> String {
    let quoted: Vec<String> = documents
        .iter()
        .map(|document| format!("'{document}'"))
        .collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::names_mut;
    use rinx_ast::{EntityId, Namespace, ObjectName, ObjectType, PyObjectType, TermName};
    use rinx_entity::EntitySchema;
    use rinx_index::{UnprefixedEntry, UnprefixedTypes};

    fn claimants(documents: &[&str]) -> BTreeSet<String> {
        documents.iter().map(ToString::to_string).collect()
    }

    /// `documents`, each claiming a glossary term.
    fn term_claimants(documents: &[&str]) -> BTreeMap<String, String> {
        documents
            .iter()
            .map(|document| ((*document).to_string(), "term-x".to_string()))
            .collect()
    }

    /// An index of `documents`, each with its namespace, that define the label
    /// `install`, where `unprefixed` lists types.
    fn index_of_namespaces(documents: &[(&str, &str)], unprefixed: &[&str]) -> ProjectIndex {
        let mut analyses = BTreeMap::new();
        for (path, namespace) in documents {
            let label = rinx_ast::Node::Target {
                name: TargetName::new("install").into(),
                destination: None,
                block: None,
            };
            let mut document = rinx_ast::Document::new((*path).to_string(), vec![label]);
            document.namespace = Namespace::try_from((*namespace).to_string()).unwrap();
            let of_document = crate::DocumentAnalysis::of(&document, None);
            analyses.insert((*path).to_string(), of_document);
        }
        let entry = |raw: &&str| UnprefixedEntry::try_from((*raw).to_string()).unwrap();
        let listed: Vec<_> = unprefixed.iter().map(entry).collect();
        let schema = EntitySchema::empty();
        let types = UnprefixedTypes::listed(&listed, &schema, &[]).unwrap();
        let settings = crate::IndexSettings {
            unprefixed_types: Some(&types),
            ..crate::IndexSettings::new("a.rst")
        };
        crate::build_project_index_from_analyses(&analyses, &settings, &schema).index
    }

    #[test]
    fn test_a_label_of_two_namespaces_is_reported_only_if_labels_are_listed() {
        for (documents, unprefixed, expected) in [
            (&[("a.rst", "a"), ("b.rst", "b")][..], &["py"][..], &[][..]),
            (
                &[("a.rst", "a"), ("b.rst", "b"), ("c.rst", "b")],
                &["py"],
                &[("b.rst", "'c.rst', so it"), ("c.rst", "'b.rst', so it")],
            ),
            (
                &[("a.rst", "a"), ("b.rst", "b")],
                &["std:label"],
                &[
                    ("a.rst", "'b.rst', and unprefixed_types lists 'std:label'"),
                    ("b.rst", "'a.rst', and unprefixed_types lists 'std:label'"),
                ],
            ),
            (
                &[("a.rst", "a"), ("b.rst", "b"), ("c.rst", "b")],
                &["std"],
                &[
                    ("a.rst", "'b.rst' and 'c.rst', and"),
                    ("b.rst", "'a.rst' and 'c.rst', and"),
                    ("c.rst", "'a.rst' and 'b.rst', and"),
                ],
            ),
        ] {
            // Given
            let index = index_of_namespaces(documents, unprefixed);

            // When
            let reported = flat(&collect_duplicate_definition_diagnostics(&index));

            // Then
            assert_eq!(reported.len(), expected.len(), "{reported:?}");
            for ((document, code, message), (at, others)) in reported.iter().zip(expected) {
                assert_eq!(
                    (document.as_str(), code.as_str()),
                    (*at, "target.duplicate-name")
                );
                assert!(message.contains(others), "{message}");
            }
        }
    }

    /// The `(document, code, message)` of every diagnostic, in order.
    fn flat(reported: &[DocumentDiagnostics]) -> Vec<(String, String, String)> {
        reported
            .iter()
            .flat_map(|group| {
                group.diagnostics.iter().map(|diagnostic| {
                    (
                        group.source_path.clone(),
                        diagnostic.code.as_str().to_string(),
                        diagnostic.message.clone(),
                    )
                })
            })
            .collect()
    }

    #[test]
    fn test_collect_reports_a_contested_label_on_every_claimant() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .ambiguous_definitions
            .targets
            .insert(TargetName::new("setup"), claimants(&["a.rst", "b.rst"]));

        // When
        let reported = collect_duplicate_definition_diagnostics(&index);

        // Then — each page names the other, so neither is singled out.
        assert_eq!(
            flat(&reported),
            [
                (
                    "a.rst".to_string(),
                    "target.duplicate-name".to_string(),
                    "Target 'setup' is also defined in 'b.rst', so it links to neither; rename one of them.".to_string()
                ),
                (
                    "b.rst".to_string(),
                    "target.duplicate-name".to_string(),
                    "Target 'setup' is also defined in 'a.rst', so it links to neither; rename one of them.".to_string()
                ),
            ]
        );
    }

    #[test]
    fn test_collect_leaves_a_label_only_its_own_document_claims_to_the_parse() {
        // Given — a label one document defines twice, which its parse
        // reported where each definition stands.
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .ambiguous_definitions
            .targets
            .insert(TargetName::new("setup"), claimants(&["a.rst"]));

        // When
        let reported = collect_duplicate_definition_diagnostics(&index);

        // Then
        assert!(reported.is_empty());
    }

    #[test]
    fn test_collect_leaves_every_family_only_its_own_document_claims_to_the_parse() {
        // Given — a term, an object, an equation label and an entity id one
        // document defines twice, each reported where it was parsed.
        let mut index = ProjectIndex::default();
        let contested = &mut names_mut(&mut index).ambiguous_definitions;
        contested
            .glossary_terms
            .insert(TermName::new("bytecode"), term_claimants(&["a.rst"]));
        contested
            .domain_objects
            .entry(ObjectName::new("f"))
            .or_default()
            .insert(
                ObjectType::Py(PyObjectType::Function),
                claimants(&["a.rst"]),
            );
        contested
            .equations
            .insert(TargetName::new("euler"), claimants(&["a.rst"]));
        index.contested_entities.insert(
            EntityId::new("REQ_1").expect("valid id"),
            claimants(&["a.rst"]),
        );

        // When
        let reported = collect_duplicate_definition_diagnostics(&index);

        // Then
        assert!(reported.is_empty(), "{reported:?}");
    }

    #[test]
    fn test_collect_advises_no_index_for_a_contested_domain_object() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .ambiguous_definitions
            .domain_objects
            .entry(ObjectName::new("bytearray"))
            .or_default()
            .insert(
                ObjectType::Py(PyObjectType::Class),
                claimants(&["a.rst", "b.rst"]),
            );

        // When
        let reported = flat(&collect_duplicate_definition_diagnostics(&index));

        // Then
        assert_eq!(reported.len(), 2);
        assert_eq!(reported[0].1, "object.duplicate-description");
        assert_eq!(
            reported[0].2,
            "py:class 'bytearray' is also described in 'b.rst', so neither description is a target; mark all but one with :no-index:."
        );
    }

    #[test]
    fn test_collect_reports_a_contested_entity_once_rather_than_also_as_a_target() {
        // Given — an entity id contests its `:ref:` target too.
        let mut index = ProjectIndex::default();
        let id = EntityId::new("REQ_1").expect("valid id");
        index
            .contested_entities
            .insert(id, claimants(&["a.rst", "b.rst"]));
        names_mut(&mut index)
            .ambiguous_definitions
            .targets
            .insert(TargetName::new("REQ_1"), claimants(&["a.rst", "b.rst"]));

        // When
        let reported = flat(&collect_duplicate_definition_diagnostics(&index));

        // Then
        let codes: BTreeSet<&str> = reported.iter().map(|(_, code, _)| code.as_str()).collect();
        assert_eq!(codes, BTreeSet::from(["entity.duplicate-id"]));
        assert_eq!(reported.len(), 2);
    }

    #[test]
    fn test_collect_reports_glossary_terms_and_equations_under_their_own_codes() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .ambiguous_definitions
            .glossary_terms
            .insert(
                TermName::new("bytecode"),
                term_claimants(&["a.rst", "b.rst"]),
            );
        names_mut(&mut index)
            .ambiguous_definitions
            .equations
            .insert(TargetName::new("euler"), claimants(&["a.rst", "b.rst"]));

        // When
        let reported = flat(&collect_duplicate_definition_diagnostics(&index));

        // Then
        let codes: BTreeSet<&str> = reported.iter().map(|(_, code, _)| code.as_str()).collect();
        assert_eq!(
            codes,
            BTreeSet::from(["glossary.duplicate-term", "math.duplicate-label"])
        );
    }

    #[test]
    fn test_quote_all_joins_one_two_and_three_documents() {
        // Given
        for (documents, expected) in [
            (&["a.rst"][..], "'a.rst'"),
            (&["a.rst", "b.rst"], "'a.rst' and 'b.rst'"),
            (&["a.rst", "b.rst", "c.rst"], "'a.rst', 'b.rst' and 'c.rst'"),
        ] {
            // When / Then
            assert_eq!(quote_all(documents), expected);
        }
    }
}
