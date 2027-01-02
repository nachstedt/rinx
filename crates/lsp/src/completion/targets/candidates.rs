//! What a role's target may be completed with: every target of the kind the
//! role names, from each namespace of the project index and the other sites'
//! inventories, each with the spellings it might be written in.
//!
//! Nothing here decides whether a spelling resolves, nor which one to write:
//! that is the resolver's to say, asked by [`super::select`]. A candidate
//! only lists the spellings worth asking about — the shortest first, its
//! full spelling last.

use std::collections::BTreeSet;

use lsp_types::CompletionItemKind;
use rinx_ast::{
    CObjectType, InlineNode, InventoryFilter, InventorySelector, MarkdownTarget, ObjectType,
    PyObjectType, StdObjectType, resolve_from_document,
};
use rinx_entity::EntitySchema;
use rinx_index::{
    DefinitionKey, ExternalInventory, LABEL_TYPE, Label, NamesView, ProjectIndex, TERM_TYPE,
};
use rinx_renderer::{InventoryEntryTypes, inventory_entry_types};

use crate::completion::doc_name::{
    absolute_doc_name, absolute_path, relative_doc_name, relative_path,
};

/// One target a role's text may be completed with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Candidate<'a> {
    /// The spellings it might be written in, shortest first and in full last.
    pub forms: Vec<String>,
    /// How the editor marks it.
    pub kind: CompletionItemKind,
    pub origin: Origin,
    /// What it is, each with the document that defines it, since what it is called
    /// may lead to something else: `ext:setup` is also a label one can write. Empty
    /// for what belongs to no namespace.
    pub definitions: Vec<(DefinitionKey, &'a str)>,
}

/// Whose a candidate is, those that are offered first first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Origin {
    /// The document's own namespace, or what belongs to none.
    Own,
    OtherNamespace,
    /// Another site.
    Inventory,
}

/// What the document being completed in asks of the index: its path, to
/// name documents relative to it, and whether the author began a document
/// name with `/`, to name them from the source root.
pub(super) struct Asking<'a> {
    pub doc_path: &'a str,
    pub absolute: bool,
    /// What the author has written of the target.
    pub typed: &'a str,
}

/// Every candidate for the target of `reference` — a node standing for the
/// role being typed — under `schema`, from `index` and its inventories.
pub(super) fn candidates<'a>(
    reference: &InlineNode,
    index: &'a ProjectIndex,
    schema: &EntitySchema,
    asking: &Asking<'_>,
) -> Vec<Candidate<'a>> {
    let mut found = Vec::new();
    let selector = selector(reference);
    if selector.allows_local() {
        unnamespaced_candidates(reference, index, schema, asking, &mut found);
    }
    for namespace in searched_namespaces(index, asking.doc_path, selector) {
        namespace.candidates(reference, &mut found);
    }
    if let Some(entry_types) = inventory_entry_types(reference) {
        for inventory in &index.external_inventories {
            if selector_admits(selector, inventory) {
                inventory_candidates(inventory, &entry_types, selector, &mut found);
            }
        }
    }
    found
}

/// The candidates for `reference`'s kind of target that belong to no namespace.
fn unnamespaced_candidates(
    reference: &InlineNode,
    index: &ProjectIndex,
    schema: &EntitySchema,
    asking: &Asking<'_>,
    found: &mut Vec<Candidate<'_>>,
) {
    match reference {
        InlineNode::DocReference { .. } | InlineNode::AnyReference { .. } => {
            documents(index, asking, found);
        }
        InlineNode::EntityReference { role, .. } => {
            let Some(spec) = schema.role(role) else {
                return;
            };
            found.extend(
                index
                    .entities
                    .iter()
                    .filter(|(_, record)| spec.accepts(&record.type_name))
                    .map(|(id, _)| single(id.as_str(), CompletionItemKind::REFERENCE)),
            );
        }
        InlineNode::MarkdownLink(link) => link_targets(&link.target, index, asking, found),
        _ => {}
    }
}

