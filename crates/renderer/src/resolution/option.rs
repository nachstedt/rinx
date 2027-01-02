//! Resolving a `:option:` cross-reference against the project index.
//!
//! Kept apart from [`super::domain_object`] even though both ultimately
//! read `DefinedNames::domain_objects`: that resolver's whole design is built
//! around `rinx_scope::Scope`'s per-domain tiered candidate lists
//! (`Scope::reference_candidates`) and `ObjectType::role_alias_candidates`,
//! neither of which `:option:` uses. `:option:` resolution is instead a
//! distinct ambient-program/global-fallback/embedded-program search over
//! `(program, optname)` pairs, so it gets its own small resolver here.
//!
//! # Relationship to real Sphinx
//!
//! This mirrors `StandardDomain.resolve_xref`'s `typ == "option"` branch
//! (`sphinx/domains/std.py`), confirmed against real corpus behaviour (the
//! cached `CPython` docs used for benchmarking): `library/dis.rst`, itself
//! written under an ambient `.. program:: dis`, references the *global*
//! (no-program) option `-X` via `` :option:`-X faulthandler <-X>` `` — which
//! only resolves via step 2's fallback below — and both
//! `` :option:`-O <dis --show-offsets>` `` and
//! `` :option:`--feature-version <ast --feature-version>` `` need step 3's
//! embedded-program peel, since their targets name a *different* program
//! than the one ambient where the role is written.
//!
//! The search is Sphinx's (9.0.4), except for step 2, which is rinx's own:
//!
//! 1. Try `(ambient_program, target)`, where `ambient_program` is whatever
//!    `.. program::` is currently in effect at the point the role is
//!    written (may be `None`).
//!    If that misses and `target` holds a value (`-foo=bar`, `-foo[=bar]`,
//!    `-foo bar`), try it without: up to the first `=`, `[=` or space.
//! 2. If that misses and `ambient_program` was `Some`, try `(None, target)`
//!    — the global/no-program fallback. Never without its value: `file --deep`
//!    is rather the `--deep` of the program `file` (step 3) than a global
//!    option `file`.
//! 3. If that misses and `target` contains whitespace, peel words off the
//!    *left* one at a time, accumulating them hyphen-joined into a
//!    candidate progname (mirroring `.. program::`'s own hyphen-joining of a
//!    multi-word name), trying `(accumulated_progname, remainder)` after
//!    each peel — stopping at the first hit.
//! 4. Otherwise: unresolved.

use rinx_ast::{InventorySelector, ObjectName, ObjectType, StdObjectType};
use rinx_index::NamesView;

use super::case_folded::CaseFoldedNames;
use super::external::OPTION_ENTRY_TYPE;
use super::{ExternalHit, InventoryEntryTypes, resolve_external, unresolved_kind};
use crate::BrokenLinkKind;

/// The outcome of resolving one `:option:` reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OptionResolution<'a> {
    Resolved {
        qualified_name: String,
        doc_path: &'a str,
    },
    /// The first `(program, optname)` pair the search reached is described
    /// by several documents, so it names none of them; carries the claimants.
    Contested {
        documents: Vec<String>,
    },
    /// No document of this site defines the option, but another site's
    /// inventory lists it.
    External(ExternalHit<'a>),
    NotFound,
}

/// Resolves `:option:` references against one [`NamesView`].
pub(crate) struct OptionResolver<'a> {
    names: NamesView<'a>,
    /// Lazily derived: only a reference that missed asks it.
    case_folded: CaseFoldedNames<'a>,
}

impl<'a> OptionResolver<'a> {
    pub(crate) fn new(names: NamesView<'a>) -> Self {
        Self {
            names,
            case_folded: CaseFoldedNames::new(names),
        }
    }

