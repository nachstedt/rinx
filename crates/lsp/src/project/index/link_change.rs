//! Whether every link of a project still leads where it did after some of its
//! documents changed, as a rename has to leave them.
//!
//! What a name leads to is a question of many kinds: a link of Markdown finds
//! headings before labels, `any` finds whatever has the name, a name that two
//! things have finds nothing. None of it is decided here: the project is folded
//! once more with the changed documents, and each use resolved against both.

use std::collections::BTreeMap;
use std::path::PathBuf;

use rayon::prelude::*;
use rinx_ast::Span;
use rinx_index::{DefinitionKey, ExternalInventory};
use rinx_renderer::{Destination, ReferenceTarget};

use super::super::references::{Lead, Resolution, UseTarget, leads, span_file};
use super::{DefinitionLocation, Definitions, IndexedDocument, Project, fold_documents};

/// How many lines below a label its own title may stand: past another label or
/// a blank line.
const LINES_TO_TITLE: u32 = 2;

/// A definition's name before and after a change.
#[derive(Debug, Clone, Copy)]
pub struct LinkChange<'k> {
    /// The document that has it. One of another namespace may have the name too.
    pub doc_path: &'k str,
    pub old: &'k DefinitionKey,
    pub new: &'k DefinitionKey,
}

/// A link that no longer leads where it did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedLink {
    /// The file it is written in, or `None` for a prolog or an epilog.
    pub path: Option<PathBuf>,
    pub line: u32,
    /// What it led to, `None` if it led nowhere.
    pub before: Option<String>,
    /// What it would lead to, `None` for nowhere.
    pub after: Option<String>,
    /// Whether that is what was renamed. If not, and it led nowhere, the old name
    /// was defined more than once, and now leads to the definition that is left.
    pub leads_to_renamed: bool,
}

impl Project {
    /// The first link of the project that would lead somewhere else with
    /// `changed` in place of its documents of these names, where `renames`
    /// say which definitions, all of one name, have another in them. The project itself stays as
    /// it is.
    pub fn link_changed_by(
        &mut self,
        changed: BTreeMap<String, IndexedDocument>,
        renames: &[LinkChange<'_>],
    ) -> Option<ChangedLink> {
        // Folded before the documents are exchanged.
        let external = self.project_index().external_inventories.clone();
        let mut originals = BTreeMap::new();
        for (doc_path, document) in changed {
            if let Some(recorded) = self.documents.get_mut(&doc_path) {
                originals.insert(doc_path, std::mem::replace(recorded, document));
            }
        }
        let found = self.link_changed_since(&originals, renames, external);
        self.documents.extend(originals);
        found
    }

    /// The first link that leads somewhere else now than it did in the project's
    /// fold, which was made when `originals` were its documents of these names.
    fn link_changed_since(
        &self,
        originals: &BTreeMap<String, IndexedDocument>,
        renames: &[LinkChange<'_>],
        mut external: Vec<ExternalInventory>,
    ) -> Option<ChangedLink> {
        let mut fold = None;
        let (root_doc, config) = (self.root_doc(), self.site_config());
        let after = fold_documents(
            &mut fold,
            &self.documents,
            &self.model,
            &mut external,
            root_doc,
        );
        let source_root = self.model.source_root.as_path();
        let resolution = |index| Resolution {
            index,
            config: &config,
            schema: &self.model.settings.parse.schema,
            source_root,
        };
        let before = resolution(&self.fold.as_ref()?.index);
        let after = resolution(&after.index);
        let comparison = Comparison {
            renames,
            originals: Definitions {
                documents: originals,
                source_root,
            },
            current: self.definitions(),
        };
        self.documents
            .par_iter()
            .find_map_first(|(doc_path, document)| {
                let original = originals.get(doc_path).unwrap_or(document);
                let old = leads(doc_path, &original.path, &original.uses, &before);
                let new = leads(doc_path, &document.path, &document.uses, &after);
                let (span, old, new) = comparison.first_changed(&old, &new)?;
                Some(ChangedLink {
                    path: span_file(span, &original.path, &original.uses, source_root),
                    line: span.start.line,
                    before: old.map(described),
                    after: new.map(described),
                    leads_to_renamed: new.is_some_and(|new| comparison.is_renamed(new)),
                })
            })
    }
}

/// What tells whether two targets are the same, before and after a change.
struct Comparison<'a> {
    /// The new names of what one name defines.
    renames: &'a [LinkChange<'a>],
    /// Where the documents that changed defined things before.
    originals: Definitions<'a>,
    /// Where every document defines them now.
    current: Definitions<'a>,
}

