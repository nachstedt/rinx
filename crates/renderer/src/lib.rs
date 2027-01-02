//! The renderer module converts the AST and `ProjectIndex` into HTML.
//!
//! `blocks` renders a document's body — it owns the node dispatcher and one
//! module per block construct — and hands inline markup to `inline`. Both
//! trees resolve cross-references through `resolution`, which is why that
//! one sits flat here rather than under either of them. `page` wraps a
//! rendered body in the templated page chrome and renders the general index;
//! `config` is the site metadata those pages read, and `broken_link` the
//! diagnostics a render reports alongside its HTML. `math` sits flat beside
//! them for the same reason `resolution` does — both `blocks` and `inline`
//! render equations — and is the only module that knows which math backend
//! is in use. `reference_target` answers where a reference leads without
//! rendering a page — the language server's question — through the same
//! role modules `inline` writes links with.

mod asset_href;
mod blocks;
mod broken_link;
mod chart;
mod class_attribute;
pub mod config;
mod copied_content;
#[cfg(test)]
mod default_stylesheet_tests;
mod embedded_assets;
mod empty_listing_error;
mod highlight;
mod image_error;
mod inline;
mod link;
mod math;
mod nav;
mod numbering;
mod numfig_format;
mod octicon;
mod page;
mod page_assets;
mod raw_markup;
mod reference_target;
mod registry_base_url;
mod reported;
mod resolution;
mod site_language;
mod table_wrapper;
#[cfg(test)]
mod test_support;
mod uml_error;
mod written_reference;

pub use asset_href::ABOVE_SOURCE_ROOT;
pub use blocks::{EntityTemplates, load_entity_templates};
pub use broken_link::{
    BrokenLink, BrokenLinkKind, ObjectTypeMismatch, PathConstruct, UnprefixedListing,
};
pub use embedded_assets::{EmbeddedAssets, IMAGE_MEDIA_TYPES, image_data_uri, image_media_type};
pub use empty_listing_error::EmptyListingError;
pub use highlight::{
    HighlightError, HighlightErrorKind, HighlightedConstruct, highlighted_languages,
};
pub use image_error::ImageError;
pub use math::MathError;
pub use nav::{PageLink, ResolvedNavEntry};
pub use page::{
    MODINDEX_PATH, MODINDEX_TITLE, PageMeta, css_relative_path, page_title, render_document_page,
    render_genindex, render_modindex, render_page, render_search_document, render_search_page,
};
pub use page_assets::{DiagramPictures, ImageLocator, PageAssets};
pub use reference_target::{Destination, ReferenceResolver, ReferenceTarget};
pub use resolution::{InventoryEntryTypes, inventory_entry_types};
pub use uml_error::{DiagramError, DiagramFailure};
pub use written_reference::{UseResolver, WrittenUse, written_uses};

use std::borrow::Cow;
use std::rc::Rc;

use rinx_ast::HashedContent;

use blocks::{EntityUpdateVisibility, render_nodes};
use copied_content::CopiedContent;
use highlight::Highlighter;
use math::MathRenderer;
use resolution::{DomainObjectResolver, OptionResolver};
use rinx_ast::{
    AnonymousLinks, Directive, Document, LinkAddress, NumberedEquation, ResolvedLanguage, Rubric,
    TargetName, TermName,
};
use rinx_index::{DocumentHyperlinkTargets, NamesView, ProjectIndex};
use rinx_scope::DocumentScopes;

/// The result of rendering a document: the body HTML, any cross-references
/// that failed to resolve against the [`ProjectIndex`], any domain-object
/// references that resolved only via an object-type fallback, and any
/// equations the math backend rejected.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderOutput {
    pub html: String,
    pub broken_links: Vec<BrokenLink>,
    pub object_type_mismatches: Vec<ObjectTypeMismatch>,
    pub math_errors: Vec<MathError>,
    /// Listing directives whose filter matched nothing. Only reportable here:
    /// whether a filter selects anything depends on the whole project.
    pub empty_listing_errors: Vec<EmptyListingError>,
    /// Diagrams whose template could not be expanded against the project.
    pub diagram_errors: Vec<DiagramError>,
    /// The `PlantUML` text of every diagram on the page, one entry per
    /// distinct hash, in document order.
    ///
    /// Handed back rather than written, because this crate performs no I/O:
    /// the render subcommand writes each as `<hash>.puml` for the compile
    /// action. The page's `<img>` and the file it names therefore come from
    /// this one render, which is what makes them agree by construction.
    pub diagram_sources: Vec<HashedContent>,
    pub highlight_errors: Vec<HighlightError>,
    /// Images whose `:loading: embed` could not be honoured because the bytes
    /// never reached this render. Every other image problem is decidable from
    /// the source alone and is reported by the parser.
    pub image_errors: Vec<ImageError>,
    /// Entity templates a type named but the site could not use. A build
    /// misconfiguration rather than a document fault, so it is reported
    /// separately from the broken links and never fails `--strict-links`.
    pub entity_template_errors: Vec<String>,
    /// The parts of [`Self::html`] that are no text of the document, each as
    /// it is written there: see [`render_search_document`], which drops them.
    pub(crate) unsearched: std::collections::BTreeSet<String>,
    /// [`Self::html`] with marks around the author's HTML that the search is
    /// not to read as it stands (see [`raw_markup`]), and with the headings
    /// that only the search reads, if there is any of either.
    pub(crate) marked_html: Option<String>,
    /// How many sets of tabs [`Self::html`] has that a script switches
    /// together: a page with none needs no such script.
    pub synced_tab_sets: usize,
}

