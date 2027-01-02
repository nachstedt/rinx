//! Abstract Syntax Tree representations for the Rinx Document.
//!
//! One module per node type or supporting value type, with nine families
//! grouped into their own trees: `object_type` (the `domain:objtype` tags),
//! `doctest` (the `sphinx.ext.doctest` node family), `enumerator`
//! (enumerated-list markers), `table` (table content and layout), `image`
//! (the URI, measurement and alignment vocabulary the two image directives
//! share), `dropdown` (the colour, marker and icon vocabulary
//! sphinx-design's collapsible container is written in), `grid` (the
//! breakpoint, column and layout vocabulary sphinx-design's responsive row is
//! written in) and `entity_table`
//! (the listing directive that asks the entity graph a question, as opposed
//! to `entity`, which holds what an author wrote about one thing) and `uml`
//! (every spelling of a `PlantUML` diagram, which like `entity_table` carries a
//! question the project index answers later).
//! `spacing` sits flat beside those two rather than inside either: the
//! one-or-four `:margin:`/`:padding:` scale is the one piece of vocabulary
//! `dropdown` and `grid` share.
//! `object_naming` holds the signature/option naming helpers every later
//! pipeline phase shares, and `visit` the traversal every phase walks with —
//! `inline_lists` its counterpart over inline content.
//!
//! `span`, `diagnostic`, `diagnostic_code` and `suppression` are the
//! reporting vocabulary
//! rather than document content: a [`Diagnostic`] is what a phase records
//! instead of failing, and a [`Span`] is where in the `.rst` it points. They
//! live here because [`Document`] carries them and every later phase both
//! produces and forwards them.
//!
//! `path_normalization` is the odd one out: a resolver of written paths with no
//! document vocabulary in it at all. It lives here because both
//! [`AssetUri::resolve`] and `rinx_toctree` need it and the toctree
//! crate already depends on this one, so this is the only place the two can
//! share one implementation.

mod admonition_kind;
mod advisory_title;
mod anchor_naming;
mod anonymous_links;
mod asset_uri;
mod block_id;
mod button_link;
mod c_signature;
mod chained_targets;
mod chart_color;
mod chart_value;
mod children;
mod code_block;
mod code_language;
mod container_content;
mod contents;
mod control_characters;
mod definition_list_item;
mod definition_place;
mod description_flags;
mod diagnostic;
mod diagnostic_code;
mod diagnostic_subject;
mod directive;
mod doctest;
mod document;
mod document_anchors;
mod docutils_pep_number;
mod docutils_rfc_number;
mod domain;
mod domain_object_body;
mod dropdown;
mod entity;
mod entity_bar;
mod entity_flow;
mod entity_pie;
mod entity_sequence;
mod entity_table;
mod entity_update;
mod enumerable;
mod enumerator;
mod explicit_target;
mod format_comparison;
mod glossary_entry;
mod grid;
mod hashed_content;
mod heading_slug;
mod image;
mod include_site;
mod index_entry;
mod inline_children;
mod inline_lists;
mod inline_nesting;
mod inline_node;
mod inventory_filter;
mod inventory_selector;
mod label_rotation;
mod line_block;
mod link_address;
mod link_attributes;
mod link_destination;
mod list_item;
mod markdown_link;
mod markup_example;
mod module_options;
mod module_path;
mod named;
mod namespace;
mod node;
mod non_empty_vector;
mod number_format;
mod object_name;
mod object_naming;
mod object_type;
mod open_sections;
mod option_list_item;
mod page_blocks;
mod path_normalization;
mod py_version_spec;
mod raw_html;
mod registry_target;
mod rst_example;
mod rubric;
mod script_position;
mod section_id;
mod sectnum;
mod simple_name;
mod source_format;
mod source_map;
mod spacing;
mod span;
mod spelling;
mod start_string;
mod substitution;
mod suggestion;
mod suppression;
mod syntax;
mod table;
mod target_name;
mod target_search_order;
mod target_titles;
mod term_name;
mod toctree;
mod uml;
mod version_change_kind;
mod visit;
mod written_destinations;

