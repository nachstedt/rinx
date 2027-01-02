//! The project-wide index: a global symbol table (`ProjectIndex`) built from
//! all documents in a project — cross-reference targets, document titles, the
//! toctree graph and each document's section outline, glossary terms, domain objects,
//! numbered equations, general-index entries, and the other sites' inventories
//! it links into. Pure data, no indexing/traversal logic — see
//! `rinx_analyzer` for how a `ProjectIndex` gets built. The exceptions are how a
//! document's own hyperlink targets answer its references (`hyperlink_target`,
//! `anonymous_links`) and in which order a toctree lists what a page holds
//! (`page_toc`), which the analyzer and the renderer must agree on.

mod aliased_target;
mod ambiguous_definitions;
mod contested_names;
mod defined_names;
mod definition_sites;
mod document_outline;
mod domain_index;
mod element_numbering;
mod entity_fields;
mod entity_record;
mod entity_subject;
mod entity_update_history;
mod entity_update_record;
mod equation_location;
mod external_inventory;
mod gen_index_entry;
mod href;
mod hyperlink_target;
mod label;
mod linked_heading;
mod module_entry;
mod name_lookup;
mod names_view;
mod page_toc;
mod project_index;
mod section_numbers;
mod special_page;
mod term_location;
mod term_lookup;
#[cfg(test)]
mod test_support;
mod unprefixed_types;

pub use aliased_target::AliasedTarget;
pub use ambiguous_definitions::AmbiguousDefinitions;
pub use contested_names::ContestedName;
pub use defined_names::{DefinedNames, NamesByNamespace};
pub use definition_sites::{DefinitionKey, DefinitionSite, DefinitionSites, NameRange};
pub use document_outline::{
    DocumentOutline, DocumentToctree, OutlineSection, ToctreeParent, ToctreePlace,
};
pub use domain_index::{DomainIndex, UnknownDomainIndex};
pub use element_numbering::{
    DEFAULT_NUMFIG_SECNUM_DEPTH, ElementNumbers, NumberingStep, NumrefSubject, NumrefTarget,
    join_number,
};
pub use entity_fields::{EntityFields, OwnFields, ShownAttribute, ShownLinks};
pub use entity_record::EntityRecord;
pub use entity_subject::EntitySubject;
pub use entity_update_history::{
    AppliedFieldUpdate, AppliedRelationUpdate, AttributeFieldHistory, EntityFieldHistory,
    RelationFieldHistory,
};
pub use entity_update_record::EntityUpdateRecord;
pub use equation_location::EquationLocation;
pub use external_inventory::{ExternalInventory, ExternalTarget, name_shared_with_inventory};
pub use gen_index_entry::{GenIndexEntry, GenIndexRedirect, GenIndexRedirectKind};
pub use href::{page_path, relative_doc_href, relative_href, relocated_uri};
pub use hyperlink_target::DocumentHyperlinkTargets;
pub use label::{LABEL_TYPE, Label};
pub use linked_heading::LinkedHeading;
pub use module_entry::ModuleEntry;
pub use name_lookup::{BehindPrefix, NameLookup, SearchStep};
pub use names_view::NamesView;
pub use page_toc::TocItem;
pub use project_index::ProjectIndex;
pub use section_numbers::DocumentNumbers;
pub use special_page::{SEARCH_PAGE, SpecialPage};
pub use term_location::TermLocation;
pub use term_lookup::{TERM_TYPE, TermLookup};
pub use unprefixed_types::{
    InvalidUnprefixedEntry, UnknownUnprefixedTypes, UnprefixedEntry, UnprefixedTypes,
};