/// A namespace a reference may lead into, and what it writes to get there.
struct SearchedNamespace<'a> {
    names: NamesView<'a>,
    origin: Origin,
    /// What may stand in front of its names.
    prefix: Option<&'a str>,
    /// Whether only a name of a listed type is found without the prefix.
    needs_listing: bool,
}

/// The namespaces that a reference with `selector` in the document at `doc_path`
/// may lead into. Which of their names it does find is for the resolver to say.
fn searched_namespaces<'a>(
    index: &'a ProjectIndex,
    doc_path: &str,
    selector: &InventorySelector,
) -> Vec<SearchedNamespace<'a>> {
    let own = index.names_seen_in(doc_path);
    let namespaces = index.names_by_namespace().map(|(namespace, _)| {
        let name = namespace.name();
        let origin = if own.is_of(namespace) {
            Origin::Own
        } else {
            Origin::OtherNamespace
        };
        let (is_searched, prefix) = match selector {
            InventorySelector::Any => (true, name),
            InventorySelector::ExternalOnly => (origin != Origin::Own, name),
            InventorySelector::Named(named) => (name == Some(named.as_str()), None),
        };
        is_searched.then(|| SearchedNamespace {
            names: index.names_seen_from(namespace),
            origin,
            prefix,
            needs_listing: origin != Origin::Own && *selector == InventorySelector::Any,
        })
    });
    namespaces.flatten().collect()
}

impl<'a> SearchedNamespace<'a> {
    /// The candidates this namespace has for `reference`'s kind of target.
    fn candidates(&self, reference: &InlineNode, found: &mut Vec<Candidate<'a>>) {
        match reference {
            InlineNode::Reference { .. } => self.labels(|_| true, found),
            InlineNode::TermReference { .. } => self.terms(found),
            InlineNode::NumberReference { .. } => {
                self.labels(|label| label.numref_target().is_some(), found);
            }
            InlineNode::EquationReference { .. } => self.equations(found),
            InlineNode::OptionReference { .. } => {
                self.domain_objects(|object_type| object_type == CMDOPTION, found);
            }
            InlineNode::DomainObjectReference { object_type, .. } => {
                let accepted = object_type.role_alias_candidates();
                self.domain_objects(|defined| accepted.contains(&defined), found);
            }
            InlineNode::AnyReference { .. } => self.every_name(found),
            InlineNode::MarkdownLink(link) => match link.target {
                MarkdownTarget::Name(_) => self.every_name(found),
                MarkdownTarget::Inventory(_) => self.listings(found),
                MarkdownTarget::Document(_) | MarkdownTarget::Path(_) | MarkdownTarget::File(_) => {
                }
            },
            _ => {}
        }
    }

    /// Everything of this namespace, each once: the `:name:` of an equation is
    /// its label too.
    fn every_name(&self, found: &mut Vec<Candidate<'a>>) {
        self.labels(|label| label.equation().is_none(), found);
        self.terms(found);
        self.equations(found);
        self.domain_objects(|_| true, found);
    }

    /// The candidate that is written in one of `forms` in this namespace and is one
    /// of `definitions`, which an inventory lists as `entry_types`. `None` if no
    /// reference can lead to it.
    fn candidate(
        &self,
        mut forms: Vec<String>,
        entry_types: &[&str],
        kind: CompletionItemKind,
        definitions: Vec<(DefinitionKey, &'a str)>,
    ) -> Option<Candidate<'a>> {
        let unprefixed_types = &self.names.index().unprefixed_types;
        let is_listed = entry_types.iter().any(|it| unprefixed_types.allows(it));
        // An own name needs the prefix only if another namespace can contest it.
        let takes_prefix = self.origin != Origin::Own || is_listed;
        match self.prefix {
            Some(prefix) if takes_prefix => {
                let prefixed: Vec<_> = forms.iter().map(|it| format!("{prefix}:{it}")).collect();
                forms.extend(prefixed);
            }
            None if self.needs_listing && !is_listed => return None,
            _ => {}
        }
        Some(Candidate {
            forms,
            kind,
            origin: self.origin,
            definitions,
        })
    }