/// Shared rendering state threaded through the node traversal.
pub(crate) struct RenderCtx<'a> {
    pub index: &'a ProjectIndex,
    /// The names a reference in the content being rendered finds: those seen
    /// from the namespace of the document it is written in.
    pub names: NamesView<'a>,
    /// Resolves domain-object references against `index`. Held for the whole
    /// document so its derived suffix index is built at most once per page.
    pub domain_resolver: &'a DomainObjectResolver<'a>,
    /// Resolves `:option:` references against `index` — a separate resolver
    /// from `domain_resolver` since the search it performs has no scope
    /// tiers or object-type aliasing (see `resolution::option`'s doc comment).
    pub option_resolver: &'a OptionResolver<'a>,
    /// Resolves entity roles against `index`, under the project's schema.
    pub entity_resolver: &'a crate::resolution::EntityResolver<'a>,
    /// The project's entity meta-model, for the labels and the relation
    /// vocabulary the default rendering reads.
    pub schema: &'a rinx_entity::EntitySchema,
    /// Per-type entity templates the site supplied, keyed by the name a type
    /// refers to. Empty for a site that supplies none, which is when every
    /// entity uses the built-in rendering.
    pub entity_templates: &'a blocks::EntityTemplates,
    /// Templates that were named but could not be used. A build
    /// misconfiguration rather than a document fault, so it is collected here
    /// and reported by the caller, not turned into a broken link.
    pub entity_template_errors: &'a mut Vec<String>,
    pub doc_path: &'a str,
    /// Where each anonymous reference among the nodes being rendered leads.
    pub anonymous_links: AnonymousLinks,
    /// The targets a `` `name`_ `` written in this document may reach, which
    /// docutils keeps local to it — see [`DocumentHyperlinkTargets`].
    pub hyperlink_targets: &'a DocumentHyperlinkTargets,
    /// The document the content being rendered is written in, which is another
    /// one than the page's inside [`Self::copied`] content.
    pub original_doc_path: &'a str,
    /// Set while rendering a copy of content shown where it is not written, or
    /// content the page does not show.
    pub copied: Option<CopiedContent<'a>>,
    /// Whether a link is open around what is being rendered, and what writes
    /// one.
    pub links: link::Links,
    pub broken_links: &'a mut Vec<BrokenLink>,
    pub object_type_mismatches: &'a mut Vec<ObjectTypeMismatch>,
    pub math_errors: &'a mut Vec<MathError>,
    pub empty_listing_errors: &'a mut Vec<EmptyListingError>,
    /// Where a diagram whose template failed to expand is recorded.
    pub diagram_errors: &'a mut Vec<DiagramError>,
    /// Where each diagram's expanded text is recorded for the compile action.
    pub diagram_sources: &'a mut Vec<HashedContent>,
    /// Converts LaTeX to `MathML`. Held for the whole document so the backend's
    /// per-converter setup happens once per page rather than once per equation.
    pub math: &'a MathRenderer,
    pub highlight_errors: &'a mut Vec<HighlightError>,
    pub image_errors: &'a mut Vec<ImageError>,
    /// The `data:` URIs for this document's `:loading: embed` images, supplied
    /// by the build. Empty whenever nothing was embedded — and for every
    /// caller that renders without an asset sidecar, which then reports each
    /// embed request as unavailable rather than silently linking.
    pub embedded_assets: &'a EmbeddedAssets,
    /// Where an authored image lies, for a page with no `_images/` beside it
    /// — the language server's preview. `None` in the build.
    pub image_locator: Option<&'a dyn ImageLocator>,
    /// How a diagram is shown — compiled into `_images/` by the build, or as
    /// its text for the language server's preview to draw.
    pub diagram_pictures: DiagramPictures,
    /// Where the document's blocks were written, named on the page for an
    /// editor's preview to scroll by. `None` in the build.
    pub source_lines: Option<&'a rinx_ast::SourceMap>,
    /// Turns source text into classed HTML. Held for the whole document so
    /// the grammar set is resolved once per page, not once per code block.
    pub highlighter: &'a Highlighter,
    /// The language a code block with no argument of its own inherits.
    ///
    /// Document-order state: it starts at the site's configured
    /// `highlight_language` and every `.. highlight::` replaces it for the
    /// blocks that follow. Never restored on leaving a nested body — Sphinx
    /// scopes this to the enclosing container, and the narrower whole-document
    /// rule is a deliberate simplification recorded in `docs/compatibility.rst`.
    pub highlight_language: ResolvedLanguage,
    /// Whether the built-in entity rendering folds its detail behind a
    /// disclosure. From the site config; see [`config::SiteConfig`].
    pub collapse_entities: bool,
    /// Whether `.. entity-update::`/`.. needextend::` renders its own visible
    /// box. From the site config; see [`config::SiteConfig::show_entity_updates`].
    ///
    /// A two-variant enum rather than a `bool` — unlike every sibling flag
    /// here, which predates it — specifically so this field does not push
    /// `RenderCtx` over clippy's `struct_excessive_bools` threshold; the
    /// config file itself stays a plain `bool`, which is the natural TOML
    /// shape, and is converted once where this context is built.
    pub show_entity_updates: EntityUpdateVisibility,
    /// The site's named `PlantUML` preambles, for a diagram's `:config:`.
    pub uml_configs: &'a std::collections::BTreeMap<String, String>,
    /// The PEP index a `:pep:` links into, from the site config.
    pub pep_base_url: &'a config::PepBaseUrl,
    /// The RFC index an `:rfc:` links into, from the site config.
    pub rfc_base_url: &'a config::RfcBaseUrl,
    /// `:linenothreshold:` from the `.. highlight::` in force: a block at
    /// least this many lines long gets line numbers without asking for them.
    pub linenothreshold: Option<std::num::NonZeroU32>,
    /// `:force:` from the `.. highlight::` in force, which suppresses the
    /// highlighting diagnostics for every block inheriting it.
    pub highlight_force: bool,
    /// The `id` each section, label and `:name:` of the document
    /// carries. The analyzer fills the index from the same answer, so a link
    /// in the navigation or a `:ref:` and the anchor it lands on cannot drift.
    pub anchors: &'a rinx_ast::DocumentAnchors,
    /// The section that the first heading of the page starts, which is the
    /// document's title.
    pub title_section: Option<&'a rinx_ast::SectionId>,
    /// The section being rendered, whatever box of it is — what the
    /// `:local:` of a `.. contents::` lists.
    pub current_section: Rc<blocks::CurrentSection>,
    /// Where a heading should link back to, for a `.. contents::` covering it
    /// with `:backlinks:` other than `none`, keyed by the heading's own id.
    ///
    /// Populated while rendering a `.. contents::` directive (see
    /// `blocks::contents`) and consulted by `render_heading`, which normally
    /// runs *after* it since a table of contents is almost always written
    /// before the sections it lists — a `.. contents::` placed after its own
    /// sections will not backlink them, a deliberate document-order
    /// limitation of this single left-to-right rendering pass.
    pub contents_backlinks: &'a mut std::collections::HashMap<rinx_ast::SectionId, String>,
    /// Hands out the ids only the renderer names: a self-anchor to a
    /// `.. contents::` with no explicit `:name:`, an id to each of its
    /// entries, and the `anchor` of a templated entity whose own id the page
    /// already holds.
    ///
    /// Holds every id in `anchors` before rendering starts, so an
    /// auto-generated contents anchor can never collide with one of them —
    /// and kept as one allocator for the whole document, rather than a fresh
    /// one per directive, so two un-named `.. contents::` blocks (both
    /// defaulting to the title "Contents") are disambiguated against each
    /// other too, exactly as docutils' single shared id registry would.
    pub id_allocator: &'a mut rinx_ast::AnchorIdAllocator,
    /// The explicit target names whose anchor `id` the page already holds —
    /// see [`RenderCtx::claim_target_id`].
    pub target_ids: &'a mut std::collections::BTreeSet<TargetName>,
    /// The anchor `id`s of glossary terms, equations, domain objects and
    /// entities the page already holds — see [`RenderCtx::claim_anchor_id`].
    pub anchor_ids: &'a mut std::collections::BTreeSet<String>,
    /// The HTML written so far that a full-text search is not to read — see
    /// [`RenderCtx::leave_unsearched`].
    pub unsearched: &'a mut std::collections::BTreeSet<String>,
    /// What only the search reads, each with its place in the page.
    pub search_headings: Vec<(usize, String)>,
    /// How many pieces of raw HTML [`raw_markup::write_raw_html`] has marked.
    pub marked_pieces: usize,
    /// How many sets of tabs were written that a script switches together.
    pub synced_tab_sets: usize,
    /// `numfig`'s settings and this page's caption numbers.
    pub numbering: &'a numbering::Numbering<'a>,
    /// The names every domain object on the page is qualified to, and the
    /// scope in force at every reference that resolves against one —
    /// computed once for the document, the same answer the analyzer indexed
    /// it with, so a domain object's anchor `id` always matches its index key.
    pub scopes: Rc<DocumentScopes<'a>>,
    /// Finds the headings and labels that the links of Markdown name.
    pub places: &'a resolution::LinkPlaces<'a>,
}