    /// Resolves `target` (the role's text, minus any explicit-title
    /// override, which is handled at parse time) written under
    /// `ambient_program` — see the module doc comment for the search order.
    /// This site's own options come first unless `selector` is an
    /// `:external:` one; the other sites' inventories are searched after.
    pub(crate) fn resolve(
        &self,
        ambient_program: Option<&str>,
        target: &str,
        selector: &InventorySelector,
    ) -> OptionResolution<'a> {
        if selector.allows_local()
            && let Some(resolution) = self.resolve_local(ambient_program, target)
        {
            return resolution;
        }
        self.resolve_external(ambient_program, target, selector)
            .map_or(OptionResolution::NotFound, OptionResolution::External)
    }

    /// The search against this site's own `.. option::` definitions — steps
    /// 1 to 3 above, never consulting an inventory. Always
    /// [`OptionResolution::Resolved`] when `Some`.
    pub(crate) fn resolve_local(
        &self,
        ambient_program: Option<&str>,
        target: &str,
    ) -> Option<OptionResolution<'a>> {
        local_candidates(ambient_program, target)
            .into_iter()
            .find_map(|qualified_name| self.lookup(qualified_name))
    }

    /// The options of this site a reference to `target` would have resolved
    /// to had it matched case — `-X` for a `-x` no `.. option::` defines.
    ///
    /// Searches [`Self::resolve_local`]'s candidates in its order and
    /// answers with the first that has any. Empty for an `:external:`
    /// reference, which never searches this site.
    pub(crate) fn case_variants(
        &self,
        ambient_program: Option<&str>,
        target: &str,
        selector: &InventorySelector,
    ) -> Vec<String> {
        if !selector.allows_local() {
            return Vec::new();
        }
        local_candidates(ambient_program, target)
            .iter()
            .map(|candidate| {
                self.case_folded
                    .other_spellings(candidate)
                    .into_iter()
                    .filter(|spelling| self.lookup(spelling.as_str().to_string()).is_some())
                    .map(|spelling| spelling.as_str().to_string())
                    .collect::<Vec<_>>()
            })
            .find(|spellings| !spellings.is_empty())
            .unwrap_or_default()
    }

    /// Searches the other sites' inventories for what [`external_candidates`]
    /// gives.
    fn resolve_external(
        &self,
        ambient_program: Option<&str>,
        target: &str,
        selector: &InventorySelector,
    ) -> Option<ExternalHit<'a>> {
        let entry_types = InventoryEntryTypes::only(OPTION_ENTRY_TYPE);
        external_candidates(ambient_program, target)
            .iter()
            .find_map(|name| resolve_external(self.names.index(), &entry_types, name, selector))
    }

    /// What a reference that [`Self::resolve`] found nothing for is reported
    /// as.
    pub(crate) fn unresolved_kind(
        &self,
        ambient_program: Option<&str>,
        target: &str,
        selector: &InventorySelector,
    ) -> BrokenLinkKind {
        let entry_types = InventoryEntryTypes::only(OPTION_ENTRY_TYPE);
        let missed = BrokenLinkKind::OptionReference {
            case_variants: self.case_variants(ambient_program, target, selector),
        };
        external_candidates(ambient_program, target)
            .iter()
            .map(|name| {
                unresolved_kind(
                    self.names.index(),
                    &entry_types,
                    name,
                    selector,
                    missed.clone(),
                )
            })
            .find(|kind| *kind != missed)
            .unwrap_or(missed)
    }

    /// Looks up one option by its program-qualified name — defined, or
    /// contested by several documents.
    fn lookup(&self, qualified_name: String) -> Option<OptionResolution<'a>> {
        let object_type = ObjectType::Std(StdObjectType::Cmdoption);
        let name = ObjectName::new(&qualified_name);
        if let Some(documents) = self.names.contested_object(&name, &[object_type]) {
            return Some(OptionResolution::Contested {
                documents: documents.iter().cloned().collect(),
            });
        }
        let (_, doc_path) = self.names.object(&name, &[object_type])?;
        Some(OptionResolution::Resolved {
            qualified_name,
            doc_path,
        })
    }
}

