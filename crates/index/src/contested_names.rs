//! The names that a reference without a prefix cannot tell apart, which every
//! document that defines one is told (`docs/decisions/039-duplicate-definitions.md`).

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{ObjectName, ObjectType, TargetName, TermName};

use crate::{DefinedNames, LABEL_TYPE, ProjectIndex, TERM_TYPE};

/// A name that a reference cannot use without a prefix, or at all, since it is
/// defined more than once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContestedName<'a, K> {
    pub name: K,
    /// The documents that define it.
    pub documents: BTreeSet<&'a str>,
    /// Whether several namespaces define it, which is a contest only as
    /// `unprefixed_types` lists the type.
    pub is_across_namespaces: bool,
}

/// Each name of one family that a namespace defines, with a document that does.
type Claims<'a, K> = Vec<(K, &'a str)>;

impl ProjectIndex {
    /// Every label that is defined more than once where a reference without a
    /// prefix searches, in the order of their names.
    #[must_use]
    pub fn contested_labels(&self) -> Vec<ContestedName<'_, &TargetName>> {
        self.contested(
            |_| self.unprefixed_types.allows(LABEL_TYPE),
            |names| claims(&names.targets, String::as_str),
            |names| contested_claims(&names.ambiguous_definitions.targets),
        )
    }

    /// As [`Self::contested_labels`], of the glossary terms.
    #[must_use]
    pub fn contested_terms(&self) -> Vec<ContestedName<'_, &TermName>> {
        self.contested(
            |_| self.unprefixed_types.allows(TERM_TYPE),
            |names| claims(&names.glossary_terms, |location| &location.doc_path),
            |names| {
                let contested = names.ambiguous_definitions.glossary_terms.iter();
                let claims = contested.flat_map(|(name, documents)| {
                    documents
                        .keys()
                        .map(move |document| (name, document.as_str()))
                });
                claims.collect()
            },
        )
    }

    /// As [`Self::contested_labels`], of the equations, whose type cannot be
    /// listed.
    #[must_use]
    pub fn contested_equations(&self) -> Vec<ContestedName<'_, &TargetName>> {
        self.contested(
            |_| false,
            |names| claims(&names.equations, |location| &location.doc_path),
            |names| contested_claims(&names.ambiguous_definitions.equations),
        )
    }

    /// As [`Self::contested_labels`], of the domain objects and options, by name
    /// and type: two types of one name do not contest each other.
    #[must_use]
    pub fn contested_objects(&self) -> Vec<ContestedName<'_, (&ObjectName, ObjectType)>> {
        self.contested(
            |(_, object_type): &(&ObjectName, ObjectType)| {
                let entry_type = object_type.domain_qualified_str();
                self.unprefixed_types.allows(&entry_type)
            },
            |names| {
                let described = names.domain_objects.iter().flat_map(|(name, types)| {
                    let types = types.iter();
                    types.map(move |(of, document)| ((name, *of), document.as_str()))
                });
                described.collect()
            },
            |names| {
                let contested = names.ambiguous_definitions.domain_objects.iter();
                let claims = contested.flat_map(|(name, types)| {
                    types.iter().flat_map(move |(of, documents)| {
                        let documents = documents.iter();
                        documents.map(move |document| ((name, *of), document.as_str()))
                    })
                });
                claims.collect()
            },
        )
    }

    /// The contested names of one family. `contested` has those that a namespace
    /// contests itself. `defined` has the others, which several namespaces may
    /// have, and which clash then if the type is listed.
    fn contested<'a, K: Ord + Copy>(
        &'a self,
        is_listed: impl Fn(&K) -> bool,
        defined: impl Fn(&'a DefinedNames) -> Claims<'a, K>,
        contested: impl Fn(&'a DefinedNames) -> Claims<'a, K>,
    ) -> Vec<ContestedName<'a, K>> {
        let namespaces = || self.names.0.values();
        let mut within = Vec::new();
        for names in namespaces() {
            let mut by_name: BTreeMap<K, BTreeSet<&str>> = BTreeMap::new();
            for (name, document) in contested(names) {
                by_name.entry(name).or_default().insert(document);
            }
            within.extend(by_name);
        }
        let mut found = Vec::new();
        if self.names.0.len() > 1 {
            let mut by_name: BTreeMap<K, (usize, BTreeSet<&str>)> = BTreeMap::new();
            let once = namespaces().flat_map(&defined);
            let once = once.map(|(name, document)| (name, BTreeSet::from([document])));
            for (name, documents) in once.chain(within.iter().cloned()) {
                let (namespaces, all) = by_name.entry(name).or_default();
                *namespaces += 1;
                all.extend(documents);
            }
            by_name.retain(|name, (namespaces, _)| *namespaces > 1 && is_listed(name));
            within.retain(|(name, _)| !by_name.contains_key(name));
            found.extend(
                by_name
                    .into_iter()
                    .map(|(name, (_, documents))| ContestedName {
                        name,
                        documents,
                        is_across_namespaces: true,
                    }),
            );
        }
        found.extend(within.into_iter().map(|(name, documents)| ContestedName {
            name,
            documents,
            is_across_namespaces: false,
        }));
        found.sort_by_key(|contested| contested.name);
        found
    }
}