impl<'a> RenderCtx<'a> {
    /// The `id` the anchor of the label or `:name:` `name` carries, when the
    /// page does not hold it yet — and from now on it does. `None` for a name
    /// an earlier label or `:name:` already anchored: a name the document
    /// defines twice is reported where it is parsed, and an `id` written twice
    /// would leave the page invalid and a fragment link landing on whichever
    /// the browser picks.
    pub(crate) fn claim_target_id<'n>(&mut self, name: Option<&'n TargetName>) -> Option<&'n str>
    where
        'a: 'n,
    {
        if self.withholds_ids() {
            return None;
        }
        let name = name.filter(|name| self.target_ids.insert((*name).clone()))?;
        Some(self.anchors.target(name))
    }

    /// Whether no glossary term, equation, domain object or entity of the
    /// page carries `id` yet — and from now on one does. A name the document
    /// defines twice is reported where it is parsed, and defines nothing
    /// (`docs/decisions/039-duplicate-definitions.md`); its later definitions
    /// render without the `id` the first one already wrote.
    pub(crate) fn claim_anchor_id(&mut self, id: &str) -> bool {
        !self.withholds_ids() && self.anchor_ids.insert(id.to_string())
    }

    /// The `id` the glossary term `name` carries, when the page does not hold
    /// it yet, as [`Self::claim_anchor_id`] decides.
    pub(crate) fn claim_term_id(&mut self, name: &TermName) -> Option<&'a str> {
        let anchors = self.anchors;
        anchors.term(name).filter(|id| self.claim_anchor_id(id))
    }

    /// The `id` that `rubric`, a heading of Markdown without a section, is
    /// linked by, when the page does not hold it yet.
    pub(crate) fn claim_rubric_id(&mut self, rubric: &Rubric) -> Option<&'a str> {
        let anchors = self.anchors;
        let id = anchors.rubric(rubric)?.as_str();
        self.claim_anchor_id(id).then_some(id)
    }

    /// The `id` the equation labelled `label` carries, when the page does not
    /// hold it yet, as [`Self::claim_anchor_id`] decides.
    pub(crate) fn claim_equation_id(&mut self, label: &TargetName) -> Option<&'a str> {
        let anchors = self.anchors;
        anchors
            .equation(label)
            .map(|equation| equation.numbered.id.as_str())
            .filter(|id| self.claim_anchor_id(id))
    }

    /// The number and id of the equation `directive` is, which it has without
    /// a label, and whether the page does not hold the id yet.
    pub(crate) fn claim_unlabelled_equation(
        &mut self,
        directive: &Directive,
    ) -> Option<(&'a NumberedEquation, bool)> {
        let anchors = self.anchors;
        let equation = anchors.unlabelled_equation(directive).or_else(|| {
            let copied = self.copied.as_ref()?;
            copied.unlabelled_equation(directive)
        })?;
        Some((equation, self.claim_anchor_id(&equation.id)))
    }

    /// The anchor the general index links an entry to, `id`, to be written —
    /// `None` in a copy, whose entry is where the content is written.
    pub(crate) fn index_anchor<'n>(&self, id: &'n str) -> Option<&'n str> {
        (!self.withholds_ids()).then_some(id)
    }

    /// Keeps `html`, just written to the page, out of the full-text search: a
    /// list or number made from other documents or the navigation, or a sign
    /// that is part of the page rather than of what it says.
    ///
    /// Known by its text rather than its place, since a block may be written
    /// to a string of its own first, whose places are not the page's.
    pub(crate) fn leave_unsearched(&mut self, html: &str) {
        if self.index.search && !html.is_empty() {
            self.unsearched.insert(html.to_string());
        }
    }

    /// Whether the content being rendered writes no ids: a copy, the ids it
    /// names being carried where it is written, or content not shown.
    fn withholds_ids(&self) -> bool {
        self.copied
            .as_ref()
            .is_some_and(CopiedContent::withholds_ids)
    }

    /// The path that a relative document or file name in the content being
    /// rendered is resolved from: the page's, or that of the document copied
    /// from.
    pub(crate) fn written_in(&self) -> &'a str {
        if self.is_from_another_document() {
            self.original_doc_path
        } else {
            self.doc_path
        }
    }

    /// `uri`, as the content being rendered writes it, as this page links it.
    pub(crate) fn page_uri<'n>(&self, uri: &'n str) -> Cow<'n, str> {
        if self.is_from_another_document() {
            Cow::Owned(rinx_index::relocated_uri(
                uri,
                self.original_doc_path,
                self.doc_path,
            ))
        } else {
            Cow::Borrowed(uri)
        }
    }

    /// [`Self::page_uri`] of what Markdown writes.
    pub(crate) fn page_address(&self, address: &LinkAddress) -> LinkAddress {
        address.moved(|uri| self.page_uri(uri).into_owned())
    }

    /// Whether the content being rendered is copied from another document.
    fn is_from_another_document(&self) -> bool {
        self.copied
            .as_ref()
            .is_some_and(|copied| copied.page_source() != self.original_doc_path)
    }
}

