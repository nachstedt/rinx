//! Diagnostics a render produces alongside its HTML: cross-references that
//! failed to resolve against the [`ProjectIndex`](rinx_index::ProjectIndex),
//! and references that resolved only through an object-type fallback.

use rinx_ast::{
    DiagnosticCode, DiagnosticSubject, Domain, InventoryName, ObjectType, Span, TargetName,
    did_you_mean,
};
use rinx_index::DocumentHyperlinkTargets;

/// The kind of cross-reference role that produced a [`BrokenLink`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrokenLinkKind {
    /// A `:ref:` role (`InlineNode::Reference`).
    Reference,
    /// A named hyperlink (`InlineNode::Hyperlink`).
    Hyperlink,
    /// An anonymous `__` reference with no matching anonymous target left.
    AnonymousReference,
    /// A `:term:` role (`InlineNode::TermReference`).
    TermReference,
    /// A `:option:` role (`InlineNode::OptionReference`). Carries the
    /// options defined with the target's spelling but for case, which the
    /// author is asked whether they meant — options match case exactly.
    OptionReference { case_variants: Vec<String> },
    /// An `:eq:` role (`InlineNode::EquationReference`).
    EquationReference,
    /// An `\eqref` in a formula to a `\label` that is on no line of that same
    /// formula with a number of its own. rinx converts each formula on its own, and
    /// one that it numbers as a whole has no numbered lines but by `\tag`.
    LatexEquationReference,
    /// A domain-object role (`:func:`, `:py:func:`, etc.). Carries the object
    /// type the role asked for (e.g. `py:function`) — the "missed type", known
    /// at the point resolution failed and worth surfacing in diagnostics even
    /// though nothing resolved — and the objects of an accepted type spelled
    /// like the target but for case, which the author is asked whether they
    /// meant, since a domain object's name matches case exactly.
    DomainObjectReference {
        object_type: ObjectType,
        case_variants: Vec<String>,
    },
    /// An entity role (`:req:`, `:need:`, `:entity:`) naming no entity.
    /// Carries the role as written, since a schema names its own roles and the
    /// diagnostic should quote what the author typed.
    EntityReference(String),
    /// An entity role that resolved, but to an entity of a type the role does
    /// not accept. Links anyway, as a domain-object type mismatch does — the
    /// target exists, and refusing the link would help nobody.
    EntityTypeMismatch {
        role: String,
        /// The type the entity actually has.
        found_type: String,
    },
    /// A dot-prefixed domain-object role whose suffix search matched several
    /// objects, so the target names no single one. Deliberately unresolved
    /// rather than linked to an arbitrary candidate (real Sphinx links the
    /// first) — the candidates are carried here so the author is told what to
    /// disambiguate between.
    AmbiguousDomainObjectReference {
        object_type: ObjectType,
        /// The qualified names that matched, in index order.
        candidates: Vec<String>,
    },
    /// A `:doc:` role (`InlineNode::DocReference`) naming no document, here
    /// or in any inventory it may search.
    DocReference,
    /// A bare `:doc:` role naming no document, whose target this inventory
    /// has as a page: only the `external:` form of the role looks there.
    DocInInventory(InventoryName),
    /// An `:any:` role whose target names nothing, here or in any inventory
    /// it may search.
    AnyReference,
    /// A reference to a path that names a module the site has nothing of, or
    /// leads into another module without naming it.
    WrongPath {
        construct: PathConstruct,
        /// What is wrong with the path.
        why: String,
    },
    /// An `:any:` role whose target names several things of this site at
    /// once. Deliberately unresolved, as an ambiguous domain-object reference
    /// is (real Sphinx links the first); each candidate is the role that would
    /// name it alone, e.g. ``:py:func:`pkg.close` ``.
    AmbiguousAnyReference { candidates: Vec<String> },
    /// A reference to a name several documents define — a label, glossary
    /// term, equation, domain object or entity — which therefore names none
    /// of them. Carries the claiming documents, which is where the fix is;
    /// each definition is also reported there, under its family's code.
    AmbiguousTarget { documents: Vec<String> },
    /// A `:term:` written in a case no term has, while several terms match it
    /// without: deliberately unresolved, as an ambiguous domain-object
    /// reference is (real Sphinx links the last one it read).
    AmbiguousTermReference {
        /// The terms, as their glossaries spell them.
        candidates: Vec<String>,
    },
    /// A `:numref:` whose label names nothing a number is given to — no
    /// label at all, or one on a paragraph or an uncaptioned code block.
    NumberReference,
    /// A `:numref:` to a figure, table or code block while `numfig` is off.
    NumberingDisabled,
    /// A `:numref:` to an element or section that was given no number.
    UnnumberedReference,
    /// A `:numref:` whose format shows `{name}` for something with no caption.
    UncaptionedReference,
    /// A Markdown link to a name that nothing has.
    Link,
    /// A Markdown link to a path that names no document, no file the site
    /// serves and nothing else.
    LinkToPath,
    /// A Markdown link to a path above the source root, where the site has
    /// nothing.
    LinkAboveSourceRoot,
    /// A Markdown link with `project:` to a document this site does not have.
    LinkToDocument,
    /// A Markdown link to a place that `document` does not have.
    LinkIntoDocument { document: String },
    /// A Markdown link whose target names several things of this site at once;
    /// each candidate is the role that would name it alone, as for
    /// [`Self::AmbiguousAnyReference`].
    AmbiguousLink { candidates: Vec<String> },
    /// A Markdown link with `inv:` that no inventory lists anything for.
    InventoryLink,
    /// A Markdown link with `inv:` that matches listings with different
    /// addresses. Deliberately unresolved, where MyST-Parser takes the first;
    /// each candidate is the destination that would match it alone.
    AmbiguousInventoryLink { candidates: Vec<String> },
    /// An `:external+name:` role or an `inv:` link whose `name` the build declared no
    /// inventory under — so nothing was searched, and the fix is the name or
    /// the site's `inventories`, not the target.
    UnknownInventory(InventoryName),
    /// A reference that is `missed` only because it names no inventory: one
    /// has the target, under a type the site wants a prefix for.
    Unprefixed {
        missed: Box<BrokenLinkKind>,
        listing: UnprefixedListing,
    },
}