/// Each name of `family`, with the document that `document_of` says.
fn claims<'a, K, V>(
    family: &'a BTreeMap<K, V>,
    document_of: impl Fn(&'a V) -> &'a str,
) -> Claims<'a, &'a K> {
    let claims = family.iter();
    claims
        .map(|(name, value)| (name, document_of(value)))
        .collect()
}

/// Each name of `family`, once for each document that claims it.
fn contested_claims<K>(family: &BTreeMap<K, BTreeSet<String>>) -> Claims<'_, &K> {
    let claims = family.iter().flat_map(|(name, documents)| {
        documents
            .iter()
            .map(move |document| (name, document.as_str()))
    });
    claims.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Define, Defined, names_in};

    /// `contested` as its name, its documents, and whether the list makes it so.
    fn described<K>(
        contested: &[ContestedName<'_, K>],
        name_of: impl Fn(&K) -> String,
    ) -> Vec<String> {
        let contested = contested.iter().map(|it| {
            let documents: Vec<&str> = it.documents.iter().copied().collect();
            let across = if it.is_across_namespaces {
                " listed"
            } else {
                ""
            };
            format!("{} {}{across}", name_of(&it.name), documents.join("+"))
        });
        contested.collect()
    }

    /// What is contested in each family, where `both` is defined in two namespaces,
    /// `twice` twice in one of them, and `half` twice in one and once in the other.
    fn contested_of(define: Define, listed: &[&str]) -> [Vec<String>; 4] {
        let index = names_in(
            &[
                ("a", "a", define("both")),
                ("b", "b", define("both")),
                ("b", "b", define("twice")),
                ("b", "b2", define("twice")),
                ("a", "a", define("half")),
                ("b", "b", define("half")),
                ("b", "b2", define("half")),
                ("a", "a", define("one")),
            ],
            listed,
        );
        [
            described(&index.contested_labels(), |it| it.as_str().to_string()),
            described(&index.contested_terms(), |it| it.as_str().to_string()),
            described(&index.contested_objects(), |(name, _)| {
                name.as_str().to_string()
            }),
            described(&index.contested_equations(), |it| it.as_str().to_string()),
        ]
    }

    #[test]
    fn test_a_listed_type_is_contested_in_the_whole_site_and_any_other_in_its_namespace() {
        // Given
        let unlisted = ["half b+b2", "twice b+b2"];
        let listed = ["both a+b listed", "half a+b+b2 listed", "twice b+b2"];
        let families: [(Define, &str); 4] = [
            (Defined::Label, "std:label"),
            (Defined::Term, "std:term"),
            (Defined::Class, "py:class"),
            (Defined::Equation, "std"),
        ];

        for (family, (define, entry_type)) in families.into_iter().enumerate() {
            // When
            let without = contested_of(define, &["c"]);
            let with = contested_of(define, &[entry_type]);

            // Then — no type is that of an equation
            let is_equation = family == 3;
            for (other, (without, with)) in without.iter().zip(&with).enumerate() {
                if other == family {
                    assert_eq!(*without, unlisted);
                    assert_eq!(*with, if is_equation { &unlisted[..] } else { &listed });
                } else {
                    assert!(without.is_empty() && with.is_empty());
                }
            }
        }
    }

    #[test]
    fn test_two_types_of_a_name_do_not_contest_each_other() {
        // Given
        let index = names_in(
            &[
                ("a", "a", Defined::Class("f")),
                ("b", "b", Defined::Function("f")),
            ],
            &["py"],
        );

        // When / Then
        assert_eq!(index.contested_objects(), []);
    }
}