/// The names an inventory may list the option `target` under when written under
/// `ambient_program`, as it lists a program's option as `program.option`,
/// exactly as this index keys it: qualified by that program first, then bare,
/// the same two steps a local lookup takes.
fn external_candidates(ambient_program: Option<&str>, target: &str) -> Vec<String> {
    ambient_program
        .map(|program| format!("{program}.{target}"))
        .into_iter()
        .chain([target.to_string()])
        .collect()
}

/// The program-qualified names a reference to `target` written under
/// `ambient_program` tries, in the order of steps 1 to 3 above — qualified
/// exactly like [`rinx_scope::ProgramScope::qualify`], so a lookup and a
/// definition's index key can never disagree about the key shape.
fn local_candidates(ambient_program: Option<&str>, target: &str) -> Vec<String> {
    let qualify = |program: Option<&str>, optname: &str| match program {
        Some(program) => format!("{program}.{optname}"),
        None => optname.to_string(),
    };
    let without_value = ["=", "[=", " "]
        .into_iter()
        .filter_map(|separator| target.split_once(separator))
        .map(|(optname, _)| optname);
    let mut candidates: Vec<String> = std::iter::once(target)
        .chain(without_value)
        .map(|optname| qualify(ambient_program, optname))
        .collect();
    if ambient_program.is_some() {
        candidates.push(qualify(None, target));
    }
    let words: Vec<&str> = target.split_whitespace().collect();
    let mut accumulated = String::new();
    for (i, word) in words.iter().enumerate().take(words.len().saturating_sub(1)) {
        if i > 0 {
            accumulated.push('-');
        }
        accumulated.push_str(word);
        candidates.push(qualify(Some(&accumulated), &words[i + 1..].join(" ")));
    }
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{names_mut, seen};
    use rinx_index::ProjectIndex;

    #[test]
    fn test_local_candidates_tries_ambient_program_then_bare_then_peeled_programs() {
        // Given — `:option:`-m py_compile --quiet`` under `.. program:: python`
        let target = "python -m py_compile --quiet";

        // When
        let candidates = local_candidates(Some("dis"), target);

        // Then
        assert_eq!(
            candidates,
            vec![
                "dis.python -m py_compile --quiet",
                "dis.python",
                "python -m py_compile --quiet",
                "python.-m py_compile --quiet",
                "python--m.py_compile --quiet",
                "python--m-py_compile.--quiet",
            ]
        );
    }

    #[test]
    fn test_local_candidates_of_a_bare_target_with_no_program_is_the_target() {
        // Given
        let target = "-X";

        // When
        let candidates = local_candidates(None, target);

        // Then
        assert_eq!(candidates, vec!["-X"]);
    }

    #[test]
    fn test_resolve_finds_the_option_of_a_target_with_a_value() {
        // Given
        let index = index_with_option("tool.--color", "cli.rst");
        let resolver = OptionResolver::new(seen(&index));

        for target in ["--color=auto", "--color[=WHEN]", "--color auto"] {
            // When
            let resolution = resolver.resolve(Some("tool"), target, &InventorySelector::Any);

            // Then
            assert_eq!(
                resolution,
                OptionResolution::Resolved {
                    qualified_name: "tool.--color".to_string(),
                    doc_path: "cli.rst",
                },
                "{target}"
            );
        }
    }

    #[test]
    fn test_resolve_prefers_another_programs_option_over_a_global_one_with_a_value() {
        // Given
        let mut index = index_with_option("file", "global.rst");
        names_mut(&mut index).insert_domain_object(
            ObjectType::Std(StdObjectType::Cmdoption),
            "file.--deep",
            "file.rst",
        );
        let resolver = OptionResolver::new(seen(&index));

        // When
        let resolution = resolver.resolve(Some("tool"), "file --deep", &InventorySelector::Any);

        // Then
        assert_eq!(
            resolution,
            OptionResolution::Resolved {
                qualified_name: "file.--deep".to_string(),
                doc_path: "file.rst",
            }
        );
    }

    #[test]
    fn test_case_variants_names_the_option_spelled_otherwise() {
        // Given
        let index = index_with_option("-X", "using/cmdline.rst");
        let resolver = OptionResolver::new(seen(&index));

        // When
        let variants = resolver.case_variants(None, "-x", &InventorySelector::Any);

        // Then
        assert_eq!(variants, vec!["-X"]);
    }

    #[test]
    fn test_case_variants_follows_the_ambient_program() {
        // Given
        let index = index_with_option("dis.-O", "library/dis.rst");
        let resolver = OptionResolver::new(seen(&index));

        // When
        let variants = resolver.case_variants(Some("dis"), "-o", &InventorySelector::Any);

        // Then
        assert_eq!(variants, vec!["dis.-O"]);
    }

    #[test]
    fn test_case_variants_ignores_this_site_for_an_external_only_reference() {
        // Given
        let index = index_with_option("-X", "using/cmdline.rst");
        let resolver = OptionResolver::new(seen(&index));

        // When
        let variants = resolver.case_variants(None, "-x", &InventorySelector::ExternalOnly);

        // Then
        assert!(variants.is_empty());
    }

    fn index_with_option(qualified_name: &str, doc_path: &str) -> ProjectIndex {
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            ObjectType::Std(StdObjectType::Cmdoption),
            qualified_name,
            doc_path,
        );
        index
    }

    #[test]
    fn test_resolve_falls_back_to_another_sites_inventory() {
        // Given — no document here defines `-O`, but Python's inventory does
        let index = crate::test_support::index_linking_into_python();
        let resolver = OptionResolver::new(seen(&index));

        // When
        let resolution = resolver.resolve(Some("python"), "-O", &rinx_ast::InventorySelector::Any);

        // Then
        let OptionResolution::External(hit) = resolution else {
            panic!("expected an external resolution, got {resolution:?}");
        };
        assert_eq!(hit.target.uri, "using/cmdline.html#cmdoption-O");
    }

    /// The prefixed target that the report of a reference to `target` names.
    fn with_prefix(index: &ProjectIndex, program: Option<&str>, target: &str) -> Option<String> {
        let resolver = OptionResolver::new(seen(index));
        let any = InventorySelector::Any;
        assert_eq!(
            resolver.resolve(program, target, &any),
            OptionResolution::NotFound
        );
        match resolver.unresolved_kind(program, target, &any) {
            BrokenLinkKind::Unprefixed { listing, .. } => {
                let told = listing.how_to_prefix.strip_prefix("write '")?;
                told.strip_suffix('\'').map(str::to_string)
            }
            _ => None,
        }
    }

    #[test]
    fn test_unresolved_kind_names_a_prefixed_target_that_leads_there() {
        // Given — `-O` listed on its own, and for the program `git`
        let mut index = crate::test_support::index_linking_into_python();
        index.unprefixed_types = crate::test_support::unprefixed_types(&["py"]);
        let options = index.external_inventories[0].targets.values_mut();
        for listed in options.filter(|listed| listed.contains_key("-O")) {
            let mut option = listed["-O"].clone();
            option[0].name = "git.-C".to_string();
            listed.insert("git.-C".to_string(), option);
        }
        let any = InventorySelector::Any;

        for (program, target, expected) in [
            (None, "-O", "python:-O"),
            (Some("git"), "-O", "python:-O"),
            (Some("git"), "-C", "python:git.-C"),
        ] {
            // When
            let prefixed = with_prefix(&index, program, target);

            // Then
            assert_eq!(prefixed.as_deref(), Some(expected));
            let found = OptionResolver::new(seen(&index)).resolve(program, expected, &any);
            assert!(matches!(found, OptionResolution::External(_)), "{expected}");
        }
        assert_eq!(with_prefix(&index, None, "-C"), None);
    }

    #[test]
    fn test_resolve_prefers_a_local_option_over_an_external_one() {
        // Given
        let mut index = crate::test_support::index_linking_into_python();
        names_mut(&mut index).insert_domain_object(
            ObjectType::Std(StdObjectType::Cmdoption),
            "-O",
            "cli.rst",
        );
        let resolver = OptionResolver::new(seen(&index));

        // When
        let resolution = resolver.resolve(None, "-O", &rinx_ast::InventorySelector::Any);

        // Then
        assert!(matches!(resolution, OptionResolution::Resolved { .. }));
    }

    #[test]
    fn test_resolve_finds_bare_option_with_no_ambient_program() {
        // Given
        let index = index_with_option("-x", "using/cmdline.rst");
        let resolver = OptionResolver::new(seen(&index));

        // When
        let resolution = resolver.resolve(None, "-x", &rinx_ast::InventorySelector::Any);

        // Then
        assert_eq!(
            resolution,
            OptionResolution::Resolved {
                qualified_name: "-x".to_string(),
                doc_path: "using/cmdline.rst",
            }
        );
    }

    #[test]
    fn test_resolve_finds_option_qualified_by_ambient_program() {
        // Given
        let index = index_with_option("dis.-O", "library/dis.rst");
        let resolver = OptionResolver::new(seen(&index));

        // When
        let resolution = resolver.resolve(Some("dis"), "-O", &rinx_ast::InventorySelector::Any);

        // Then
        assert_eq!(
            resolution,
            OptionResolution::Resolved {
                qualified_name: "dis.-O".to_string(),
                doc_path: "library/dis.rst",
            }
        );
    }

    #[test]
    fn test_resolve_falls_back_to_global_option_when_ambient_program_misses() {
        // Given — the confirmed `dis.rst` shape: `-X` is a *global* Python
        // option (registered with no program), referenced from a page whose
        // ambient program is `dis`.
        let index = index_with_option("-X", "using/cmdline.rst");
        let resolver = OptionResolver::new(seen(&index));

        // When
        let resolution = resolver.resolve(Some("dis"), "-X", &rinx_ast::InventorySelector::Any);

        // Then
        assert_eq!(
            resolution,
            OptionResolution::Resolved {
                qualified_name: "-X".to_string(),
                doc_path: "using/cmdline.rst",
            }
        );
    }

    #[test]
    fn test_resolve_tells_options_differing_only_in_case_apart() {
        // Given — CPython's `python -X` and `python -x`, two distinct options
        let mut index = index_with_option("-X", "using/cmdline.rst");
        names_mut(&mut index).insert_domain_object(
            ObjectType::Std(StdObjectType::Cmdoption),
            "-x",
            "flags.rst",
        );
        let resolver = OptionResolver::new(seen(&index));

        // When
        let upper = resolver.resolve(None, "-X", &rinx_ast::InventorySelector::Any);
        let lower = resolver.resolve(None, "-x", &rinx_ast::InventorySelector::Any);

        // Then
        assert_eq!(
            upper,
            OptionResolution::Resolved {
                qualified_name: "-X".to_string(),
                doc_path: "using/cmdline.rst",
            }
        );
        assert_eq!(
            lower,
            OptionResolution::Resolved {
                qualified_name: "-x".to_string(),
                doc_path: "flags.rst",
            }
        );
    }

    #[test]
    fn test_resolve_peels_an_embedded_program_from_the_target() {
        // Given — the confirmed `ast.rst`/`dis.rst` cross-program shape:
        // `:option:`-O <dis --show-offsets>`` written from a page whose
        // ambient program is not `dis`.
        let index = index_with_option("dis.--show-offsets", "library/dis.rst");
        let resolver = OptionResolver::new(seen(&index));

        // When
        let resolution = resolver.resolve(
            None,
            "dis --show-offsets",
            &rinx_ast::InventorySelector::Any,
        );

        // Then
        assert_eq!(
            resolution,
            OptionResolution::Resolved {
                qualified_name: "dis.--show-offsets".to_string(),
                doc_path: "library/dis.rst",
            }
        );
    }

    #[test]
    fn test_resolve_peels_progressively_for_a_multi_word_program_name() {
        // Given — mirrors `.. program:: python -m py_compile`'s hyphen-joined
        // key, reached only after peeling both leading words.
        let index = index_with_option("python--m-py_compile.--quiet", "library/py_compile.rst");
        let resolver = OptionResolver::new(seen(&index));

        // When
        let resolution = resolver.resolve(
            None,
            "python -m py_compile --quiet",
            &rinx_ast::InventorySelector::Any,
        );

        // Then
        assert_eq!(
            resolution,
            OptionResolution::Resolved {
                qualified_name: "python--m-py_compile.--quiet".to_string(),
                doc_path: "library/py_compile.rst",
            }
        );
    }

    #[test]
    fn test_resolve_returns_not_found_when_nothing_matches() {
        // Given
        let index = ProjectIndex::default();
        let resolver = OptionResolver::new(seen(&index));

        // When
        let resolution = resolver.resolve(Some("dis"), "-Z", &rinx_ast::InventorySelector::Any);

        // Then
        assert_eq!(resolution, OptionResolution::NotFound);
    }

    #[test]
    fn test_resolve_does_not_peel_a_single_word_target() {
        // Given — no whitespace, so there is nothing to peel; a miss here
        // must not panic on an empty word list.
        let index = ProjectIndex::default();
        let resolver = OptionResolver::new(seen(&index));

        // When
        let resolution = resolver.resolve(None, "-nonexistent", &rinx_ast::InventorySelector::Any);

        // Then
        assert_eq!(resolution, OptionResolution::NotFound);
    }
}