/// What an inventory or another namespace has for a reference that lacks the prefix, and both ways
/// to reach it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnprefixedListing {
    pub found_in: Vec<FoundElsewhere>,
    /// What to write for the reference to lead there.
    pub how_to_prefix: String,
    /// What to configure for the target to do as it is written, if that would.
    pub how_to_allow: Option<String>,
}

/// One place that has what a reference missed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundElsewhere {
    /// Such as `the inventory 'python'`.
    pub place: String,
    /// What it is there: as an inventory spells it, such as `py:class`, or `an
    /// equation`.
    pub kind: String,
}

impl UnprefixedListing {
    fn explanation(&self) -> String {
        let Self {
            found_in,
            how_to_prefix,
            how_to_allow,
        } = self;
        let mut kinds = found_in.iter().map(|it| &it.kind);
        let places = match kinds.next() {
            Some(kind) if kinds.all(|other| other == kind) => {
                let places: Vec<&str> = found_in.iter().map(|it| it.place.as_str()).collect();
                let have = if places.len() > 1 { "have" } else { "has" };
                format!("{} {have} it as {kind}", places.join(" and "))
            }
            _ => {
                let places = found_in.iter();
                let places = places.map(|it| format!("{} has it as {}", it.place, it.kind));
                places.collect::<Vec<_>>().join(" and ")
            }
        };
        let allow = how_to_allow.iter().map(|how| format!(", or {how}"));
        let allow: String = allow.collect();
        format!("{places}: {how_to_prefix}{allow}")
    }
}

/// What references a document by its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathConstruct {
    /// A `:doc:` role.
    Doc,
    /// An `:any:` role.
    Any,
    /// A Markdown link.
    Link,
}

impl BrokenLinkKind {
    /// Why a reference to `name`, which leads nowhere among `targets`, links
    /// nothing: the document defines it twice, or not at all.
    #[must_use]
    pub(crate) fn missed_hyperlink(targets: &DocumentHyperlinkTargets, name: &TargetName) -> Self {
        match targets.defined_twice_in(name) {
            Some(document) => Self::AmbiguousTarget {
                documents: vec![document.to_string()],
            },
            None => Self::Hyperlink,
        }
    }