/// Renders a Document into HTML, reporting any cross-references that failed to resolve.
#[must_use]
pub fn render(doc: &Document, index: &ProjectIndex, doc_path: &str) -> RenderOutput {
    render_with_config(doc, index, doc_path, &config::SiteConfig::default())
}

/// Renders a document under a fully specified [`config::SiteConfig`] — the
/// entry point for callers that have one, which is every caller that reads a
/// `rinx.toml`.
///
/// [`render`] is a thin wrapper defaulting the config, kept because most of
/// this crate's own tests have no site configuration to speak of and only the
/// site-wide `highlight_language` reads from it at all.
#[must_use]
pub fn render_with_config(
    doc: &Document,
    index: &ProjectIndex,
    doc_path: &str,
    config: &config::SiteConfig,
) -> RenderOutput {
    render_with_assets(
        doc,
        index,
        doc_path,
        config,
        &EmbeddedAssets::new(),
        rinx_entity::EntitySchema::empty_ref(),
        &blocks::EntityTemplates::new(),
    )
}

/// Renders a document with the `data:` URIs for its `:loading: embed` images
/// — the full form every other entry point defaults a piece of.
///
/// A separate entry point rather than a fifth parameter on
/// [`render_with_config`], because embedding is the one input that arrives
/// from a *build step* rather than from the document or its site config: only
/// the worker, holding the `embed_assets` sidecar, ever has one to pass.
#[must_use]
pub fn render_with_assets(
    doc: &Document,
    index: &ProjectIndex,
    doc_path: &str,
    config: &config::SiteConfig,
    embedded_assets: &EmbeddedAssets,
    schema: &rinx_entity::EntitySchema,
    entity_templates: &blocks::EntityTemplates,
) -> RenderOutput {
    render_with_page_assets(
        doc,
        index,
        doc_path,
        config,
        PageAssets::embedding(embedded_assets),
        schema,
        entity_templates,
    )
}

/// As [`render_with_assets`], with every file the page shows located by
/// `assets` — which is how the language server's preview, writing no site,
/// links an authored image where it lies rather than into `_images/`.
#[must_use]
pub fn render_with_page_assets(
    doc: &Document,
    index: &ProjectIndex,
    doc_path: &str,
    config: &config::SiteConfig,
    assets: PageAssets<'_>,
    schema: &rinx_entity::EntitySchema,
    entity_templates: &blocks::EntityTemplates,
) -> RenderOutput {
    let mut html = String::new();

    let mut broken_links = Vec::new();
    let mut object_type_mismatches = Vec::new();
    let mut math_errors = Vec::new();
    let mut empty_listing_errors = Vec::new();
    let mut diagram_errors = Vec::new();
    let mut diagram_sources = Vec::new();
    let mut highlight_errors = Vec::new();
    let mut image_errors = Vec::new();
    let mut contents_backlinks = std::collections::HashMap::new();

    let names = index.names_seen_from(&doc.namespace);
    let domain_resolver = DomainObjectResolver::new(names);
    let option_resolver = OptionResolver::new(names);
    let entity_resolver = crate::resolution::EntityResolver::new(index, schema);
    let mut entity_template_errors = Vec::new();
    let mut unsearched = std::collections::BTreeSet::new();
    let highlighter = Highlighter::new();
    let anchors = rinx_ast::DocumentAnchors::of(&doc.nodes);
    let hyperlink_targets = DocumentHyperlinkTargets::collect(doc, names, &anchors);
    let mut id_allocator = anchors.allocator();
    let anonymous_links = AnonymousLinks::of(&doc.nodes, &mut id_allocator);
    let numbering = numbering::Numbering::new(doc, index, config);
    let scopes = Rc::new(DocumentScopes::of(&doc.nodes));
    let mut ctx = RenderCtx {
        numbering: &numbering,
        index,
        names,
        domain_resolver: &domain_resolver,
        option_resolver: &option_resolver,
        entity_resolver: &entity_resolver,
        schema,
        entity_templates,
        entity_template_errors: &mut entity_template_errors,
        doc_path,
        anonymous_links,
        hyperlink_targets: &hyperlink_targets,
        original_doc_path: &doc.path,
        copied: None,
        links: link::Links::default(),
        broken_links: &mut broken_links,
        object_type_mismatches: &mut object_type_mismatches,
        math_errors: &mut math_errors,
        empty_listing_errors: &mut empty_listing_errors,
        diagram_errors: &mut diagram_errors,
        diagram_sources: &mut diagram_sources,
        math: &MathRenderer::new(),
        highlight_errors: &mut highlight_errors,
        image_errors: &mut image_errors,
        embedded_assets: assets.embedded,
        image_locator: assets.images,
        diagram_pictures: assets.diagrams,
        source_lines: assets.source_lines,
        highlighter: &highlighter,
        highlight_language: config.highlight_language.clone(),
        collapse_entities: config.collapse_entities,
        show_entity_updates: EntityUpdateVisibility::from_config(config.show_entity_updates),
        uml_configs: &config.uml_configs,
        pep_base_url: &config.pep_base_url,
        rfc_base_url: &config.rfc_base_url,
        linenothreshold: None,
        highlight_force: false,
        anchors: &anchors,
        title_section: blocks::title_section(&doc.nodes, &anchors),
        current_section: Rc::new(blocks::CurrentSection::before_the_first(&doc.nodes)),
        contents_backlinks: &mut contents_backlinks,
        id_allocator: &mut id_allocator,
        target_ids: &mut std::collections::BTreeSet::new(),
        anchor_ids: &mut std::collections::BTreeSet::new(),
        unsearched: &mut unsearched,
        search_headings: Vec::new(),
        marked_pieces: 0,
        synced_tab_sets: 0,
        scopes,
        places: &resolution::LinkPlaces::new(names, Some(doc)),
    };

    render_nodes(&mut html, &doc.nodes, &mut ctx);
    let marked = ctx.marked_pieces > 0;
    let synced_tab_sets = ctx.synced_tab_sets;
    let marked_html = (index.search && (marked || !ctx.search_headings.is_empty()))
        .then(|| with_insertions(&html, &ctx.search_headings));
    let html = if marked {
        raw_markup::unmarked(&html)
    } else {
        html
    };

    RenderOutput {
        html,
        broken_links,
        object_type_mismatches,
        math_errors,
        empty_listing_errors,
        diagram_errors,
        diagram_sources,
        highlight_errors,
        image_errors,
        entity_template_errors,
        unsearched,
        marked_html,
        synced_tab_sets,
    }
}