#[cfg(test)]
mod pipeline_tests {
    use crate::test_support::names_mut;
    use crate::{BrokenLinkKind, render};
    use rinx_ast::{Directive, Document, InlineNode, Node};
    use rinx_index::ProjectIndex;

    #[test]
    fn test_render_option_reference_resolves_to_link() {
        // Given — resolution goes through the ambient-program tier, so the
        // reference is preceded by the matching `.. program::`.
        let doc = Document::new(
            "dis.rst".to_string(),
            vec![
                Node::directive(Directive::StdProgram {
                    name: Some("dis".to_string()),
                }),
                Node::paragraph(vec![InlineNode::OptionReference {
                    display: "-O".to_string(),
                    target: "-O".to_string(),
                    link: true,
                    span: None,
                    inventory: rinx_ast::InventorySelector::Any,
                }]),
            ],
        );
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            rinx_ast::ObjectType::Std(rinx_ast::StdObjectType::Cmdoption),
            "dis.-O",
            "library/dis.rst",
        );

        // When
        let output = render(&doc, &index, &doc.path);

        // Then
        assert!(output.html.contains(
            "<a class=\"reference internal\" href=\"library/dis.html#std:cmdoption:dis.-O\">"
        ));
        assert!(output.broken_links.is_empty());
    }
    #[test]
    fn test_render_option_reference_not_found_produces_broken_link() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::paragraph(vec![InlineNode::OptionReference {
                display: "-Z".to_string(),
                target: "-Z".to_string(),
                link: true,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }])],
        );
        let index = ProjectIndex::default();

        // When
        let output = render(&doc, &index, &doc.path);

        // Then
        assert!(output.html.contains("class=\"broken-link\""));
        assert_eq!(output.broken_links.len(), 1);
        assert_eq!(
            output.broken_links[0].kind,
            BrokenLinkKind::OptionReference {
                case_variants: Vec::new()
            }
        );
        assert_eq!(output.broken_links[0].target, "-Z");
    }

    #[test]
    fn test_render_option_reference_missed_by_case_names_the_spelling() {
        // Given — `-X` defined, `-x` referenced
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::paragraph(vec![InlineNode::OptionReference {
                display: "-x".to_string(),
                target: "-x".to_string(),
                link: true,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }])],
        );
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            rinx_ast::ObjectType::Std(rinx_ast::StdObjectType::Cmdoption),
            "-X",
            "using/cmdline.rst",
        );

        // When
        let output = render(&doc, &index, &doc.path);

        // Then
        assert_eq!(output.broken_links.len(), 1);
        assert_eq!(
            output.broken_links[0].kind,
            BrokenLinkKind::OptionReference {
                case_variants: vec!["-X".to_string()]
            }
        );
    }
}