/// Where a use is, and what it led to and leads to where that differs.
type Changed<'l> = (
    Span,
    Option<&'l ReferenceTarget>,
    Option<&'l ReferenceTarget>,
);

impl Comparison<'_> {
    /// The first of the uses `before`, which are those `after` unless something
    /// written is no use any more, that leads somewhere else.
    fn first_changed<'l>(&self, before: &'l [Lead], after: &'l [Lead]) -> Option<Changed<'l>> {
        for index in 0..before.len().max(after.len()) {
            let (old, new) = (before.get(index), after.get(index));
            let targets = |lead: Option<&'l Lead>| lead.map_or(&[][..], |lead| &lead.targets);
            let (old_targets, new_targets) = (targets(old), targets(new));
            let is_same = old_targets.len() == new_targets.len()
                && old_targets
                    .iter()
                    .zip(new_targets)
                    .all(|(old, new)| self.is_same(old, new));
            if !is_same {
                let span = old.or(new)?.span;
                return Some((span, old_targets.first(), new_targets.first()));
            }
        }
        None
    }

    /// Whether `after` is one of the definitions with a new name.
    fn is_renamed(&self, after: &ReferenceTarget) -> bool {
        UseTarget::of(after).is_some_and(|target| {
            self.renames.iter().any(|rename| {
                rename.doc_path == target.doc_path && target.definition.as_ref() == Some(rename.new)
            })
        })
    }

    /// Whether `before` and `after` are one place. The label of a section and
    /// the section are.
    fn is_same(&self, before: &ReferenceTarget, after: &ReferenceTarget) -> bool {
        let (Some(old), Some(new)) = (UseTarget::of(before), UseTarget::of(after)) else {
            return before.destination == after.destination;
        };
        if old.doc_path != new.doc_path {
            return false;
        }
        let (Some(old_key), Some(new_key)) = (&old.definition, &new.definition) else {
            return old.definition == new.definition && before.destination == after.destination;
        };
        let here = || self.renames.iter().filter(|it| it.doc_path == old.doc_path);
        let is_new = |key| here().any(|rename| rename.new == key);
        let is_renamed = here().any(|rename| rename.old == old_key);
        // A link that wrote the id of a named equation finds its label, and one
        // that writes the name the equation: one thing.
        if old_key == new_key && !is_renamed || is_renamed && is_new(new_key) {
            return true;
        }
        let (section, label) = match (old_key, new_key) {
            (DefinitionKey::Section(_), key) if is_new(key) => (
                self.site_before(&old),
                self.current.site(&new.doc_path, key),
            ),
            (_, DefinitionKey::Section(_)) if is_renamed => (
                self.current.site(&new.doc_path, new_key),
                self.site_before(&old),
            ),
            _ => return false,
        };
        let (Some(section), Some(label)) = (section, label) else {
            return false;
        };
        let between = section.start.line.checked_sub(label.start.line);
        before.title == after.title
            && section.path == label.path
            && between.is_some_and(|lines| lines <= LINES_TO_TITLE)
    }

    /// Where `target` was defined before the change.
    fn site_before(&self, target: &UseTarget) -> Option<DefinitionLocation> {
        let key = target.definition.as_ref()?;
        self.originals
            .site(&target.doc_path, key)
            .or_else(|| self.current.site(&target.doc_path, key))
    }
}