/// `html` with each of `insertions` at its place, which are in order.
fn with_insertions(html: &str, insertions: &[(usize, String)]) -> String {
    let mut whole = String::with_capacity(html.len());
    let mut from = 0;
    for (at, inserted) in insertions {
        whole.push_str(&html[from..*at]);
        whole.push_str(inserted);
        from = *at;
    }
    whole.push_str(&html[from..]);
    whole
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::names_mut;

    #[test]
    fn test_with_insertions_puts_each_at_its_place() {
        // Given
        let insertions = [(0, "1"), (2, "2"), (2, "3"), (3, "4")];
        let insertions = insertions.map(|(at, text)| (at, text.to_string()));

        // When / Then
        assert_eq!(with_insertions("abc", &insertions), "1ab23c4");
        assert_eq!(with_insertions("abc", &[]), "abc");
    }

    use rinx_ast::{
        Directive, Enumerator, EnumeratorFormat, EnumeratorSequence, InlineNode, ListItem, Node,
        TargetName, TargetSearchOrder, Uml, UmlSource,
    };

    #[test]
    fn test_render_prefixes_a_heading_with_its_section_number() {
        // Given — the analyzer numbered this document's section.
        let doc = Document::new(
            "guide.rst".to_string(),
            vec![
                Node::Heading {
                    slug: None,
                    name: None,
                    level: 1,
                    text: vec![InlineNode::Text("Guide".to_string())],
                    block: None,
                    classes: Vec::new(),
                },
                Node::Heading {
                    slug: None,
                    name: None,
                    level: 2,
                    text: vec![InlineNode::Text("Install".to_string())],
                    block: None,
                    classes: Vec::new(),
                },
            ],
        );
        let mut numbers = rinx_index::DocumentNumbers::default();
        numbers.set_document(vec![2]);
        numbers.set_section(&rinx_ast::SectionId::from_title("Install"), vec![2, 1]);
        let mut index = ProjectIndex::default();
        index
            .section_numbers
            .insert("guide.rst".to_string(), numbers);

        // When
        let result = render(&doc, &index, "guide").html;

        // Then — the title takes the document's number, the section its own.
        assert!(
            result.contains("<h1 id=\"guide\"><span class=\"section-number\">2. </span>Guide</h1>"),
            "{result}"
        );
        assert!(
            result.contains(
                "<h2 id=\"install\"><span class=\"section-number\">2.1. </span>Install</h2>"
            ),
            "{result}"
        );
    }

    #[test]
    fn test_render_wraps_a_sectnum_numbered_heading_in_its_prefix_and_suffix() {
        // Given — a `.. sectnum::`-numbered document (no document number, only
        // its section, with `:prefix:`/`:suffix:` set).
        let doc = Document::new(
            "guide.rst".to_string(),
            vec![Node::Heading {
                slug: None,
                name: None,
                level: 2,
                text: vec![InlineNode::Text("Install".to_string())],
                block: None,
                classes: Vec::new(),
            }],
        );
        let mut numbers = rinx_index::DocumentNumbers::default();
        numbers.set_section(&rinx_ast::SectionId::from_title("Install"), vec![1]);
        numbers.set_format("Appendix ".to_string(), ".".to_string());
        let mut index = ProjectIndex::default();
        index
            .section_numbers
            .insert("guide.rst".to_string(), numbers);

        // When
        let result = render(&doc, &index, "guide").html;

        // Then
        assert!(
            result.contains(
                "<h2 id=\"install\"><span class=\"section-number\">Appendix 1.. </span>Install</h2>"
            ),
            "{result}"
        );
    }

    #[test]
    fn test_render_leaves_an_unnumbered_heading_unprefixed() {
        // Given — no `:numbered:` toctree reaches this document.
        let doc = Document::new(
            "guide.rst".to_string(),
            vec![Node::Heading {
                slug: None,
                name: None,
                level: 1,
                text: vec![InlineNode::Text("Guide".to_string())],
                block: None,
                classes: Vec::new(),
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, "guide").html;

        // Then
        assert_eq!(result, "<h1 id=\"guide\">Guide</h1>\n");
    }

    #[test]
    fn test_render_returns_empty_string_for_empty_document() {
        // Given
        let doc = Document::new("test.rst".to_string(), vec![]);
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(result, "");
    }
    #[test]
    fn test_render_formats_heading_and_paragraph_nodes() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![
                Node::Heading {
                    slug: None,
                    name: None,
                    level: 1,
                    text: vec![InlineNode::Text("Title".to_string())],
                    block: None,
                    classes: Vec::new(),
                },
                Node::paragraph(vec![rinx_ast::InlineNode::Text("Paragraph".to_string())]),
                Node::Heading {
                    slug: None,
                    name: None,
                    level: 1,
                    text: vec![InlineNode::Text("Another Heading".to_string())],
                    block: None,
                    classes: Vec::new(),
                },
            ],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(
            result,
            "<h1 id=\"title\">Title</h1>\n<p>Paragraph</p>\n<h1 id=\"another-heading\">Another Heading</h1>\n"
        );
    }
    #[test]
    fn test_render_heading_resolves_domain_object_reference_as_link() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::Heading {
                slug: None,
                name: None,
                level: 1,
                text: vec![
                    InlineNode::Text("The ".to_string()),
                    InlineNode::DomainObjectReference {
                        object_type: rinx_ast::ObjectType::Py(rinx_ast::PyObjectType::Module),
                        name: "greetings".to_string(),
                        display: "greetings".to_string(),
                        link: true,
                        search_order: TargetSearchOrder::LeastQualifiedFirst,
                        span: None,
                        inventory: rinx_ast::InventorySelector::Any,
                    },
                    InlineNode::Text(" Module".to_string()),
                ],
                block: None,
                classes: Vec::new(),
            }],
        );
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            rinx_ast::ObjectType::Py(rinx_ast::PyObjectType::Module),
            "greetings",
            "api.rst",
        );

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert!(result.starts_with("<h1 id=\"the-greetings-module\">The "));
        assert!(
            result
                .contains("<a class=\"reference internal\" href=\"api.html#py:module:greetings\">")
        );
        assert!(result.ends_with(" Module</h1>\n"));
    }
    #[test]
    fn test_render_escapes_html_special_characters() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![
                Node::Heading {
                    slug: None,
                    name: None,
                    level: 1,
                    text: vec![InlineNode::Text("Title <script>".to_string())],
                    block: None,
                    classes: Vec::new(),
                },
                Node::paragraph(vec![rinx_ast::InlineNode::Text("A & B > C".to_string())]),
            ],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(
            result,
            "<h1 id=\"title-script\">Title &lt;script&gt;</h1>\n<p>A &amp; B &gt; C</p>\n"
        );
    }
    #[test]
    fn test_render_formats_heading_level_1_as_h1() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::Heading {
                slug: None,
                name: None,
                level: 1,
                text: vec![InlineNode::Text("Top".to_string())],
                block: None,
                classes: Vec::new(),
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(result, "<h1 id=\"top\">Top</h1>\n");
    }
    #[test]
    fn test_render_formats_heading_level_2_as_h2() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::Heading {
                slug: None,
                name: None,
                level: 2,
                text: vec![InlineNode::Text("Sub".to_string())],
                block: None,
                classes: Vec::new(),
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(result, "<h2 id=\"sub\">Sub</h2>\n");
    }
    #[test]
    fn test_render_formats_heading_level_6_as_h6() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::Heading {
                slug: None,
                name: None,
                level: 6,
                text: vec![InlineNode::Text("Deep".to_string())],
                block: None,
                classes: Vec::new(),
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(result, "<h6 id=\"deep\">Deep</h6>\n");
    }
    #[test]
    fn test_render_clamps_heading_level_above_6_to_h6() {
        // Given — level 7 exceeds the HTML maximum of 6
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::Heading {
                slug: None,
                name: None,
                level: 7,
                text: vec![InlineNode::Text("VeryDeep".to_string())],
                block: None,
                classes: Vec::new(),
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(result, "<h6 id=\"verydeep\">VeryDeep</h6>\n");
    }
    #[test]
    fn test_render_shows_an_unknown_directive_as_a_visible_error_block() {
        // Given a document with an unknown directive
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::directive(Directive::Unknown {
                name: "some-unknown".to_string(),
                argument: "arg".to_string(),
                body: "body".to_string(),
                source: ".. some-unknown:: arg\n\n     body".to_string(),
            })],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then the page says what it could not render, and quotes the source
        // rather than dropping it
        assert!(result.contains("class=\"directive-error\""));
        assert!(result.contains("unknown directive type 'some-unknown'"));
        assert!(result.contains(".. some-unknown:: arg\n\n     body"));
    }
    #[test]
    fn test_render_formats_target_node_as_html_anchor() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::Target {
                name: TargetName::new("section-1").into(),
                destination: None,
                block: None,
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(result, "<a id=\"section-1\"></a>\n");
    }
    #[test]
    fn test_render_writes_each_target_id_once_when_a_name_is_defined_twice() {
        // Given — one name on every construct that anchors a `:name:`.
        let source = "\
.. _dup:

Para.

.. _dup:

.. code-block:: text
   :name: dup

   x

.. image:: a.png
   :name: dup

.. figure:: b.png
   :name: dup

.. table:: T
   :name: dup

   ===
   a
   ===

.. list-table::
   :name: dup

   * - a

.. dropdown:: D
   :name: dup

   Body.

.. toctree::
   :name: dup

.. contents::
   :name: dup

.. uml::
   :name: dup

   a -> b
";
        let parsed = rinx_parser::parse("page.rst", source, &rinx_parser::ParseCtx::default());
        let doc = parsed.document;

        // When
        let html = render(&doc, &ProjectIndex::default(), &doc.path).html;

        // Then
        assert_eq!(html.matches("id=\"dup\"").count(), 1, "{html}");
        assert!(html.starts_with("<a id=\"dup\"></a>"), "{html}");
    }
    #[test]
    fn test_render_writes_a_label_matching_the_next_section_id_once() {
        // Given — the label and the section's title slug coincide.
        let source = ".. _Sec:\n\nSec\n---\n\nText.\n";
        let doc =
            rinx_parser::parse("page.rst", source, &rinx_parser::ParseCtx::default()).document;

        // When
        let html = render(&doc, &ProjectIndex::default(), &doc.path).html;

        // Then — the heading carries the id; no separate anchor repeats it.
        assert_eq!(html.matches("id=\"sec\"").count(), 1, "{html}");
        assert!(!html.contains("<a id=\"sec\">"), "{html}");
    }
    #[test]
    fn test_render_keeps_the_anchor_of_a_label_differing_from_the_next_section() {
        // Given — a chain of two labels, only the second matching the title.
        let source = ".. _intro:\n.. _sec:\n\nSec\n---\n\nText.\n";
        let doc =
            rinx_parser::parse("page.rst", source, &rinx_parser::ParseCtx::default()).document;

        // When
        let html = render(&doc, &ProjectIndex::default(), &doc.path).html;

        // Then
        assert!(html.contains("<a id=\"intro\"></a>"), "{html}");
        assert_eq!(html.matches("id=\"sec\"").count(), 1, "{html}");
    }
    #[test]
    fn test_render_keeps_the_anchor_of_a_label_before_a_nested_heading() {
        // Given — a heading in a directive body is no section and has no id.
        let source = ".. note::\n\n   .. _sec:\n\n   Sec\n   ---\n\n   Text.\n";
        let doc =
            rinx_parser::parse("page.rst", source, &rinx_parser::ParseCtx::default()).document;

        // When
        let html = render(&doc, &ProjectIndex::default(), &doc.path).html;

        // Then
        assert_eq!(html.matches("id=\"sec\"").count(), 1, "{html}");
        assert!(html.contains("<a id=\"sec\"></a>"), "{html}");
    }
    #[test]
    fn test_render_writes_each_definition_id_once_when_a_name_is_defined_twice() {
        // Given — a glossary term, an equation label, a domain object and a
        // command-line option, each defined twice in the document.
        let source = "\
.. glossary::

   foo
      First.

   foo
      Second.

.. math::
   :label: eq1

   a = b

.. math::
   :label: eq1

   c = d

.. py:function:: f(a)
                 f(a, b)

.. py:function:: f()

.. option:: -v, --verbose

.. option:: -v
";
        let doc =
            rinx_parser::parse("page.rst", source, &rinx_parser::ParseCtx::default()).document;

        // When
        let html = render(&doc, &ProjectIndex::default(), &doc.path).html;

        // Then
        for id in [
            "term-foo",
            "equation-eq1",
            "py:function:f",
            "std:cmdoption:-v",
            "std:cmdoption:--verbose",
        ] {
            assert_eq!(
                html.matches(&format!("id=\"{id}\"")).count(),
                1,
                "{id}: {html}"
            );
        }
    }
    #[test]
    fn test_render_formats_transition_node_as_horizontal_rule() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::Transition { block: None }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(result, "<hr />\n");
    }
    #[test]
    fn test_render_suppresses_anchor_for_external_target() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::Target {
                name: TargetName::new("google").into(),
                destination: Some(rinx_ast::LinkDestination::Uri(
                    "https://google.com".to_string(),
                )),
                block: None,
            }],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(result, "");
    }
    #[test]
    fn test_render_formats_inline_reference_using_project_index() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::paragraph(vec![rinx_ast::InlineNode::Reference {
                display: None,
                target: "other-section".to_string(),
                link: true,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }])],
        );
        let mut index = ProjectIndex::default();
        names_mut(&mut index).targets.insert(
            TargetName::new("other-section"),
            "other_file.rst".to_string(),
        );

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(
            result,
            "<p><a href=\"other_file.html#other-section\">other-section</a></p>\n"
        );
    }
    #[test]
    fn test_render_reports_no_broken_links_when_all_references_resolve() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::paragraph(vec![rinx_ast::InlineNode::Reference {
                display: None,
                target: "other-section".to_string(),
                link: true,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }])],
        );
        let mut index = ProjectIndex::default();
        names_mut(&mut index).targets.insert(
            TargetName::new("other-section"),
            "other_file.rst".to_string(),
        );

        // When
        let result = render(&doc, &index, &doc.path);

        // Then
        assert!(result.broken_links.is_empty());
    }
    #[test]
    fn test_render_collects_broken_links_across_multiple_reference_kinds() {
        // Given a document with a broken :ref: and a broken :term:
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::paragraph(vec![
                rinx_ast::InlineNode::Reference {
                    display: None,
                    target: "missing-ref".to_string(),
                    link: true,
                    span: None,
                    inventory: rinx_ast::InventorySelector::Any,
                },
                rinx_ast::InlineNode::TermReference {
                    display: "missing term".to_string(),
                    term: "missing-term".to_string(),
                    link: true,
                    span: None,
                    inventory: rinx_ast::InventorySelector::Any,
                },
            ])],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path);

        // Then
        assert_eq!(
            result.broken_links,
            vec![
                crate::BrokenLink {
                    kind: crate::BrokenLinkKind::Reference,
                    target: "missing-ref".to_string(),
                    span: None,
                },
                crate::BrokenLink {
                    kind: crate::BrokenLinkKind::TermReference,
                    target: "missing-term".to_string(),
                    span: None,
                },
            ]
        );
    }
    #[test]
    fn test_render_resolves_cross_directory_references_as_relative_links() {
        // Given a document in a subdirectory
        let doc = Document::new(
            "examples/team_b/index.rst".to_string(),
            vec![Node::paragraph(vec![rinx_ast::InlineNode::Reference {
                display: None,
                target: "target-in-a".to_string(),
                link: true,
                span: None,
                inventory: rinx_ast::InventorySelector::Any,
            }])],
        );

        let mut index = ProjectIndex::default();
        names_mut(&mut index).targets.insert(
            TargetName::new("target-in-a"),
            "examples/team_a/index.rst".to_string(),
        );

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then the link should point backwards up out of team_b/ and into team_a/
        assert_eq!(
            result,
            "<p><a href=\"../team_a/index.html#target-in-a\">target-in-a</a></p>\n"
        );
    }
    #[test]
    fn test_render_formats_external_hyperlink() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![
                Node::paragraph(vec![rinx_ast::InlineNode::Hyperlink {
                    text: vec![rinx_ast::InlineNode::Text("Python".to_string())],
                    target: rinx_ast::HyperlinkTarget::Reference(TargetName::new("Python")),
                    span: None,
                }]),
                Node::Target {
                    name: TargetName::new("Python").into(),
                    destination: Some(rinx_ast::LinkDestination::Uri(
                        "https://python.org".to_string(),
                    )),
                    block: None,
                },
            ],
        );

        // When
        let result = render(&doc, &ProjectIndex::default(), &doc.path).html;

        // Then
        assert_eq!(result, "<p><a href=\"https://python.org\">Python</a></p>\n");
    }
    #[test]
    fn test_render_links_each_documents_own_external_target() {
        // Given — CPython's `Python Packaging User Guide`_, which two
        // documents point at two different pages.
        let page = |path: &str, url: &str| {
            Document::new(
                path.to_string(),
                vec![
                    Node::paragraph(vec![rinx_ast::InlineNode::Hyperlink {
                        text: vec![rinx_ast::InlineNode::Text("guide".to_string())],
                        target: rinx_ast::HyperlinkTarget::Reference(TargetName::new(
                            "Python Packaging User Guide",
                        )),
                        span: None,
                    }]),
                    Node::Target {
                        name: TargetName::new("Python Packaging User Guide").into(),
                        destination: Some(rinx_ast::LinkDestination::Uri(url.to_string())),
                        block: None,
                    },
                ],
            )
        };
        let distributing = page("distributing.rst", "https://packaging.python.org/");
        let mac = page("mac.rst", "https://packaging.python.org/tutorials/");
        let index = ProjectIndex::default();

        // When
        let distributing_html = render(&distributing, &index, &distributing.path).html;
        let mac_html = render(&mac, &index, &mac.path).html;

        // Then
        assert!(distributing_html.contains("href=\"https://packaging.python.org/\""));
        assert!(mac_html.contains("href=\"https://packaging.python.org/tutorials/\""));
    }
    #[test]
    fn test_render_formats_direct_uri_hyperlink() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![Node::paragraph(vec![rinx_ast::InlineNode::Hyperlink {
                text: vec![rinx_ast::InlineNode::Text("Google".to_string())],
                target: rinx_ast::HyperlinkTarget::embedded(rinx_ast::LinkDestination::Uri(
                    "https://google.com".to_string(),
                )),
                span: None,
            }])],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(result, "<p><a href=\"https://google.com\">Google</a></p>\n");
    }
    #[test]
    fn test_render_formats_plantuml_with_relative_path() {
        // Given a document in a subdirectory
        let uml = Uml::new(UmlSource::PlantUml, "A -> B".to_string());
        let expected_hash = rinx_uml::expand(
            &uml,
            &rinx_uml::UmlContext::new(
                &ProjectIndex::default(),
                rinx_entity::EntitySchema::empty_ref(),
                "examples/team_b/index.rst",
            ),
        )
        .expect("expansion succeeds")
        .hash()
        .to_string();
        let doc = Document::new(
            "examples/team_b/index.rst".to_string(),
            vec![Node::directive(Directive::Uml(Box::new(uml)))],
        );

        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then the image src should point backwards up out of team_b/ and examples/ and into _images/
        let expected = format!(
            "<div class=\"plantuml-diagram\">\n  <img src=\"../../_images/{expected_hash}.svg\" alt=\"PlantUML Diagram\" />\n</div>\n"
        );
        assert_eq!(result, expected);
    }
    #[test]
    fn test_render_collects_an_anonymous_target_nested_in_a_list_item() {
        // Given an anonymous hyperlink target written inside a list item
        let doc = Document::new(
            "test.rst".to_string(),
            vec![
                Node::EnumeratedList {
                    start: Enumerator::new(EnumeratorSequence::Arabic, EnumeratorFormat::Period, 1)
                        .unwrap(),
                    items: vec![ListItem {
                        checkbox: None,
                        nodes: vec![Node::AnonymousTarget {
                            destination: Some(rinx_ast::LinkDestination::Uri(
                                "https://example.com/".to_string(),
                            )),
                            block: None,
                        }],
                        block: None,
                    }],
                    classes: Vec::new(),
                },
                Node::paragraph(vec![InlineNode::AnonymousReference {
                    text: "here".to_string(),
                    span: None,
                }]),
            ],
        );
        let index = ProjectIndex::default();

        // When rendering the document
        let result = render(&doc, &index, &doc.path).html;

        // Then the reference resolves: the collector descends into list items
        // rather than stopping at the container, as it once did
        assert!(result.contains("https://example.com/"), "{result}");
    }
    #[test]
    fn test_render_resolves_anonymous_links_in_order() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![
                Node::paragraph(vec![
                    InlineNode::AnonymousReference {
                        text: "First".to_string(),
                        span: None,
                    },
                    InlineNode::Text(" and ".to_string()),
                    InlineNode::AnonymousReference {
                        text: "Second".to_string(),
                        span: None,
                    },
                ]),
                Node::AnonymousTarget {
                    destination: Some(rinx_ast::LinkDestination::Uri(
                        "https://first.com".to_string(),
                    )),
                    block: None,
                },
                Node::AnonymousTarget {
                    destination: Some(rinx_ast::LinkDestination::Uri(
                        "https://second.com".to_string(),
                    )),
                    block: None,
                },
            ],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert!(result.contains("<a href=\"https://first.com\">First</a>"));
        assert!(result.contains("<a href=\"https://second.com\">Second</a>"));
    }
    #[test]
    fn test_render_anonymous_hyperlink_with_embedded_uri_does_not_consume_targets() {
        // Given
        let doc = Document::new(
            "test.rst".to_string(),
            vec![
                Node::paragraph(vec![
                    InlineNode::AnonymousHyperlink {
                        text: "Embedded".to_string(),
                        target: rinx_ast::LinkDestination::Uri("https://embedded.com".to_string()),
                        span: None,
                    },
                    InlineNode::Text(" then ".to_string()),
                    InlineNode::AnonymousReference {
                        text: "Reference".to_string(),
                        span: None,
                    },
                ]),
                Node::AnonymousTarget {
                    destination: Some(rinx_ast::LinkDestination::Uri(
                        "https://target.com".to_string(),
                    )),
                    block: None,
                },
            ],
        );
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert!(result.contains("<a href=\"https://embedded.com\">Embedded</a>"));
        assert!(result.contains("<a href=\"https://target.com\">Reference</a>"));
    }
    #[test]
    fn test_render_comment_produces_no_html() {
        // Given
        let doc = Document::new("test.rst".to_string(), vec![Node::Comment]);
        let index = ProjectIndex::default();

        // When
        let result = render(&doc, &index, &doc.path).html;

        // Then
        assert_eq!(result, "");
    }
}