    /// The diagnostic code this kind reports under — what a `.. noqa:`
    /// comment names to suppress it.
    #[must_use]
    pub fn code(&self) -> DiagnosticCode {
        match self {
            Self::Unprefixed { missed, .. } => missed.code(),
            Self::Reference => DiagnosticCode::LinkBrokenRef,
            Self::Hyperlink => DiagnosticCode::LinkBrokenHyperlink,
            Self::AnonymousReference => DiagnosticCode::LinkBrokenAnonymous,
            Self::TermReference => DiagnosticCode::LinkBrokenTerm,
            Self::OptionReference { .. } => DiagnosticCode::LinkBrokenOption,
            Self::EquationReference | Self::LatexEquationReference => {
                DiagnosticCode::LinkBrokenEquation
            }
            Self::EntityReference(_) => DiagnosticCode::EntityUnknownTarget,
            Self::EntityTypeMismatch { .. } => DiagnosticCode::EntityRoleTypeMismatch,
            Self::DomainObjectReference { .. } => DiagnosticCode::LinkBrokenObject,
            Self::AmbiguousDomainObjectReference { .. } => DiagnosticCode::LinkAmbiguousObject,
            Self::DocReference
            | Self::DocInInventory(_)
            | Self::WrongPath {
                construct: PathConstruct::Doc,
                ..
            } => DiagnosticCode::LinkBrokenDoc,
            Self::AnyReference
            | Self::WrongPath {
                construct: PathConstruct::Any,
                ..
            } => DiagnosticCode::LinkBrokenAny,
            Self::AmbiguousAnyReference { .. } | Self::AmbiguousLink { .. } => {
                DiagnosticCode::LinkAmbiguousAny
            }
            Self::AmbiguousTarget { .. } | Self::AmbiguousTermReference { .. } => {
                DiagnosticCode::LinkAmbiguousTarget
            }
            Self::Link
            | Self::LinkToPath
            | Self::LinkAboveSourceRoot
            | Self::LinkToDocument
            | Self::WrongPath {
                construct: PathConstruct::Link,
                ..
            }
            | Self::LinkIntoDocument { .. } => DiagnosticCode::LinkBrokenMarkdown,
            Self::InventoryLink => DiagnosticCode::LinkBrokenInventory,
            Self::AmbiguousInventoryLink { .. } => DiagnosticCode::LinkAmbiguousInventory,
            Self::UnknownInventory(_) => DiagnosticCode::LinkUnknownInventory,
            Self::NumberReference => DiagnosticCode::LinkBrokenNumref,
            Self::NumberingDisabled => DiagnosticCode::NumrefDisabled,
            Self::UnnumberedReference => DiagnosticCode::NumrefUnnumbered,
            Self::UncaptionedReference => DiagnosticCode::NumrefNoCaption,
        }
    }

    /// What a reference of this kind was about, for the language server's
    /// strictness filter: the domain a missed object would have been defined
    /// in, or the inventory a reference named that the site does not hold.
    /// Only a plain miss has one — an ambiguous reference found several
    /// definitions, which no unanalysed extension explains away.
    #[must_use]
    pub fn subject(&self) -> Option<DiagnosticSubject> {
        match self {
            Self::DomainObjectReference { object_type, .. } => {
                Some(DiagnosticSubject::DomainReference(object_type.domain()))
            }
            Self::OptionReference { .. } => Some(DiagnosticSubject::DomainReference(Domain::Std)),
            // A link finds all that `:any:` does, and what no inventory lists
            // may be in one that is not loaded.
            Self::AnyReference | Self::Link | Self::LinkToPath | Self::InventoryLink => {
                Some(DiagnosticSubject::AnyReference)
            }
            Self::UnknownInventory(name) => Some(DiagnosticSubject::Inventory(name.clone())),
            Self::Unprefixed { missed, .. } => missed.subject(),
            _ => None,
        }
    }