/// What `target` is, for a message.
fn described(target: &ReferenceTarget) -> String {
    let kind = match (&target.entity, &target.definition, &target.destination) {
        (_, _, Destination::External { site, .. }) => {
            return format!("'{}' {site}", target.title);
        }
        (_, _, Destination::GeneratedPage { .. }) => "the page",
        (Some(_), ..) | (_, Some(DefinitionKey::Entity(_)), _) => "the entity",
        (_, Some(DefinitionKey::Section(_)), _) => "the heading",
        (_, Some(DefinitionKey::Term(_)), _) => "the glossary term",
        (_, Some(DefinitionKey::Equation(_)), _) => "equation",
        (_, Some(DefinitionKey::Label(name)), _) => {
            return format!("the label '{}'", name.as_str());
        }
        (_, Some(DefinitionKey::Object(kind, name)), _) => {
            return format!("the {} '{}'", kind.as_str(), name.as_str());
        }
        (None, None, Destination::Document { .. }) => "the document",
    };
    format!("{kind} '{}'", target.title)
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;

    use rinx_ast::TargetName;

    fn label(name: &str) -> DefinitionKey {
        DefinitionKey::Label(TargetName::new(name))
    }

    fn document(doc_path: &str, text: &str) -> IndexedDocument {
        let parsed = rinx_parser::parse(doc_path, text, &rinx_parser::ParseCtx::default());
        let path = PathBuf::from("/work/docs").join(doc_path);
        IndexedDocument::of(
            path,
            &parsed.document,
            &parsed.source_map,
            &crate::files::FileReads::default(),
            &crate::project::ProjectModel::folder(PathBuf::from("/work/docs")),
        )
    }

    /// The link that changes when `after` takes the place of `before` in a
    /// project that has a label `b` elsewhere, with the label `a` called `new`.
    fn changed(before: &str, after: &str, new: &str) -> Option<ChangedLink> {
        let mut project = folder();
        project.record("a.md".to_string(), document("a.md", before));
        project.record(
            "b.md".to_string(),
            document(
                "b.md",
                "(b)=
# B
",
            ),
        );
        let documents = BTreeMap::from([("a.md".to_string(), document("a.md", after))]);
        let (old, new) = (label("a"), label(new));
        let change = LinkChange {
            doc_path: "a.md",
            old: &old,
            new: &new,
        };
        let found = project.link_changed_by(documents, &[change]);
        // The project is what it was.
        assert_eq!(project.documents["a.md"], document("a.md", before));
        found
    }

    #[test]
    fn test_links_that_lead_to_the_renamed_label_or_its_own_title_do_not_change() {
        // When / Then
        assert_eq!(
            changed(
                "(a)=
# T

[](#a)
",
                "(c)=
# T

[](#c)
",
                "c"
            ),
            None
        );
        assert_eq!(
            changed(
                "(a)=
# T

[](#t)
",
                "(t)=
# T

[](#t)
",
                "t"
            ),
            None
        );
    }

    #[test]
    fn test_a_link_that_leads_to_another_place_is_found_with_what_it_led_to() {
        // Given
        let heading = "(a)=
Text

# T

[](#t)
";
        let broken = "(a)=
# T

{ref}`c`
";

        // When
        let taken = changed(heading, &heading.replace("(a)", "(t)"), "t").expect("a link");
        let made = changed(broken, &broken.replace("(a)", "(c)"), "c").expect("a link");
        let lost = changed(
            "(a)=
# T

{ref}`b`
",
            "(b)=
# T

{ref}`b`
",
            "b",
        );

        // Then
        assert_eq!(
            (taken.line, taken.before.as_deref()),
            (6, Some("the heading 'T'"))
        );
        assert_eq!((made.line, made.before), (4, None));
        assert_eq!(made.after.as_deref(), Some("the label 'c'"));
        assert!(made.leads_to_renamed && taken.leads_to_renamed);
        let lost = lost.expect("a link");
        assert!(!lost.leads_to_renamed);
        assert_eq!(
            (lost.before.as_deref(), lost.after),
            (Some("the label 'b'"), None)
        );
    }
}