pub use admonition_kind::AdmonitionKind;
pub use advisory_title::{AdvisoryTitle, EmptyAdvisoryTitle};
pub use anchor_naming::{entity_anchor, entity_of_anchor};
pub use anonymous_links::AnonymousLinks;
pub use asset_uri::AssetUri;
pub use block_id::BlockId;
pub use button_link::{ButtonFlag, ButtonLink, ButtonTarget, TextAlign};
pub use c_signature::{CSignature, NameSource, extract_c_object_name};
pub use chained_targets::ChainedTargets;
pub use chart_color::{ChartColor, InvalidChartColor};
pub use chart_value::ChartValue;
pub use children::{Child, ChildMut, for_each_child, for_each_child_mut};
pub use code_block::{CodeBlock, CodeBlockSource};
pub use code_language::{CodeLanguage, EmptyLanguageName, LanguageName, ResolvedLanguage};
pub use contents::{Contents, ContentsBacklinks, ContentsOptions};
pub use control_characters::escape_control_characters;
pub use definition_list_item::DefinitionListItem;
pub use definition_place::where_defined;
pub use description_flags::{DescriptionFlag, DescriptionFlags};
pub use diagnostic::Diagnostic;
pub use diagnostic_code::{DiagnosticCode, UnknownDiagnosticCode};
pub use diagnostic_subject::{DiagnosticSubject, UndeclaredEntry};
pub use directive::Directive;
pub use doctest::{
    DocTestBlock, DocTestFlag, DocTestFlagName, DocTestGroup, DocTestGroupSelector, DocTestTrim,
};
pub use document::Document;
pub use document_anchors::{
    DocumentAnchors, LabelledEquation, NumberedEquation, allocate_section_ids,
    equations_numbered_without_label,
};
pub use docutils_pep_number::{DocutilsPepNumber, InvalidDocutilsPepNumber};
pub use docutils_rfc_number::{DocutilsRfcNumber, InvalidDocutilsRfcNumber};
pub use domain::Domain;
pub use domain_object_body::DomainObjectBody;
pub use dropdown::{Animation, Chevron, Dropdown, InvalidOcticonName, OcticonName, SemanticColor};
pub use entity::{AttributeValue, EntityBody, EntityId, EntityIdError, EntitySection, SectionKind};
pub use entity_bar::{
    BarArrangement, BarGrid, BarOrientation, BarValueLabels, EntityBar, EntityBarSource, RaggedGrid,
};
pub use entity_flow::{EntityFlow, EntityFlowSource, FlowDirection, InvalidFlowDirection};
pub use entity_pie::{EntityPie, EntityPieSource, PieSlice};
pub use entity_sequence::{EntitySequence, EntitySequenceSource};
pub use entity_table::{EntityTable, EntityTableSource};
pub use entity_update::{
    EntityUpdate, EntityUpdateSource, FieldMutation, FieldMutationMode, UpdateTarget,
};
pub use enumerable::{EnumerableElement, EnumerableKind, enumerable_elements, preceding_labels};
pub use enumerator::{Enumerator, EnumeratorError, EnumeratorFormat, EnumeratorSequence};
pub use explicit_target::{
    ExplicitTarget, ExplicitTargetKind, TargetSite, duplicate_explicit_targets, explicit_targets,
};
pub use format_comparison::{comparable_nodes, with_roles_as_in_markdown};
pub use glossary_entry::{GlossaryEntry, GlossaryTerm};
pub use grid::{
    ChildAlign, ChildDirection, ColumnPrefix, ColumnSpec, Grid, GridItem, Gutter, InvalidMediaSpec,
    MediaDomain, MediaSpec, MediaValue,
};
pub use hashed_content::HashedContent;
pub use heading_slug::HeadingSlug;
pub use image::{
    Figure, FigureWidth, ImageAlign, ImageLoading, ImageOptions, ImageTarget, InvalidLength,
    Length, LengthOrPercentage, LengthUnit, Percentage, scaled_width,
};
pub use include_site::IncludeSite;
pub use index_entry::{IndexEntry, IndexEntryType, InvalidIndexEntry, split_single_index_value};
pub use inline_children::{InlineNodes, for_each_inline_node_mut, inline_nodes};
pub use inline_lists::{for_each_inline_list, for_each_inline_list_mut};
pub use inline_nesting::{InlineTooDeep, MAX_INLINE_NESTING, limit_inline_nesting};
pub use inline_node::{
    InlineNode, NumberReferenceRefusal, RoleRefusal, inline_plain_text, title_text, visible_title,
    written_name,
};
pub use inventory_filter::{InventoryFilter, InventoryMatcher};
pub use inventory_selector::InventorySelector;
pub use label_rotation::{InvalidLabelRotation, LabelRotation};
pub use line_block::LineBlockItem;
pub use link_address::{LinkAddress, RefusedAddress};
pub use link_attributes::LinkAttributes;
pub use link_destination::{HyperlinkTarget, LinkDestination};
pub use list_item::{Checkbox, ListItem};
pub use markdown_link::{FragmentedPath, MarkdownLink, MarkdownTarget};
pub use markup_example::MarkupExample;
pub use module_options::{ModuleFlag, ModuleOptions};
pub use module_path::{
    InvalidModuleName, ModuleName, ModulePath, SiteModule, unknown_module_message,
};
pub use named::{NameId, Named};
pub use namespace::{InvalidNamespace, Namespace};
pub use node::Node;
pub use non_empty_vector::NonEmptyVector;
pub use number_format::{InvalidNumberFormat, NumberFormat};
pub use object_name::ObjectName;
pub use object_naming::{
    domain_object_anchor, extract_option_name, extract_python_object_name, option_name,
    split_option_line_specs,
};
pub use object_type::{CObjectType, ObjectType, PyObjectType, StdObjectType};
pub use open_sections::OpenSections;
pub use option_list_item::{OptionArgument, OptionArgumentDelimiter, OptionListItem, OptionSpec};
pub use page_blocks::{PageBlock, page_blocks, page_headings, page_title};
pub use path_normalization::{
    RefusedPath, WrittenIn, module_of, module_root, normalize_path, repository_root,
    resolve_document_name, resolve_from_document,
};
pub use py_version_spec::{PyVersionClause, PyVersionSpec, PythonVersion, VersionComparison};
pub use raw_html::is_start_tag;
pub use registry_target::{
    CveTarget, CweTarget, InvalidRegistryTarget, InvalidRegistryTargetReason, PepTarget, Registry,
    RegistryTarget, RfcTarget,
};
pub use rinx_inventory::InventoryName;
pub use rst_example::{RstExample, RstExampleSource, UnknownRstExampleSource};
pub use rubric::{Rubric, RubricLevel};
pub use script_position::ScriptPosition;
pub use section_id::{AnchorIdAllocator, SectionId, section_slug};
pub use sectnum::SectnumOptions;
pub use simple_name::{
    group_ends, group_starts_before, is_name_char, is_role_name, is_simple_reference_name,
};
pub use source_format::{SourceFormat, find_docname, find_named_document};
pub use source_map::{HtmlLink, IgnoredRoleUse, ListedId, SourceMap};
pub use spacing::{InvalidSpacing, Spacing, SpacingKind, SpacingValue};
pub use span::{FileId, Position, Span};
pub use spelling::{NamesByLetters, find_spelling};
pub use start_string::StartString;
pub use substitution::{SubstitutionDefinition, SubstitutionKind, TrimSides};
pub use suggestion::did_you_mean;
pub use suppression::{
    Reported, Suppression, SuppressionCodes, SuppressionSite, is_suppressed, retain_reportable,
};
pub use syntax::{
    BlockKind, SyntaxBlock, SyntaxTable, SyntaxToken, TokenKind, TokenModifier, TokenModifiers,
};
pub use table::{TableAlign, TableCell, TableRow, TableSource, TableWidths};
pub use target_name::TargetName;
pub use target_search_order::TargetSearchOrder;
pub use target_titles::for_each_target_title;
pub use term_name::TermName;
pub use toctree::{
    NumberedDepth, TocEntry, Toctree, ToctreeFlag, ToctreeOptions, collect_toctrees,
};
pub use uml::{Uml, UmlSource};
pub use version_change_kind::VersionChangeKind;
pub use visit::{walk_nodes, walk_nodes_with_siblings};
pub use written_destinations::WrittenDestinations;