    /// Returns a short, human-readable label for this kind, used in CLI diagnostics.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Unprefixed { missed, .. } => missed.as_str(),
            Self::Reference => "ref",
            Self::Hyperlink => "hyperlink",
            Self::AnonymousReference => "anonymous reference",
            Self::TermReference => "term",
            Self::OptionReference { .. } => "option",
            Self::EquationReference | Self::LatexEquationReference => "equation",
            Self::EntityReference(_) => "entity",
            Self::EntityTypeMismatch { .. } => "entity type mismatch",
            Self::DomainObjectReference { .. } => "domain object",
            Self::AmbiguousDomainObjectReference { .. } => "ambiguous domain object",
            Self::DocReference
            | Self::DocInInventory(_)
            | Self::WrongPath {
                construct: PathConstruct::Doc,
                ..
            } => "doc reference",
            Self::AnyReference
            | Self::WrongPath {
                construct: PathConstruct::Any,
                ..
            } => "any reference",
            Self::AmbiguousAnyReference { .. } => "ambiguous any reference",
            Self::AmbiguousTarget { .. } => "ambiguous target",
            Self::AmbiguousTermReference { .. } => "ambiguous term",
            Self::Link
            | Self::LinkToPath
            | Self::LinkAboveSourceRoot
            | Self::LinkToDocument
            | Self::LinkIntoDocument { .. }
            | Self::WrongPath {
                construct: PathConstruct::Link,
                ..
            }
            | Self::InventoryLink => "link",
            Self::AmbiguousLink { .. } | Self::AmbiguousInventoryLink { .. } => "ambiguous link",
            Self::UnknownInventory(_) => "reference into an undeclared inventory",
            Self::NumberReference
            | Self::NumberingDisabled
            | Self::UnnumberedReference
            | Self::UncaptionedReference => "numref",
        }
    }
}

/// A cross-reference that failed to resolve while rendering a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenLink {
    pub kind: BrokenLinkKind,
    pub target: String,
    /// Where the offending role was written, when the AST node carried a
    /// position. `None` for a reference the parser could not place — content
    /// generated after the parse, such as a `.. csv-table::` cell.
    pub span: Option<Span>,
}

impl BrokenLink {
    /// The diagnostic code this reports under, delegated to its
    /// [`BrokenLinkKind`].
    #[must_use]
    pub fn code(&self) -> DiagnosticCode {
        self.kind.code()
    }

    /// What the author is told: the kind and the target as written, and —
    /// where it is known when resolution fails — what would fix it.
    ///
    /// For a broken domain-object reference that is the requested object
    /// type, which pinpoints what could not be found; an ambiguous reference
    /// lists what it matched, since picking one of them is the fix.
    #[must_use]
    pub fn message(&self) -> String {
        format!(
            "broken {} '{}'{}",
            self.kind.as_str(),
            self.target,
            self.kind.explanation()
        )
    }
}

impl BrokenLinkKind {
    /// The documents [`Self::explanation`] names.
    pub(crate) fn files(&self) -> Vec<&str> {
        match self {
            Self::AmbiguousTarget { documents } => documents.iter().map(String::as_str).collect(),
            Self::LinkIntoDocument { document } => vec![document],
            Self::Unprefixed { missed, .. } => missed.files(),
            _ => Vec::new(),
        }
    }

    /// The parenthetical a broken link's message ends with, with its leading
    /// space — or nothing, for a kind whose code and target say it all.
    fn explanation(&self) -> String {
        match self {
            Self::DomainObjectReference {
                object_type,
                case_variants,
            } => format!(
                " (referenced as {}{})",
                object_type.domain_qualified_str(),
                did_you_mean(case_variants, "; ")
            ),
            Self::OptionReference { case_variants } if !case_variants.is_empty() => {
                format!(" ({})", did_you_mean(case_variants, ""))
            }
            Self::AmbiguousDomainObjectReference {
                object_type,
                candidates,
            } => format!(
                " (referenced as {}, matches {})",
                object_type.domain_qualified_str(),
                candidates.join(", ")
            ),
            Self::LatexEquationReference => {
                " (\\eqref finds only a \\label of the same formula, on a line with a \\tag or a \
                 number of its own; an equation that rinx numbers has none)"
                    .to_string()
            }
            Self::Link => " (no label, heading or anything else has this name)".to_string(),
            Self::LinkToPath => " (there is no such document or name; a file has to be in the \
                                 library's downloads)"
                .to_string(),
            Self::LinkAboveSourceRoot => " (the path leads above the source root, where no build \
                                          reads a file)"
                .to_string(),
            Self::WrongPath { why, .. } => format!(" ({why})"),
            Self::LinkToDocument => " (there is no such document)".to_string(),
            Self::LinkIntoDocument { document } => {
                format!(" (no heading or label of {document} has this name)")
            }
            Self::DocInInventory(inventory) => format!(
                " (the inventory '{inventory}' has such a page: write the role as 'external:doc')"
            ),
            Self::InventoryLink => " (no inventory lists such a name)".to_string(),
            Self::AmbiguousInventoryLink { candidates } => {
                format!(" (could be {})", candidates.join(", "))
            }
            Self::AmbiguousAnyReference { candidates } | Self::AmbiguousLink { candidates } => {
                format!(" (could be {})", candidates.join(" or "))
            }
            Self::AmbiguousTermReference { candidates } => {
                format!(" (could be '{}')", candidates.join("' or '"))
            }
            // One claimant is a document defining the name twice itself.
            Self::AmbiguousTarget { documents } => match documents.as_slice() {
                [document] => format!(" (defined more than once in {document})"),
                _ => format!(" (defined in {})", documents.join(" and ")),
            },
            Self::UnknownInventory(name) => {
                format!(" (no inventory is declared as '{name}')")
            }
            Self::NumberReference => {
                " (no captioned figure, table or code block, and no heading, has this label)"
                    .to_string()
            }
            Self::NumberingDisabled => {
                " (numfig is off in rinx.toml, so figures, tables and code blocks have no numbers)"
                    .to_string()
            }
            Self::UnnumberedReference => {
                " (it has no number: no toctree reaches its document, or its section is not numbered)"
                    .to_string()
            }
            Self::UncaptionedReference => {
                " (its format shows {name}, but it has no caption)".to_string()
            }
            Self::Unprefixed { missed, listing } => {
                let missed = missed.explanation();
                let listing = listing.explanation();
                match missed.strip_suffix(')') {
                    Some(missed) => format!("{missed}; {listing})"),
                    None => format!(" ({listing})"),
                }
            }
            _ => String::new(),
        }
    }
}

