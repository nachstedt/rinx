//! What the server knows about the workspace beyond the open documents: its
//! projects, and each project's documents and index (ADR-038 §2, §3).
//!
//! [`discover`] finds a workspace folder's projects — one per `conf.py`, and
//! the folder itself for what lies under none — with each one's
//! [`model`], read for a Sphinx project by [`sphinx_conf`] — or, where the
//! workspace allows it, run by [`conf_eval`] — and matched
//! against its files by [`source_suffix`] and [`exclusion`], its Markdown settings converted
//! by [`myst_conf`], its entity schema converted from its
//! sphinx-needs configuration by [`needs`] (reading `conf.py`'s literals
//! through [`python_value`]). [`scan`] parses and analyses their
//! documents in parallel when the server starts, and [`index`] keeps one
//! analysis per document and folds them into the project's index — beside
//! which [`references`] keeps what each document uses and [`symbols`] what it
//! defines, as a workspace search lists it, and [`constructs`] what it wrote
//! that this build does not support.

mod bazel_manifest;
mod build_file;
mod compatibility_links;
mod conf_eval;
mod conf_facts;
mod conf_source;
mod constructs;
mod declarations;
mod dependency_fix;
mod discover;
mod exclusion;
mod extension_profile;
mod index;
mod intersphinx;
mod inventories;
mod known_items;
mod left_out_settings;
mod model;
mod myst_conf;
mod needs;
mod python_value;
mod references;
mod scan;
mod source_suffix;
mod sphinx_conf;
mod strictness;
mod symbols;
mod unread_markdown;

pub use bazel_manifest::{BazelGrant, BazelRoots, read_bazel_projects};
pub use build_file::{add_deps, build_file_of, library_listing};
pub use compatibility_links::{CompatibilityLink, CompatibilityLinks};
#[cfg(test)]
pub use conf_eval::ConfValues;
pub use conf_eval::{CONF_RUN_TIMEOUT, ConfEvaluation, ConfEvaluations, run_conf};
pub use conf_facts::{ConfFacts, ConvertedNeeds, UnreadFact};
pub(crate) use conf_source::read_conf_source;
#[cfg(test)]
pub use constructs::ConstructSite;
pub use constructs::{ConstructCount, ConstructTally};
pub use declarations::{BundledFiles, undeclared_uses};
pub use dependency_fix::missing_deps;
pub(crate) use discover::PARSER_CONFIG_FILE;
pub use discover::{
    DiscoveredProject, contains_conf, discover_projects, discover_projects_with, is_conf,
    is_visible_under, sources_under,
};
pub(crate) use discover::{MODULE_FILE, enclosing_module};
pub use extension_profile::ExtensionProfiles;
pub use index::{
    ChangedLink, DefinitionLocation, Definitions, IndexedDocument, LinkChange, Project,
};
pub(crate) use intersphinx::DEFAULT_DISABLED_REFTYPES;
pub use inventories::Fetched;
pub(crate) use known_items::known_items;
pub(crate) use left_out_settings::{LeftOutSetting, SETUP};
pub(crate) use model::DEFAULT_ROOT_DOC;
pub use model::ProjectSettings;
#[cfg(test)]
pub use model::{LibraryModel, Listing};
pub use model::{
    Membership, PageFile, ParseSettings, Presentation, ProjectModel, ProjectSource, SourceLimit,
    Splice,
};
#[cfg(test)]
pub use references::LinkDestination;
pub use references::{UseForm, UseSite, UseTarget};
pub use scan::{ScannedProject, scan_projects};
#[cfg(test)]
pub use scan::{parse_project_documents, scan_folder};
pub use source_suffix::SourceSuffix;
#[cfg(test)]
#[cfg(test)]
pub(crate) use sphinx_conf::read_sphinx_conf;
pub use strictness::{Judgement, Strictness};
pub use symbols::SymbolCandidate;
#[cfg(test)]
pub use symbols::SymbolEntry;