    /// Every label that `is_meant`, as a `:ref:` names it.
    fn labels(&self, is_meant: impl Fn(Label<'a>) -> bool, found: &mut Vec<Candidate<'a>>) {
        let labels = self.names.own_labels().filter(|label| is_meant(*label));
        found.extend(labels.filter_map(|label| {
            self.candidate(
                vec![label.name().as_str().to_string()],
                &[LABEL_TYPE],
                CompletionItemKind::REFERENCE,
                label_definitions(label),
            )
        }));
    }

    /// Every glossary term.
    fn terms(&self, found: &mut Vec<Candidate<'a>>) {
        found.extend(self.names.own_terms().filter_map(|(term, location)| {
            self.candidate(
                vec![term.as_str().to_string()],
                &[TERM_TYPE],
                CompletionItemKind::TEXT,
                vec![(DefinitionKey::Term(term.clone()), &location.doc_path)],
            )
        }));
    }

    /// Every labelled equation.
    fn equations(&self, found: &mut Vec<Candidate<'a>>) {
        let labels = self.names.own_equation_labels();
        let located = labels.filter_map(|label| Some((label, self.names.own_equation(label)?)));
        found.extend(located.filter_map(|(label, location)| {
            // By its `:name:` it is found as a label too.
            let entry_types: &[&str] = if location.is_labelled_by_name {
                &[LABEL_TYPE]
            } else {
                &[]
            };
            self.candidate(
                vec![label.as_str().to_string()],
                entry_types,
                CompletionItemKind::REFERENCE,
                vec![(DefinitionKey::Equation(label.clone()), &location.doc_path)],
            )
        }));
    }

    /// Every domain object one of whose types `accepts`, spelled as its
    /// definition spelled it.
    fn domain_objects(&self, accepts: impl Fn(ObjectType) -> bool, found: &mut Vec<Candidate<'a>>) {
        for (name, types) in self.names.own_objects() {
            let accepted = types.iter().filter(|(defined, _)| accepts(**defined));
            let (types, definitions): (Vec<_>, Vec<_>) = accepted
                .map(|(object_type, doc_path)| {
                    let key = DefinitionKey::Object(*object_type, name.clone());
                    (*object_type, (key, doc_path.as_str()))
                })
                .unzip();
            let Some(object_type) = types.first().copied() else {
                continue;
            };
            let entry_types: Vec<_> = types.iter().map(ObjectType::domain_qualified_str).collect();
            let entry_types: Vec<_> = entry_types.iter().map(AsRef::as_ref).collect();
            found.extend(self.candidate(
                object_forms(object_type, name.as_str()),
                &entry_types,
                object_kind(object_type),
                definitions,
            ));
        }
    }

    /// Everything an `inv:` link may name here, as it does in an inventory. The
    /// own names and those of a namespace without a name need no such link, or
    /// have none.
    fn listings(&self, found: &mut Vec<Candidate<'a>>) {
        let Some(namespace) = self.prefix.filter(|_| self.origin != Origin::Own) else {
            return;
        };
        let mut add = |entry_type: &str, name: &str, kind, definitions| {
            found.push(Candidate {
                forms: listing_forms(namespace, entry_type, name),
                kind,
                origin: self.origin,
                definitions,
            });
        };
        for label in self.names.own_labels() {
            let kind = CompletionItemKind::REFERENCE;
            add(
                LABEL_TYPE,
                label.name().as_str(),
                kind,
                label_definitions(label),
            );
        }
        for (term, location) in self.names.own_terms() {
            let kind = CompletionItemKind::TEXT;
            let key = DefinitionKey::Term(term.clone());
            add(
                TERM_TYPE,
                term.as_str(),
                kind,
                vec![(key, &location.doc_path)],
            );
        }
        for (name, types) in self.names.own_objects() {
            for (object_type, doc_path) in types {
                let kind = object_kind(*object_type);
                let entry_type = object_type.domain_qualified_str();
                let key = DefinitionKey::Object(*object_type, name.clone());
                add(&entry_type, name.as_str(), kind, vec![(key, doc_path)]);
            }
        }
    }
}

/// What a reference to `label` may say it leads to: the `:name:` of an equation is
/// shown as the equation by some.
fn label_definitions(label: Label<'_>) -> Vec<(DefinitionKey, &str)> {
    let mut definitions = vec![(label.definition(), label.doc_path())];
    if label.equation().is_some() {
        let equation = DefinitionKey::Equation(label.name().clone());
        definitions.push((equation, label.doc_path()));
    }
    definitions
}

const CMDOPTION: ObjectType = ObjectType::Std(StdObjectType::Cmdoption);

/// The path of every document.
fn document_names(index: &ProjectIndex) -> BTreeSet<&String> {
    let titled = index.document_titles.keys();
    index.documents.iter().chain(titled).collect()
}

/// Every document a path in the asking one leads to, named as it reads it: one of
/// another module with the name of that.
fn documents(index: &ProjectIndex, asking: &Asking<'_>, found: &mut Vec<Candidate<'_>>) {
    found.extend(document_names(index).into_iter().filter_map(|target| {
        let is_near = index.written_in(asking.doc_path).is_near(target);
        let name = if asking.absolute || !is_near {
            absolute_doc_name(index.written_in(asking.doc_path), target)?
        } else {
            relative_doc_name(asking.doc_path, target)
        };
        Some(single(&name, CompletionItemKind::FILE))
    }));
}

/// What a link of Markdown whose destination is of the kind of `target` may name
/// that belongs to no namespace. A file is not in the index.
fn link_targets(
    target: &MarkdownTarget,
    index: &ProjectIndex,
    asking: &Asking<'_>,
    found: &mut Vec<Candidate<'_>>,
) {
    match target {
        MarkdownTarget::Name(_) => slugs(index, asking.doc_path, "", found),
        MarkdownTarget::Document(_) | MarkdownTarget::Path(_) => {
            if let Some((path, _)) = asking.typed.split_once('#') {
                if let Ok(named) = resolve_from_document(path, index.written_in(asking.doc_path))
                    && let Some(document) = index.find_document(&named.to_string_lossy())
                {
                    let before = format!("{path}#");
                    slugs(index, document, &before, found);
                    labels_of(index, document, &before, found);
                }
            } else {
                document_paths(index, asking, found);
            }
        }
        MarkdownTarget::Inventory(_) => listings(index, found),
        MarkdownTarget::File(_) => {}
    }
}

/// The slug of every heading of the document at `doc_path`, behind `before`.
fn slugs(index: &ProjectIndex, doc_path: &str, before: &str, found: &mut Vec<Candidate<'_>>) {
    let slugs = index.heading_slugs.get(doc_path).into_iter().flatten();
    found.extend(
        slugs.map(|(slug, _)| single(&format!("{before}{slug}"), CompletionItemKind::REFERENCE)),
    );
}

/// Every label of the document at `doc_path`, behind `before`, that is no slug of
/// it too.
fn labels_of(index: &ProjectIndex, doc_path: &str, before: &str, found: &mut Vec<Candidate<'_>>) {
    let slugs = index.heading_slugs.get(doc_path);
    let is_slug = |name: &str| slugs.is_some_and(|slugs| slugs.contains_key(name));
    let labels = index.names_seen_in(doc_path).own_labels();
    let labels = labels.filter(|label| label.doc_path() == doc_path);
    let names = labels.map(|label| label.name().as_str());
    found.extend(
        names
            .filter(|name| !is_slug(name))
            .map(|name| single(&format!("{before}{name}"), CompletionItemKind::REFERENCE)),
    );
}

/// Every document a path in the asking one leads to, by the path of its file,
/// as a link names it.
fn document_paths(index: &ProjectIndex, asking: &Asking<'_>, found: &mut Vec<Candidate<'_>>) {
    found.extend(document_names(index).into_iter().filter_map(|target| {
        let is_near = index.written_in(asking.doc_path).is_near(target);
        let path = if asking.absolute || !is_near {
            absolute_path(index.written_in(asking.doc_path), target)?
        } else {
            relative_path(asking.doc_path, target)
        };
        Some(single(&path, CompletionItemKind::FILE))
    }));
}

/// Every listing of the inventories: by its inventory and name, and with its
/// type, which tells it from another of that name.
fn listings(index: &ProjectIndex, found: &mut Vec<Candidate<'_>>) {
    for inventory in &index.external_inventories {
        let site = inventory.name.as_str();
        for (entry_type, targets) in &inventory.targets {
            for target in targets.values().flatten() {
                found.push(Candidate {
                    forms: listing_forms(site, entry_type.as_str(), &target.name),
                    kind: entry_kind(entry_type.as_str()),
                    origin: Origin::Inventory,
                    definitions: Vec::new(),
                });
            }
        }
    }
}

/// The spellings of `name` of `entry_type` in the inventory or namespace `site`,
/// behind `inv:`.
fn listing_forms(site: &str, entry_type: &str, name: &str) -> Vec<String> {
    let listing = InventoryFilter::for_listing(site, entry_type, name).to_string();
    let full = listing.strip_prefix("inv:").unwrap_or(&listing);
    let name = full.split_once('#').map_or("", |(_, name)| name);
    vec![format!("{site}#{name}"), full.to_string()]
}

/// The candidates `inventory` lists among `entry_types`. A target is spelled
/// as written, then — unless the role names this inventory itself — behind
/// the inventory's name, which reaches it past an earlier inventory listing
/// the same name.
fn inventory_candidates(
    inventory: &ExternalInventory,
    entry_types: &InventoryEntryTypes,
    selector: &InventorySelector,
    found: &mut Vec<Candidate<'_>>,
) {
    for (entry_type, targets) in &inventory.targets {
        let listed = match entry_types {
            InventoryEntryTypes::Every => true,
            InventoryEntryTypes::Listed(types) => types.iter().any(|t| t == entry_type.as_str()),
        };
        if !listed {
            continue;
        }
        let kind = entry_kind(entry_type.as_str());
        for target in targets.values().flatten() {
            let mut forms = written_forms(entry_type.as_str(), &target.name);
            if !matches!(selector, InventorySelector::Named(_)) {
                forms.push(format!("{}:{}", inventory.name.as_str(), target.name));
            }
            found.push(Candidate {
                forms,
                kind,
                origin: Origin::Inventory,
                definitions: Vec::new(),
            });
        }
    }
}

/// The spellings a target of `entry_type` named `name` might be written in.
fn written_forms(entry_type: &str, name: &str) -> Vec<String> {
    match entry_type {
        "std:cmdoption" => option_forms(name),
        "std:label" | "std:doc" | "std:term" => vec![name.to_string()],
        _ => dotted_suffixes(name),
    }
}

/// The spellings an object of `object_type` spelled `spelled` might be
/// written in.
fn object_forms(object_type: ObjectType, spelled: &str) -> Vec<String> {
    if object_type == CMDOPTION {
        option_forms(spelled)
    } else {
        dotted_suffixes(spelled)
    }
}

/// `name` and each of its dotted suffixes, shortest first: `run`,
/// `Runner.run`, `pkg.Runner.run`.
fn dotted_suffixes(name: &str) -> Vec<String> {
    let mut forms: Vec<String> = name
        .match_indices('.')
        .map(|(at, _)| name[at + 1..].to_string())
        .filter(|suffix| !suffix.is_empty())
        .rev()
        .collect();
    forms.push(name.to_string());
    forms
}

/// The spellings of an option indexed as `program.option`: the option alone,
/// for where the program is the ambient one, then the two words an
/// `:option:` names another program's option with — for each `.` the name
/// could split at, since a program's name may hold one too.
fn option_forms(qualified: &str) -> Vec<String> {
    let mut bare = Vec::new();
    let mut with_program = Vec::new();
    for (at, _) in qualified.match_indices('.') {
        let (program, option) = (&qualified[..at], &qualified[at + 1..]);
        if !program.is_empty() && !option.is_empty() {
            bare.push(option.to_string());
            with_program.push(format!("{program} {option}"));
        }
    }
    bare.reverse();
    bare.extend(with_program);
    bare.push(qualified.to_string());
    bare
}

/// A candidate with one spelling.
fn single<'a>(name: &str, kind: CompletionItemKind) -> Candidate<'a> {
    Candidate {
        forms: vec![name.to_string()],
        kind,
        origin: Origin::Own,
        definitions: Vec::new(),
    }
}

/// Where `reference` may look its target up: this site, the inventories, or
/// one of them.
fn selector(reference: &InlineNode) -> &InventorySelector {
    match reference {
        InlineNode::Reference { inventory, .. }
        | InlineNode::DocReference { inventory, .. }
        | InlineNode::TermReference { inventory, .. }
        | InlineNode::OptionReference { inventory, .. }
        | InlineNode::DomainObjectReference { inventory, .. }
        | InlineNode::AnyReference { inventory, .. } => inventory,
        _ => &InventorySelector::Any,
    }
}

/// Whether `selector` lets a reference reach into `inventory`.
fn selector_admits(selector: &InventorySelector, inventory: &ExternalInventory) -> bool {
    match selector {
        InventorySelector::Named(name) => &inventory.name == name,
        InventorySelector::Any | InventorySelector::ExternalOnly => true,
    }
}

/// How the editor marks an object of `object_type`.
fn object_kind(object_type: ObjectType) -> CompletionItemKind {
    match object_type {
        ObjectType::Py(PyObjectType::Function) | ObjectType::C(CObjectType::Function) => {
            CompletionItemKind::FUNCTION
        }
        ObjectType::Py(PyObjectType::Method) => CompletionItemKind::METHOD,
        ObjectType::Py(PyObjectType::Class | PyObjectType::Exception) => CompletionItemKind::CLASS,
        ObjectType::Py(PyObjectType::Module) => CompletionItemKind::MODULE,
        ObjectType::Py(PyObjectType::Data) => CompletionItemKind::VARIABLE,
        ObjectType::Py(PyObjectType::Attribute) | ObjectType::C(CObjectType::Member) => {
            CompletionItemKind::FIELD
        }
        ObjectType::C(CObjectType::Macro) => CompletionItemKind::CONSTANT,
        ObjectType::C(CObjectType::Struct | CObjectType::Union) => CompletionItemKind::STRUCT,
        ObjectType::C(CObjectType::Type) => CompletionItemKind::TYPE_PARAMETER,
        ObjectType::Std(StdObjectType::Cmdoption) => CompletionItemKind::PROPERTY,
    }
}

/// How the editor marks an inventory entry of `entry_type`.
fn entry_kind(entry_type: &str) -> CompletionItemKind {
    match entry_type {
        "std:doc" => CompletionItemKind::FILE,
        "std:term" => CompletionItemKind::TEXT,
        "std:cmdoption" => CompletionItemKind::PROPERTY,
        "py:function" | "c:function" => CompletionItemKind::FUNCTION,
        "py:method" => CompletionItemKind::METHOD,
        "py:class" | "py:exception" => CompletionItemKind::CLASS,
        "py:module" => CompletionItemKind::MODULE,
        "py:attribute" | "py:property" | "c:member" => CompletionItemKind::FIELD,
        _ => CompletionItemKind::REFERENCE,
    }
}

#[cfg(test)]
mod tests;