/// A domain-object reference that *did* resolve, but only via
/// [`rinx_ast::ObjectType::role_alias_candidates`]'s fallback — the
/// definition's own object type doesn't match the one the role asked for
/// (e.g. a `:exc:` role resolved against a `.. class::` definition, as
/// `CPython`'s `xmlrpc.client.rst` does with `Fault`). Deliberately not a
/// [`BrokenLink`]: the reference works and the build is never failed for it
/// (not even under `--strict-links`) — this only flags a source
/// inconsistency the author may want to clean up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectTypeMismatch {
    /// The qualified name the reference resolved against.
    pub name: String,
    /// Where the offending role was written, when known — see
    /// [`BrokenLink::span`].
    pub span: Option<Span>,
    /// The object type the role asked for (e.g. `exception`, from `:exc:`).
    pub requested_type: ObjectType,
    /// The object type the definition actually has (e.g. `class`).
    pub resolved_type: ObjectType,
}

impl ObjectTypeMismatch {
    /// What the author is told: the name, and both object types spelled with
    /// their domain, so the reader need not assume the two domains agree.
    #[must_use]
    pub fn message(&self) -> String {
        format!(
            "domain object '{}' referenced as '{}' but defined as '{}'",
            self.name,
            self.requested_type.domain_qualified_str(),
            self.resolved_type.domain_qualified_str(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::PyObjectType;

    fn link(kind: BrokenLinkKind, target: &str) -> BrokenLink {
        BrokenLink {
            kind,
            target: target.to_string(),
            span: None,
        }
    }

    #[test]
    fn test_an_unprefixed_link_is_what_it_missed_with_both_fixes() {
        // Given
        let unprefixed = |missed: BrokenLinkKind| BrokenLinkKind::Unprefixed {
            missed: Box::new(missed),
            listing: UnprefixedListing {
                found_in: vec![FoundElsewhere {
                    place: "the inventory 'python'".to_string(),
                    kind: "py:class".to_string(),
                }],
                how_to_prefix: "write 'python:dict'".to_string(),
                how_to_allow: Some("add 'py:class' to unprefixed_types in rinx.toml".to_string()),
            },
        };
        let fixes = "the inventory 'python' has it as py:class: write 'python:dict', or add \
                     'py:class' to unprefixed_types in rinx.toml)";
        let object = BrokenLinkKind::DomainObjectReference {
            object_type: ObjectType::Py(PyObjectType::Class),
            case_variants: Vec::new(),
        };

        // When / Then
        assert_eq!(
            link(unprefixed(object.clone()), "dict").message(),
            format!("broken domain object 'dict' (referenced as py:class; {fixes}")
        );
        assert_eq!(
            link(unprefixed(BrokenLinkKind::AnyReference), "dict").message(),
            format!("broken any reference 'dict' ({fixes}")
        );
        assert_eq!(unprefixed(object.clone()).code(), object.code());
        assert_eq!(unprefixed(object.clone()).subject(), object.subject());
        let contested = BrokenLinkKind::LinkIntoDocument {
            document: "a.md".to_string(),
        };
        assert_eq!(unprefixed(contested).files(), ["a.md"]);
    }

    #[test]
    fn test_subject_names_the_domain_a_domain_object_reference_missed() {
        // Given
        let kind = BrokenLinkKind::DomainObjectReference {
            object_type: ObjectType::Py(PyObjectType::Function),
            case_variants: Vec::new(),
        };

        // When / Then
        assert_eq!(
            kind.subject(),
            Some(DiagnosticSubject::DomainReference(Domain::Py))
        );
    }

    #[test]
    fn test_subject_puts_an_option_reference_in_the_std_domain() {
        // Given / When / Then
        assert_eq!(
            BrokenLinkKind::OptionReference {
                case_variants: Vec::new()
            }
            .subject(),
            Some(DiagnosticSubject::DomainReference(Domain::Std))
        );
    }

    #[test]
    fn test_subject_of_an_any_reference_is_any_domain() {
        // Given / When / Then
        assert_eq!(
            BrokenLinkKind::AnyReference.subject(),
            Some(DiagnosticSubject::AnyReference)
        );
    }

    #[test]
    fn test_a_wrong_path_is_a_broken_link_of_what_names_it() {
        // Given
        for (construct, missed) in [
            (PathConstruct::Doc, BrokenLinkKind::DocReference),
            (PathConstruct::Any, BrokenLinkKind::AnyReference),
            (PathConstruct::Link, BrokenLinkKind::LinkToPath),
        ] {
            let why = "write 'extdocs:/a'".to_string();

            // When
            let wrong = link(BrokenLinkKind::WrongPath { construct, why }, "a");

            // Then
            assert_eq!(wrong.kind.code(), missed.code());
            let message = wrong.message();
            assert!(message.contains(" (write 'extdocs:/a')"), "{message}");
        }
    }

    #[test]
    fn test_subject_of_an_unknown_inventory_names_it() {
        // Given
        let name = InventoryName::new("python").unwrap();

        // When / Then
        assert_eq!(
            BrokenLinkKind::UnknownInventory(name.clone()).subject(),
            Some(DiagnosticSubject::Inventory(name))
        );
    }

    #[test]
    fn test_subject_is_absent_for_ambiguous_and_label_references() {
        // Given — an ambiguity is a real finding, and labels and documents are
        // never an extension's to define
        let kinds = [
            BrokenLinkKind::Reference,
            BrokenLinkKind::DocReference,
            BrokenLinkKind::AmbiguousDomainObjectReference {
                object_type: ObjectType::Py(PyObjectType::Function),
                candidates: vec!["a.f".to_string(), "b.f".to_string()],
            },
        ];

        // When / Then
        for kind in kinds {
            assert_eq!(kind.subject(), None, "{kind:?}");
        }
    }

    #[test]
    fn test_a_broken_links_diagnostic_carries_its_subject() {
        // Given
        let broken = link(
            BrokenLinkKind::OptionReference {
                case_variants: Vec::new(),
            },
            "--verbose",
        );

        // When
        let diagnostic = rinx_ast::Reported::to_diagnostic(&broken);

        // Then
        assert_eq!(
            diagnostic.subject,
            Some(DiagnosticSubject::DomainReference(Domain::Std))
        );
    }

    #[test]
    fn test_message_names_the_kind_and_the_target() {
        // When / Then
        assert_eq!(
            link(BrokenLinkKind::Reference, "missing").message(),
            "broken ref 'missing'"
        );
        assert_eq!(
            link(BrokenLinkKind::DocReference, "../missing").message(),
            "broken doc reference '../missing'"
        );
    }

    #[test]
    fn test_message_names_the_requested_object_type() {
        // Given
        let kind = BrokenLinkKind::DomainObjectReference {
            object_type: ObjectType::Py(PyObjectType::Function),
            case_variants: Vec::new(),
        };

        // When / Then
        assert_eq!(
            link(kind, "f").message(),
            "broken domain object 'f' (referenced as py:function)"
        );
    }

    #[test]
    fn test_message_suggests_the_spellings_a_case_only_miss_meant() {
        // Given
        let kind = BrokenLinkKind::DomainObjectReference {
            object_type: ObjectType::C(rinx_ast::CObjectType::Function),
            case_variants: vec!["PyObject_MALLOC".to_string(), "PyObject_Malloc".to_string()],
        };

        // When / Then
        assert_eq!(
            link(kind, "pyobject_malloc").message(),
            "broken domain object 'pyobject_malloc' (referenced as c:function; did you mean \
             'PyObject_MALLOC' or 'PyObject_Malloc'?)"
        );
    }

    #[test]
    fn test_message_of_an_option_missed_by_case_suggests_its_spelling() {
        // Given
        let kind = BrokenLinkKind::OptionReference {
            case_variants: vec!["-X".to_string()],
        };

        // When / Then
        assert_eq!(
            link(kind, "-x").message(),
            "broken option '-x' (did you mean '-X'?)"
        );
    }

    #[test]
    fn test_message_lists_what_an_ambiguous_reference_matched() {
        // Given
        let object = BrokenLinkKind::AmbiguousDomainObjectReference {
            object_type: ObjectType::Py(PyObjectType::Function),
            candidates: vec!["a.f".to_string(), "b.f".to_string()],
        };
        let target = BrokenLinkKind::AmbiguousTarget {
            documents: vec!["a.rst".to_string(), "b.rst".to_string()],
        };

        // When / Then
        assert_eq!(
            link(object, "f").message(),
            "broken ambiguous domain object 'f' (referenced as py:function, matches a.f, b.f)"
        );
        assert_eq!(
            link(target, "setup").message(),
            "broken ambiguous target 'setup' (defined in a.rst and b.rst)"
        );
    }

    #[test]
    fn test_message_of_a_name_one_document_defines_twice_says_so() {
        // Given
        let target = BrokenLinkKind::AmbiguousTarget {
            documents: vec!["a.rst".to_string()],
        };

        // When / Then
        assert_eq!(
            link(target, "setup").message(),
            "broken ambiguous target 'setup' (defined more than once in a.rst)"
        );
    }

    #[test]
    fn test_a_broken_eqref_says_what_it_finds() {
        // Given
        let eqref = link(BrokenLinkKind::LatexEquationReference, "x");

        // When / Then
        assert_eq!(eqref.code(), DiagnosticCode::LinkBrokenEquation);
        assert_eq!(
            eqref.message(),
            "broken equation 'x' (\\eqref finds only a \\label of the same formula, on a line \
             with a \\tag or a number of its own; an equation that rinx numbers has none)"
        );
    }

    #[test]
    fn test_message_of_a_type_mismatch_names_both_types() {
        // Given
        let mismatch = ObjectTypeMismatch {
            name: "fault".to_string(),
            span: None,
            requested_type: ObjectType::Py(PyObjectType::Exception),
            resolved_type: ObjectType::Py(PyObjectType::Class),
        };

        // When / Then
        assert_eq!(
            mismatch.message(),
            "domain object 'fault' referenced as 'py:exception' but defined as 'py:class'"
        );
    }

    #[test]
    fn test_as_str_labels_each_simple_kind() {
        // Given the kinds that carry no payload
        let kinds = [
            (BrokenLinkKind::Reference, "ref"),
            (BrokenLinkKind::Hyperlink, "hyperlink"),
            (BrokenLinkKind::AnonymousReference, "anonymous reference"),
            (BrokenLinkKind::TermReference, "term"),
            (
                BrokenLinkKind::OptionReference {
                    case_variants: Vec::new(),
                },
                "option",
            ),
            (BrokenLinkKind::AnyReference, "any reference"),
            (BrokenLinkKind::DocReference, "doc reference"),
            (
                BrokenLinkKind::DocInInventory(InventoryName::new("python").unwrap()),
                "doc reference",
            ),
        ];

        // When / Then
        for (kind, expected) in kinds {
            assert_eq!(kind.as_str(), expected);
        }
    }

    #[test]
    fn test_as_str_labels_domain_object_kind() {
        // Given
        let kind = BrokenLinkKind::DomainObjectReference {
            object_type: ObjectType::Py(PyObjectType::Function),
            case_variants: Vec::new(),
        };

        // When
        let label = kind.as_str();

        // Then
        assert_eq!(label, "domain object");
    }

    #[test]
    fn test_as_str_labels_ambiguous_domain_object_kind() {
        // Given
        let kind = BrokenLinkKind::AmbiguousDomainObjectReference {
            object_type: ObjectType::Py(PyObjectType::Function),
            candidates: vec!["a.f".to_string(), "b.f".to_string()],
        };

        // When
        let label = kind.as_str();

        // Then
        assert_eq!(label, "ambiguous domain object");
    }

    #[test]
    fn test_unknown_inventory_has_its_own_code() {
        // Given
        let kind = BrokenLinkKind::UnknownInventory(InventoryName::new("nope").unwrap());

        // When / Then
        assert_eq!(kind.code(), DiagnosticCode::LinkUnknownInventory);
        assert_eq!(kind.as_str(), "reference into an undeclared inventory");
    }

    #[test]
    fn test_the_two_any_reference_kinds_have_codes_of_their_own() {
        // Given
        let broken = BrokenLinkKind::AnyReference;
        let ambiguous = BrokenLinkKind::AmbiguousAnyReference {
            candidates: vec![":py:func:`a.f`".to_string()],
        };

        // When / Then
        assert_eq!(broken.code(), DiagnosticCode::LinkBrokenAny);
        assert_eq!(ambiguous.code(), DiagnosticCode::LinkAmbiguousAny);
        assert_eq!(ambiguous.as_str(), "ambiguous any reference");
    }

    #[test]
    fn test_a_doc_reference_has_a_code_of_its_own() {
        // Given
        let kind = BrokenLinkKind::DocReference;

        // When / Then
        assert_eq!(kind.code(), DiagnosticCode::LinkBrokenDoc);
    }

    #[test]
    fn test_a_broken_markdown_link_says_what_it_missed() {
        // Given
        let candidates = || vec!["a".to_string(), "b".to_string()];
        let cases = [
            (
                BrokenLinkKind::Link,
                "link.broken-markdown",
                "broken link 'x' (no label, heading or anything else has this name)",
            ),
            (
                BrokenLinkKind::LinkToPath,
                "link.broken-markdown",
                "broken link 'x' (there is no such document or name; a file has to be in the \
                 library's downloads)",
            ),
            (
                BrokenLinkKind::LinkAboveSourceRoot,
                "link.broken-markdown",
                "broken link 'x' (the path leads above the source root, where no build reads a \
                 file)",
            ),
            (
                BrokenLinkKind::LinkToDocument,
                "link.broken-markdown",
                "broken link 'x' (there is no such document)",
            ),
            (
                BrokenLinkKind::LinkIntoDocument {
                    document: "a.md".to_string(),
                },
                "link.broken-markdown",
                "broken link 'x' (no heading or label of a.md has this name)",
            ),
            (
                BrokenLinkKind::AmbiguousLink {
                    candidates: candidates(),
                },
                "link.ambiguous-any",
                "broken ambiguous link 'x' (could be a or b)",
            ),
            (
                BrokenLinkKind::InventoryLink,
                "link.broken-inventory",
                "broken link 'x' (no inventory lists such a name)",
            ),
            (
                BrokenLinkKind::AmbiguousInventoryLink {
                    candidates: candidates(),
                },
                "link.ambiguous-inventory",
                "broken ambiguous link 'x' (could be a, b)",
            ),
        ];

        for (kind, code, message) in cases {
            // When
            let link = link(kind, "x");

            // Then
            assert_eq!(
                (link.code().as_str(), link.message().as_str()),
                (code, message)
            );
        }
    }

    #[test]
    fn test_subject_of_a_markdown_link_is_that_of_any() {
        // Given
        let searches_all = [
            BrokenLinkKind::Link,
            BrokenLinkKind::LinkToPath,
            BrokenLinkKind::InventoryLink,
        ];

        // When / Then — a document is one of this project's
        for kind in searches_all {
            assert_eq!(kind.subject(), Some(DiagnosticSubject::AnyReference));
        }
        assert_eq!(BrokenLinkKind::LinkToDocument.subject(), None);
    }

    #[test]
    fn test_files_are_the_documents_the_message_names() {
        // Given
        let a = "a.rst".to_string();
        let cases = [
            (
                BrokenLinkKind::AmbiguousTarget {
                    documents: vec![a.clone(), "b.rst".to_string()],
                },
                vec!["a.rst", "b.rst"],
            ),
            (
                BrokenLinkKind::LinkIntoDocument { document: a },
                vec!["a.rst"],
            ),
            (BrokenLinkKind::DocReference, vec![]),
        ];

        for (kind, expected) in cases {
            // When / Then
            assert_eq!(kind.files(), expected);
            assert!(
                expected
                    .iter()
                    .all(|file| kind.explanation().contains(file))
            );
        }
    }
}
