//! Cross-reference resolution against the [`rinx_index::ProjectIndex`].
//!
//! [`domain_object`] resolves domain-object roles (`:py:func:`, `:c:struct:`,
//! …) through the scope tiers and object-type aliasing Sphinx's domains
//! define; [`option`] resolves `:option:` roles, whose search has neither (see
//! its doc comment); [`document`] resolves a document name, for `:doc:` and
//! `:any:` alike; [`any`] resolves `:any:` by asking all three, and the index,
//! about every kind of target at once. The first two are built once per page,
//! and all are read from [`crate::blocks`] and [`crate::inline`] alike, which
//! is why they live here rather than inside either tree. [`case_folded`] is
//! what the first two consult once a reference has missed, to tell its author
//! the name differs only in case. [`search`] is the order in which all of them
//! but the document go through the namespaces of the site and the inventories,
//! and what they report when another namespace has the name. [`markdown_link`] resolves the links of
//! Markdown, through [`any`] and through [`link_places`], which finds a heading
//! by its slug or id.

mod any;
mod case_folded;
mod document;
mod domain_object;
mod entity;
mod external;
mod label;
mod link_places;
mod markdown_link;
mod option;
mod search;

pub(crate) use any::{AnyHit, AnyResolution, AnyResolver, WrittenAt};
pub(crate) use document::{resolve_document, unless_path_fault};
pub(crate) use domain_object::{DomainObjectResolution, DomainObjectResolver};
pub(crate) use entity::{EntityResolution, EntityResolver};
pub(crate) use external::{
    DOC_ENTRY_TYPE, ExternalHit, external_entry_types, resolve_external, resolve_external_link,
    unless_unprefixed, unresolved_kind,
};
pub use external::{InventoryEntryTypes, inventory_entry_types};
pub(crate) use label::{LabelResolution, ambiguous, full_name_of_label, label_href, resolve_label};
pub(crate) use link_places::{LinkPlace, LinkPlaces};
pub(crate) use markdown_link::{LinkedThing, MarkdownLinkResolver};
pub(crate) use option::{OptionResolution, OptionResolver};
pub(crate) use search::{
    Found, FullName, Lookup, search, unless_in_another_namespace, way_by_role, without_prefix,
};
