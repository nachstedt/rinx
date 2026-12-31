//! Parse-time configuration threaded through every block-level parser.
//!
//! Three things every nested parse needs to know: the domain a *bare* directive
//! or role resolves to, how to obtain the contents of a file a directive names
//! (`.. csv-table::`'s `:file:`, and the sources `.. include::` and
//! `.. literalinclude::` splice in), and where the lines it is walking sit in
//! the source. They travel together in a [`ParseCtx`] rather than as separate
//! parameters, so adding the next piece of parse-time configuration doesn't
//! touch two dozen signatures again.
//!
//! The loader is an injected trait object rather than a direct
//! `std::fs::read_to_string` call because this crate performs no I/O of its
//! own: it is also the live-preview path, where a document is parsed straight
//! from an editor buffer, and it is exercised by unit tests that must not
//! depend on the filesystem. `rinx` supplies the real
//! filesystem-backed loader.

use std::collections::BTreeMap;
use std::rc::Rc;

use rinx_ast::{
    BlockId, BlockKind, Domain, EntityId, FileId, ListedId, NameId, Position, SourceFormat, Span,
    SuppressionSite, TokenKind, TokenModifiers,
};
use rinx_entity::{EntitySchema, EntityType};
use rinx_markdown::{Feature, Syntax};

use crate::default_role::DefaultRole;
use crate::document_head::DocumentHead;
use crate::document_roles::DocumentRoles;
use crate::embedded_text::EmbeddedText;
use crate::example_pair::ExamplePair;
use crate::include_stack::IncludedPart;
use crate::line_shifts::LineShifts;
use crate::markdown_inclusion::MarkdownInclusion;
use crate::myst::{MarkdownState, OpenSubstitution};
use crate::nesting::MAX_NESTING;
use crate::parser_config::{MystConfig, ParserConfig};
use crate::read_files::ReadFiles;
use crate::syntax_recorder::SyntaxRecorder;
use crate::tab_expansion::TabColumns;
use crate::templating::TemplateMap;

/// A file read at parse time, and the identity the parser knows it by.
///
/// `id` is the loader's resolved, canonical name for the file — a path
/// relative to the source root — as opposed to `path` as the author wrote it,
/// which may be relative to whichever file the directive appeared in. Two
/// things need that canonical form: a nested `.. include::` resolves against
/// the file it is *written in*, and cycle detection compares files for
/// identity. Neither can work off the written text, since `../a/x.rst` and
/// `x.rst` may well be the same file.
pub struct LoadedFile {
    /// The resolved, source-root-relative path.
    pub id: String,
    /// The file's decoded contents.
    pub text: String,
}

/// Supplies the contents of a file named by a directive option or argument.
///
/// `path` is exactly the text the author wrote (e.g. `data/fruits.csv`);
/// resolving it is the implementation's job. `relative_to` is the [`id`] of
/// the file the directive was written in, or `None` for the document being
/// parsed — a nested include resolves against its own directory, as docutils
/// does. The error string is surfaced verbatim as a parse diagnostic, so it
/// should read as an explanation to the document's author.
///
/// [`id`]: LoadedFile::id
pub trait ParseFileLoader {
    /// # Errors
    ///
    /// Returns a human-readable explanation when the file cannot be read.
    fn load(&self, path: &str, relative_to: Option<&str>) -> Result<LoadedFile, String>;

    /// The [`id`](LoadedFile::id) [`Self::load`] would give the document
    /// being parsed, by which an include of the document in itself is told;
    /// `None` when it has none, and such an include is then told one level
    /// further down.
    fn document_id(&self) -> Option<String> {
        None
    }

    /// Told of a file the document names to parse its text as part of itself,
    /// `path` and `relative_to` being those of [`Self::load`]. It is told
    /// before the file is read, and even when a mistake then keeps it out of
    /// the document. A file that is only shown is not told of.
    fn note_included(&self, _path: &str, _relative_to: Option<&str>) {}

    /// The path by which the project names the file that [`Self::load`] or
    /// [`Self::document_id`] calls `id`. It differs when a file lies elsewhere
    /// than where the project has it.
    fn project_path(&self, id: &str) -> String {
        id.to_string()
    }
}

/// The default loader: refuses every request.
///
/// Used wherever no filesystem context exists — [`crate::parse`], the legacy
/// `process_rst()` path, and every unit test — so that a file-reading option in
/// those contexts produces an honest diagnostic instead of silently reading
/// something relative to the process's working directory.
pub struct RejectParseFiles;

impl ParseFileLoader for RejectParseFiles {
    fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedFile, String> {
        Err(format!(
            "cannot read '{path}': this parse was given no directory to resolve it against"
        ))
    }
}

/// Where the line slice a parser is currently walking sits in the original
/// document, so a local `(line, column)` can be translated back to a real
/// source position.
///
/// Both fields are the 1-based position, *in the original document*, of
/// `lines[0]`'s first character. A nested parse of a directive body or a list
/// item runs over a freshly built `Vec<&str>` whose indices start at zero
/// again, and several of those also strip a common indent — so a line offset
/// alone is not enough, and the column must be carried too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Origin {
    line: u32,
    column: u32,
    /// The column `lines[0]` starts at instead, when it differs from the
    /// lines below it — a directive whose content begins on its own marker
    /// line, after the `::`, while the rest is indented beneath it. See
    /// [`ParseCtx::hanging`].
    first_line_column: Option<u32>,
    /// Whether all of the text is said to be at this one place. See
    /// [`ParseCtx::pinned`].
    is_pinned: bool,
}

impl Origin {
    /// The start of a document or file: line 1, column 1.
    const START: Self = Self {
        line: 1,
        column: 1,
        first_line_column: None,
        is_pinned: false,
    };
}

/// A position, and the file it was measured in.
///
/// The two travel together because a [`TemplateMap`] answers both at once: the
/// line a rendered line came from and the template it was written in are one
/// lookup, and separating them would let a span carry one file's line number
/// under another file's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SourcePoint {
    /// Where in that file the position is.
    pub(crate) position: Position,
    /// The file, or `None` for the document being parsed.
    file: Option<FileId>,
}

impl SourcePoint {
    /// The span from here to `end`, measured in this point's file.
    ///
    /// The only way a [`Span`] is built in this crate, so that a span cannot
    /// be measured in one file and named after another: every span-building
    /// helper — [`ParseCtx::line_span`], the simple-table context's, the
    /// inline source map's — ends here, and the file arrives already attached
    /// to the point [`ParseCtx::position`] resolved.
    #[must_use]
    pub(crate) const fn to(self, end: Self) -> Span {
        Span::new(self.position, end.position).with_file(self.file)
    }
}

/// Text added to every document of a project, and the name its positions are
/// reported under: Sphinx's `rst_prolog` and `rst_epilog`.
///
/// The name becomes the [`FileId`] of everything parsed from the text, so a
/// diagnostic in it names the text rather than a line of the document it was
/// added to — the build passes the file the text was read from, the language
/// server Sphinx's own `<rst_prolog>`. See `crate::blocks::splice`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplicedText<'a> {
    /// What a span inside the text names as its file.
    pub name: &'a str,
    /// The reStructuredText itself.
    pub text: &'a str,
}

/// Whether a section title may stand in the lines being parsed.
///
/// docutils' `match_titles`: a document's own lines may hold titles, and
/// every nested parse — a block quote, a list item, a table cell, a
/// directive's body — may not, unless the directive opts in. Sphinx's object
/// descriptions do, and the splicing directives keep whatever surrounds them.
/// An enum rather than a `bool` so a call site reads as the rule it applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SectionTitles {
    Allowed,
    Forbidden,
}

/// Configuration for one parse, borrowed by every block-level parser.
pub struct ParseCtx<'a> {
    /// The domain a bare (unprefixed) directive or role resolves to.
    pub default_domain: Domain,
    /// How to read a file named by a directive — only ever through
    /// [`ParseCtx::load_file`], which reads its line endings as the document's.
    files: &'a dyn ParseFileLoader,
    /// The files read so far, set by [`crate::parse`]; without it, each is
    /// read whenever it is asked for.
    read_files: Option<&'a ReadFiles>,
    /// The project's entity meta-model, which is what tells this parse that
    /// `.. req::` is a directive at all.
    ///
    /// Empty for a project that declares no entities, in which case every
    /// entity lookup misses and parsing behaves exactly as it did before the
    /// feature existed.
    pub schema: &'a EntitySchema,
    /// The document being parsed, as the project knows it.
    ///
    /// Needed only by generated entity ids, which hash it so that the first
    /// unnamed `.. req::` of two different documents cannot collide. Set by
    /// [`crate::parse`] from the path it is already given, so no
    /// caller has to remember to supply it twice.
    pub doc_path: &'a str,
    /// The markup the lines being parsed are written in: that of the document,
    /// which its path says.
    format: SourceFormat,
    /// What the Markdown read so far has defined and used up. State like
    /// [`Self::document_roles`], and set by [`crate::parse`] the same way.
    markdown: Option<&'a MarkdownState>,
    /// How the Markdown being read fits the page, when an `{include}` says so.
    markdown_inclusion: MarkdownInclusion<'a>,
    /// See [`Self::substituted`].
    open_substitution: Option<&'a OpenSubstitution<'a>>,
    /// Whether the document's source is rendered as a Jinja template before
    /// it is parsed, and the names such a template may read.
    ///
    /// Off unless the library asked for it: a document is free to contain
    /// `{{` and `{%` as text, and most do not mean Jinja by them. See
    /// [`crate::templating`].
    pub jinja: Option<&'a [(String, String)]>,
    /// The entity type whose body is currently being parsed, if any.
    ///
    /// This is what makes a section sub-directive recognisable *only* inside
    /// the entity that declares it: `.. verification-criteria::` written at
    /// top level matches nothing and is diagnosed, rather than silently
    /// rendering as an unknown directive. Cleared again inside a section's own
    /// body, so sections cannot nest.
    pub enclosing_entity: Option<&'a EntityType>,
    /// The *id* of that same entity, when one is known.
    ///
    /// Kept beside the type rather than derived from it because they answer
    /// different questions and have different lifetimes: the type decides
    /// which section names are legal, and is cleared inside a section's body so
    /// sections cannot nest; the id decides what an `.. entity-arch::` draws,
    /// and must survive into a section body — a diagram written under
    /// `.. verification-criteria::` is still a diagram of the entity it sits
    /// in.
    pub enclosing_entity_id: Option<&'a EntityId>,
    /// Whether the lines being parsed are the body of a `.. grid::`.
    ///
    /// Only a `.. grid-item::` asks: sphinx-design warns when one is written
    /// with any other parent, and this is the parser's way of knowing. It is
    /// *not* cleared by [`Self::inside_entity`] and friends for the same
    /// reason [`Self::enclosing_entity_id`] is not — but it is cleared by an
    /// item's own body, since a grid-item does not make its content a row.
    pub in_grid_row: bool,
    /// The `.. markup-example::` whose content the lines being parsed are, which
    /// collects the sources written there. Only that content's own directives
    /// ask: what is written inside any of them is no part of the pair.
    example_pair: Option<&'a ExamplePair>,
    /// Names a `.. needimport::` may write instead of a path, each already
    /// resolved to a source-root-relative file — the schema's `[import_keys]`
    /// table, which is sphinx-needs' `needs_import_keys`.
    ///
    /// Resolved before it gets here: the values are written relative to the
    /// schema file, and only the worker knows where that is. This crate reads
    /// a map it can hand straight to [`ParseFileLoader::load`] with no anchor.
    pub import_keys: &'a BTreeMap<String, String>,
    /// The library's `rinx_parser.toml`: the roles it ignores, and whether
    /// its prose is set in smart typography.
    config: &'a ParserConfig,
    /// How the Markdown of this page is read, when its front matter changes what
    /// the library's configuration says.
    page_myst: Option<&'a MystConfig>,
    /// What Markdown is read here besides what [`Self::myst_config`] says.
    added_syntax: Syntax,
    /// The role a bare `` `text` `` is read as until a `.. default-role::`
    /// says otherwise: the library's `default_role`, Sphinx's `conf.py`
    /// setting of the same name. `title-reference` unless one is given.
    configured_default_role: &'a DefaultRole,
    /// The roles the document has defined so far with `.. role::`, and the
    /// default role a `.. default-role::` has chosen.
    ///
    /// Unlike every other field this is *state*, not configuration: the two
    /// directives fill it in and the inline scan of every later paragraph
    /// reads it, which is what makes them apply from where they are written
    /// onwards — see [`crate::document_roles`]. Set by
    /// [`crate::parse`], which owns one table per document; a context
    /// built without it defines no roles and keeps the configured default.
    document_roles: Option<&'a DocumentRoles>,
    /// The head of the document, where a field list is its metadata; `None`
    /// inside a container, whose field lists never are. State like
    /// [`Self::document_roles`], and set by [`crate::parse`] the same way.
    document_head: Option<&'a DocumentHead>,
    /// Where the document's markup is recorded as it is read — the blocks an
    /// editor folds and the names it colours. State like
    /// [`Self::document_roles`], and set by [`crate::parse`] the same
    /// way; a context built without it records nothing.
    syntax: Option<&'a SyntaxRecorder>,
    /// The text parsed ahead of the document's own, after its leading
    /// metadata: Sphinx's `rst_prolog`.
    ///
    /// Read once, by [`crate::parse`]; an included fragment's context
    /// has none, as Sphinx adds it to documents only.
    prolog: Option<SplicedText<'a>>,
    /// The text parsed after the document's own: Sphinx's `rst_epilog`.
    epilog: Option<SplicedText<'a>>,
    /// Where the current line slice came from, or `None` when it came from
    /// nowhere in the source — see [`Self::synthetic`].
    origin: Option<Origin>,
    /// The file the current lines were read from, or `None` for the document
    /// itself. Stamped onto every [`Span`] this context builds, which is what
    /// lets a diagnostic about included content name the file it is really in
    /// — see [`Span::file`].
    file: Option<FileId>,
    /// That same file as the loader's id, for resolving a nested include
    /// against the file it is written in.
    ///
    /// Kept beside [`Self::file`] rather than derived from it because the two
    /// answer different questions: an id addresses the *filesystem*, and a
    /// [`FileId`] addresses the document's own table. Only the loader can turn
    /// one into the other.
    current_file: Option<&'a str>,
    /// The parts of files currently being included, outermost first — the
    /// chain an `.. include::` would extend. A part already in it would close
    /// a cycle, so this is what makes that detectable at all.
    include_stack: &'a [IncludedPart],
    /// Where each line of the text being parsed came from, when a Jinja pass
    /// rewrote it — see [`crate::templating`].
    ///
    /// Present only on the document's own context. A Jinja pass moves lines
    /// around freely, so unlike [`Self::origin`] this mapping is not an offset
    /// and cannot compose; it is consulted once, at the end of
    /// [`Self::position`], after every nested offset has been added.
    template_map: Option<&'a TemplateMap>,
    /// Where the tabs stood in the text being parsed, which were expanded
    /// before its lines were read — see [`crate::tab_expansion`]. `None` for a
    /// prolog or epilog, whose tabs are kept.
    ///
    /// Like [`Self::template_map`] it is not an offset: it is keyed by the
    /// text's own lines and consulted once, at the end of [`Self::position`],
    /// so a column of the expanded text is reported in the file's characters.
    /// A Jinja pass runs before the tabs are expanded, so a column passes
    /// through this first and through the template map second.
    tab_columns: Option<&'a TabColumns>,
    /// How far the lines of the table cell being parsed are written from the
    /// display column the cell starts at — see [`crate::line_shifts`]. Keyed
    /// by the parsed text's own lines, and added to a column before its tabs
    /// are undone.
    line_shifts: Option<&'a LineShifts>,
    /// Where the text being parsed is written, when it is embedded in a text
    /// of another format — see [`Self::embedded`]. Consulted last, instead of
    /// [`Self::template_map`], which is then the business of the text around.
    embedded_text: Option<&'a EmbeddedText<'a>>,
    /// Whether a section title may stand here — see [`SectionTitles`].
    ///
    /// Not changed by [`Self::nested`], which only re-bases positions: the
    /// document's own top level is parsed through it too. A container
    /// forbids titles where it is entered, with
    /// [`Self::without_section_titles`].
    section_titles: SectionTitles,
    /// How many blocks the lines being parsed are nested in, each
    /// `.. include::` around them counting as one — see [`crate::nesting`].
    nesting: usize,
    /// Whether a block parsed here is one a `.. noqa:` could be written
    /// before — not inside a table's cell, whose lines are rows of the
    /// table. See [`Self::in_table_cell`].
    writable_suppressions: bool,
    /// See [`Self::for_quoted_text`].
    is_quoted_text: bool,
}

/// The map a context built without a schema points at.
///
/// A borrowed field needs something to borrow, and allocating an empty map per
/// context would be waste — the same reason [`EntitySchema::empty_ref`] exists.
fn empty_import_keys() -> &'static BTreeMap<String, String> {
    static EMPTY: std::sync::OnceLock<BTreeMap<String, String>> = std::sync::OnceLock::new();
    EMPTY.get_or_init(BTreeMap::new)
}

impl Default for ParseCtx<'_> {
    /// A context that resolves bare constructs in the Python domain, as
    /// Sphinx's default `primary_domain` does, and has no filesystem access.
    fn default() -> Self {
        Self::with_domain(Domain::Py)
    }
}

impl<'a> ParseCtx<'a> {
    /// A context that resolves bare constructs in `default_domain` and has no
    /// filesystem access.
    #[must_use]
    pub fn with_domain(default_domain: Domain) -> Self {
        Self::new(default_domain, &RejectParseFiles)
    }

    /// A context that resolves bare constructs in `default_domain` and reads
    /// files through `files`.
    #[must_use]
    pub fn new(default_domain: Domain, files: &'a dyn ParseFileLoader) -> Self {
        Self {
            default_domain,
            files,
            read_files: None,
            schema: EntitySchema::empty_ref(),
            doc_path: "",
            format: SourceFormat::Rst,
            markdown: None,
            markdown_inclusion: MarkdownInclusion::default(),
            open_substitution: None,
            jinja: None,
            enclosing_entity: None,
            enclosing_entity_id: None,
            in_grid_row: false,
            example_pair: None,
            import_keys: empty_import_keys(),
            config: ParserConfig::empty_ref(),
            page_myst: None,
            added_syntax: Syntax::NONE,
            configured_default_role: &DefaultRole::TITLE_REFERENCE,
            document_roles: None,
            document_head: None,
            syntax: None,
            prolog: None,
            epilog: None,
            origin: Some(Origin::START),
            file: None,
            current_file: None,
            include_stack: &[],
            template_map: None,
            tab_columns: None,
            line_shifts: None,
            embedded_text: None,
            section_titles: SectionTitles::Allowed,
            nesting: 0,
            writable_suppressions: true,
            is_quoted_text: false,
        }
    }

    /// The same context, parsing the document at `doc_path`, in the format of
    /// its suffix. Text at any other path is reStructuredText.
    #[must_use]
    pub(crate) fn for_document(&self, doc_path: &'a str) -> Self {
        Self {
            doc_path,
            format: SourceFormat::of_path(doc_path).unwrap_or(SourceFormat::Rst),
            ..*self
        }
    }

    /// The markup the lines being parsed are written in.
    #[must_use]
    pub(crate) const fn format(&self) -> SourceFormat {
        self.format
    }

    /// The same context, its lines written in `format`.
    ///
    /// What a page's front matter says of its Markdown does not reach through
    /// reStructuredText: MyST-Parser reads a file included there on its own.
    #[must_use]
    pub(crate) fn with_format(&self, format: SourceFormat) -> Self {
        Self {
            format,
            page_myst: self.page_myst_in(format),
            ..*self
        }
    }

    /// What is left of the page's own settings in a text written in `format`.
    fn page_myst_in(&self, format: SourceFormat) -> Option<&'a MystConfig> {
        self.page_myst.filter(|_| format == SourceFormat::Markdown)
    }

    /// How the Markdown this context reads fits the page.
    #[must_use]
    pub(crate) const fn markdown_inclusion(&self) -> MarkdownInclusion<'a> {
        self.markdown_inclusion
    }

    /// The same context, whose Markdown fits the page as `inclusion` says.
    #[must_use]
    pub(crate) fn with_markdown_inclusion(&self, inclusion: MarkdownInclusion<'a>) -> Self {
        Self {
            markdown_inclusion: inclusion,
            ..*self
        }
    }

    /// The same context for the content of a directive, whose headings
    /// `:heading-offset:` leaves alone, as in MyST-Parser.
    #[must_use]
    pub(crate) fn without_heading_offset(&self) -> Self {
        self.with_markdown_inclusion(MarkdownInclusion {
            heading_offset: 0,
            ..self.markdown_inclusion
        })
    }

    /// The directive `name` for a message to name it by, spelled as the
    /// format of the lines being parsed writes it. The one place a construct
    /// is spelled for a reader: an author of Markdown is not told about a
    /// `.. note::` they never wrote.
    #[must_use]
    pub(crate) fn directive(&self, name: &str) -> String {
        self.format.directive(name)
    }

    /// The same context, reading and filling in the document's `state` of
    /// Markdown. Borrows as [`Self::with_document_roles`] does.
    #[must_use]
    pub(crate) fn with_markdown_state<'b>(&'b self, state: &'b MarkdownState) -> ParseCtx<'b> {
        ParseCtx {
            markdown: Some(state),
            ..*self
        }
    }

    /// The context for a text that a substitution of Markdown stands for, `open`,
    /// which is written at `place`: all of it is reported there. No markup of
    /// it is written there, so that none is recorded for an editor.
    #[must_use]
    pub(crate) fn substituted<'b>(
        &'b self,
        place: Option<Span>,
        open: &'b OpenSubstitution<'b>,
    ) -> ParseCtx<'b> {
        ParseCtx {
            origin: place.map(|place| Origin {
                line: place.start.line,
                column: place.start.column,
                first_line_column: None,
                is_pinned: true,
            }),
            file: place.and_then(|place| place.file),
            template_map: None,
            tab_columns: None,
            line_shifts: None,
            embedded_text: None,
            open_substitution: Some(open),
            ..*self
        }
    }

    /// The innermost substitution that the lines being parsed stand for.
    #[must_use]
    pub(crate) const fn open_substitution(&self) -> Option<&'a OpenSubstitution<'a>> {
        self.open_substitution
    }

    /// Whether [`Self::myst_config`] is that of the page itself.
    #[must_use]
    pub(crate) const fn has_page_myst(&self) -> bool {
        self.page_myst.is_some()
    }

    /// Whether the lines being parsed are written elsewhere than they are said
    /// to be.
    const fn is_substituted(&self) -> bool {
        self.open_substitution.is_some()
    }

    /// The document's state of Markdown, or `None` when this parse keeps none.
    #[must_use]
    pub(crate) const fn markdown_state(&self) -> Option<&'a MarkdownState> {
        self.markdown
    }

    /// The same context, recording and reading the document's `.. role::`
    /// definitions in `roles`.
    ///
    /// Borrows for a possibly shorter lifetime than `'a` because the caller
    /// owns the table for the length of one parse, as [`Self::included`]'s
    /// caller owns the include stack.
    #[must_use]
    pub(crate) fn with_document_roles<'b>(&'b self, roles: &'b DocumentRoles) -> ParseCtx<'b> {
        ParseCtx {
            document_roles: Some(roles),
            ..*self
        }
    }

    /// The same context, reading a file only if it is not among `files` yet.
    /// Borrows as [`Self::with_document_roles`] does.
    #[must_use]
    pub(crate) fn with_read_files<'b>(&'b self, files: &'b ReadFiles) -> ParseCtx<'b> {
        ParseCtx {
            read_files: Some(files),
            ..*self
        }
    }

    /// The same context, its lines standing at `head` of the document while
    /// that is open, or at none.
    #[must_use]
    pub(crate) fn with_document_head(&self, head: Option<&'a DocumentHead>) -> Self {
        Self {
            document_head: head,
            ..*self
        }
    }

    /// The head of the document this context's lines stand at, or `None`
    /// inside a container.
    #[must_use]
    pub(crate) const fn document_head(&self) -> Option<&'a DocumentHead> {
        self.document_head
    }

    /// The same context, recording the document's markup into `syntax`.
    ///
    /// Borrows for a possibly shorter lifetime than `'a`, as
    /// [`Self::with_document_roles`] does.
    #[must_use]
    pub(crate) fn with_syntax_recorder<'b>(&'b self, syntax: &'b SyntaxRecorder) -> ParseCtx<'b> {
        ParseCtx {
            syntax: Some(syntax),
            ..*self
        }
    }

    /// Records a block of `kind` over `lines`, when this parse records its
    /// syntax and the lines came from the source.
    pub(crate) fn record_block(&self, kind: BlockKind, lines: Option<Span>) {
        if let (Some(syntax), Some(lines), false) = (self.syntax, lines, self.is_substituted()) {
            syntax.block(kind, lines);
        }
    }

    /// Records a token of `kind`, with `modifiers`, at `span`, when this parse
    /// records its syntax and the token came from the source.
    pub(crate) fn record_token(
        &self,
        kind: TokenKind,
        modifiers: TokenModifiers,
        span: Option<Span>,
    ) {
        if let (Some(syntax), Some(span), false) = (self.syntax, span, self.is_substituted()) {
            syntax.token(kind, modifiers, span);
        }
    }

    /// Records that the link at `link` has its destination written at
    /// `destination`, when this parse records its syntax and both came from the
    /// source.
    pub(crate) fn record_link_destination(&self, link: Option<Span>, destination: Option<Span>) {
        if let (Some(syntax), Some(link), Some(destination), false) =
            (self.syntax, link, destination, self.is_substituted())
        {
            syntax.link_destination(link, destination);
        }
    }

    /// Records a link that raw HTML writes to `href`, its tag at `span`, when
    /// this parse records a source map. One in what a substitution inserts is
    /// on the page as much as any.
    pub(crate) fn record_html_link(&self, href: &str, span: Option<Span>) {
        if let (Some(syntax), Some(span)) = (self.syntax, span) {
            syntax.html_link(href.to_string(), span);
        }
    }

    /// What `parse` returns, without the links of raw HTML it reads: for text
    /// the page shows without its tags.
    pub(crate) fn without_html_links<T>(&self, parse: impl FnOnce() -> T) -> T {
        let count = self.syntax.map(SyntaxRecorder::html_link_count);
        let parsed = parse();
        if let (Some(syntax), Some(count)) = (self.syntax, count) {
            syntax.keep_html_links(count);
        }
        parsed
    }

    /// Records the ids that the relation option at `option` lists, when this
    /// parse records a source map and the option came from the source.
    pub(crate) fn record_listed_ids(&self, option: Option<Span>, ids: Vec<ListedId>) {
        if let (Some(syntax), Some(option)) = (self.syntax, option) {
            syntax.listed_ids(option, ids);
        }
    }

    /// Records a use of the ignored role `name` at `span`, when this parse
    /// records its syntax and the role came from the source.
    pub(crate) fn record_ignored_role(&self, name: &str, span: Option<Span>) {
        if let (Some(syntax), Some(span)) = (self.syntax, span) {
            syntax.ignored_role(name, span);
        }
    }

    /// Records a name written as exactly the characters of `span`, yielding
    /// the id its [`rinx_ast::Named`] value carries — `None` when this parse
    /// records no source map or the name came from no source line.
    pub(crate) fn record_name(&self, span: Option<Span>) -> Option<NameId> {
        Some(self.syntax?.name(span?))
    }

    /// Records a block written over `lines`, yielding the id its node
    /// carries — `None` when this parse records no source map or the block
    /// came from no source line.
    pub(crate) fn record_block_lines(&self, lines: Option<Span>) -> Option<BlockId> {
        Some(self.syntax?.block_lines(lines?))
    }

    /// Records a block a `.. noqa:` written before it would cover, when this
    /// parse records a source map and a comment can be written here.
    pub(crate) fn record_suppression_site(&self, site: SuppressionSite) {
        if let (Some(syntax), true) = (self.syntax, self.writable_suppressions) {
            syntax.suppression_site(site);
        }
    }

    /// The roles the document has defined so far, or `None` when this parse
    /// keeps no table.
    #[must_use]
    pub(crate) const fn document_roles(&self) -> Option<&'a DocumentRoles> {
        self.document_roles
    }

    /// The same context, under the library's parse configuration.
    #[must_use]
    pub fn with_parser_config(self, config: &'a ParserConfig) -> Self {
        Self { config, ..self }
    }

    /// Whether the library's parse configuration ignores the role `name`.
    #[must_use]
    pub(crate) fn ignores_role(&self, name: &str) -> bool {
        self.config.ignored_roles.contains(name)
    }

    /// The library's parse configuration.
    #[must_use]
    pub(crate) const fn parser_config(&self) -> &ParserConfig {
        self.config
    }

    /// The same context, its Markdown read as `config` says, which the page
    /// chose. Borrows as [`Self::with_document_roles`] does.
    #[must_use]
    pub(crate) fn with_page_myst<'b>(&'b self, config: &'b MystConfig) -> ParseCtx<'b> {
        ParseCtx {
            page_myst: Some(config),
            ..*self
        }
    }

    /// How Markdown is read here.
    #[must_use]
    pub(crate) fn myst_config(&self) -> &'a MystConfig {
        self.page_myst.unwrap_or(&self.config.myst)
    }

    /// The syntax that Markdown is read with here.
    #[must_use]
    pub(crate) fn markdown_syntax(&self) -> Syntax {
        self.myst_config().syntax().with_all(self.added_syntax)
    }

    /// The same context, in whose Markdown an `<img>` is an image whether or not
    /// the extension `html_image` is on.
    #[must_use]
    pub(crate) fn with_html_images(&self) -> Self {
        Self {
            added_syntax: Syntax::NONE.with(Feature::HtmlImage),
            ..*self
        }
    }

    /// Whether prose is set in smart typography.
    #[must_use]
    pub(crate) const fn smartquotes(&self) -> bool {
        self.config.smartquotes
    }

    /// The same context, reading a bare `` `text` `` as `role` until a
    /// `.. default-role::` says otherwise.
    #[must_use]
    pub fn with_default_role(self, role: &'a DefaultRole) -> Self {
        Self {
            configured_default_role: role,
            ..self
        }
    }

    /// The role a bare `` `text` `` is read as at this point of the document:
    /// the last `.. default-role::`'s choice, else the configured one.
    #[must_use]
    pub(crate) fn default_role(&self) -> DefaultRole {
        self.document_roles
            .and_then(DocumentRoles::default_role)
            .unwrap_or_else(|| self.configured_default_role.clone())
    }

    /// The same context, parsing `prolog` ahead of each document's own text.
    #[must_use]
    pub fn with_prolog(self, prolog: SplicedText<'a>) -> Self {
        Self {
            prolog: Some(prolog),
            ..self
        }
    }

    /// The same context, parsing `epilog` after each document's own text.
    #[must_use]
    pub fn with_epilog(self, epilog: SplicedText<'a>) -> Self {
        Self {
            epilog: Some(epilog),
            ..self
        }
    }

    /// The text parsed ahead of the document's own, if any.
    #[must_use]
    pub(crate) const fn prolog(&self) -> Option<SplicedText<'a>> {
        self.prolog
    }

    /// The text parsed after the document's own, if any.
    #[must_use]
    pub(crate) const fn epilog(&self) -> Option<SplicedText<'a>> {
        self.epilog
    }

    /// The same context, parsing against `schema`.
    #[must_use]
    pub fn with_schema(self, schema: &'a EntitySchema) -> Self {
        Self { schema, ..self }
    }

    /// The same context, with the schema's `[import_keys]` resolved for a
    /// `.. needimport::` to look an alias up in.
    ///
    /// Separate from [`Self::with_schema`] even though the table is declared
    /// in the schema file, because what belongs here is the *resolved* map and
    /// the schema holds the values as written — see
    /// `commands::entity_schema::resolve_import_keys`.
    #[must_use]
    pub fn with_import_keys(self, import_keys: &'a BTreeMap<String, String>) -> Self {
        Self {
            import_keys,
            ..self
        }
    }

    /// The same context, rendering each document's source as a Jinja template
    /// first, with `context` bound for it to read.
    #[must_use]
    pub fn with_jinja(self, context: &'a [(String, String)]) -> Self {
        Self {
            jinja: Some(context),
            ..self
        }
    }

    /// The context for parsing text a Jinja pass produced, whose lines `map`
    /// traces back to the files they were written in.
    ///
    /// Borrows for a possibly shorter lifetime than `'a` because the map is
    /// built during the parse it configures, exactly as
    /// [`included`](Self::included)'s stack is.
    #[must_use]
    pub(crate) fn templated<'b>(&'b self, map: &'b TemplateMap) -> ParseCtx<'b> {
        ParseCtx {
            template_map: Some(map),
            ..*self
        }
    }

    /// The same context, reporting each column of a tab-expanded line at the
    /// character of the file it was expanded from.
    #[must_use]
    pub(crate) fn with_tab_columns<'b>(&'b self, columns: &'b TabColumns) -> ParseCtx<'b> {
        ParseCtx {
            tab_columns: Some(columns),
            ..*self
        }
    }

    /// The shifts of a table cell's lines, the first of them this slice's
    /// `first_line`: `starts` pairs the display column the cell starts at with
    /// the index of the character written there. Those of a cell this one is
    /// nested in are added.
    pub(crate) fn line_shifts(
        &self,
        first_line: usize,
        starts: impl Iterator<Item = (usize, usize)>,
    ) -> LineShifts {
        // Without an origin no position is ever reported.
        let first = self.origin.map_or(0, |origin| {
            origin.line + u32::try_from(first_line).unwrap_or(0)
        });
        let shifts = starts.zip(first..).map(|((column, character), line)| {
            let own = i32::try_from(character).unwrap_or(0) - i32::try_from(column).unwrap_or(0);
            own + self.line_shifts.map_or(0, |outer| outer.at(line))
        });
        LineShifts::new(first, shifts.collect())
    }

    /// This context for a cell whose lines are written `shifts` away from its
    /// display column.
    pub(crate) fn with_line_shifts<'b>(&'b self, shifts: &'b LineShifts) -> ParseCtx<'b> {
        ParseCtx {
            line_shifts: Some(shifts),
            ..*self
        }
    }

    /// `text`, which starts at `local_column` of `local_line`, with the tabs it
    /// was written with: in parts, each with how many columns of `text` are
    /// before it.
    ///
    /// For a directive reading its content as data in which a tab means
    /// something other than the whitespace it is expanded to.
    #[must_use]
    pub(crate) fn parts_with_tabs(
        &self,
        local_line: usize,
        local_column: usize,
        text: &str,
    ) -> Vec<(usize, String)> {
        if self.origin.is_some_and(|origin| origin.is_pinned) {
            return vec![(0, text.to_string())];
        }
        match (
            self.tab_columns,
            self.parsed_position(local_line, local_column),
        ) {
            (Some(columns), Some(start)) => columns.parts_with_tabs(start.line, start.column, text),
            _ => vec![(0, text.to_string())],
        }
    }

    /// The context for parsing the body of an entity of `entity_type`.
    #[must_use]
    pub(crate) fn inside_entity(&self, entity_type: &'a EntityType) -> Self {
        Self {
            enclosing_entity: Some(entity_type),
            ..*self
        }
    }

    /// The same context, recording *which* entity is being parsed.
    ///
    /// Separate from [`Self::inside_entity`] because the id is only known
    /// after the entity's options have been read, while the type is known from
    /// its directive name — and because, unlike the type, the id survives into
    /// a section body.
    #[must_use]
    pub(crate) fn inside_entity_id(&self, id: &'a EntityId) -> Self {
        Self {
            enclosing_entity_id: Some(id),
            ..*self
        }
    }

    /// Whether a section title may stand in the lines this context parses.
    #[must_use]
    pub(crate) const fn section_titles(&self) -> SectionTitles {
        self.section_titles
    }

    /// The same context, with `titles` deciding whether a section title may
    /// stand in its lines — for a construct that keeps the permission of
    /// whatever surrounds it, as a splicing directive does.
    #[must_use]
    pub(crate) fn with_section_titles(&self, titles: SectionTitles) -> Self {
        Self {
            section_titles: titles,
            ..*self
        }
    }

    /// The context for the blocks inside those this one parses, or `None`
    /// when this one's lines are nested too deeply to be parsed themselves.
    #[must_use]
    pub(crate) fn one_level_deeper(&self) -> Option<Self> {
        (self.nesting <= MAX_NESTING).then(|| Self {
            nesting: self.nesting + 1,
            ..*self
        })
    }

    /// How many levels a block read under this context may nest in itself,
    /// for a construct whose nesting no nested parse counts.
    #[must_use]
    pub(crate) const fn nesting_left(&self) -> usize {
        (MAX_NESTING + 1).saturating_sub(self.nesting)
    }

    /// The context for a container's content, in which a section title may
    /// not stand: docutils' default for every nested parse. Nor is a field
    /// list in there the document's metadata.
    #[must_use]
    pub(crate) fn without_section_titles(&self) -> Self {
        Self {
            document_head: None,
            ..self.with_section_titles(SectionTitles::Forbidden)
        }
    }

    /// The context for a table cell's content, before whose blocks no
    /// `.. noqa:` can be written: a line added there would be a line of the
    /// table. A comment before the table covers them.
    #[must_use]
    pub(crate) fn in_table_cell(&self) -> Self {
        self.without_suppression_sites()
    }

    /// The same context, before whose blocks no `.. noqa:` can be written.
    #[must_use]
    pub(crate) fn without_suppression_sites(&self) -> Self {
        Self {
            writable_suppressions: false,
            ..*self
        }
    }

    /// The context for parsing the body of a `.. grid::`, in which a
    /// `.. grid-item::` is the expected child.
    #[must_use]
    pub(crate) fn inside_grid_row(&self) -> Self {
        Self {
            in_grid_row: true,
            ..*self
        }
    }

    /// The context for parsing the body of a `.. grid-item::`, which is
    /// content rather than a row — an item written inside an item is as
    /// misplaced as one written at top level.
    #[must_use]
    pub(crate) fn outside_grid_row(&self) -> Self {
        Self {
            in_grid_row: false,
            ..*self
        }
    }

    /// The context for parsing the content of the `.. markup-example::` that
    /// collects its sources in `pair`.
    #[must_use]
    pub(crate) fn inside_example_pair<'b>(&'b self, pair: &'b ExamplePair) -> ParseCtx<'b> {
        ParseCtx {
            example_pair: Some(pair),
            ..*self
        }
    }

    /// The context for parsing what is written inside a directive, which is no
    /// source of the pair the directive may be part of.
    #[must_use]
    pub(crate) fn outside_example_pair(&self) -> Self {
        Self {
            example_pair: None,
            ..*self
        }
    }

    /// The pair of sources that a directive written here belongs to.
    #[must_use]
    pub(crate) const fn example_pair(&self) -> Option<&'a ExamplePair> {
        self.example_pair
    }

    /// The context for parsing a section's own body.
    ///
    /// Clears the enclosing entity *type*, so a section sub-directive written
    /// inside a section is not recognised — sections are one level deep by
    /// design, and the alternative is a nesting whose rendering has no meaning.
    ///
    /// The id is deliberately kept: a section's body is still the entity's
    /// content, so an `.. entity-arch::` written there draws the entity it
    /// sits in rather than reporting that it sits in none.
    #[must_use]
    pub(crate) fn outside_entity(&self) -> Self {
        Self {
            enclosing_entity: None,
            ..*self
        }
    }

    /// The context for a nested parse over a line slice that begins
    /// `line_offset` lines below this one's first line, and whose lines have
    /// had `column_offset` leading characters stripped.
    ///
    /// Offsets compose, so nesting a body inside a body inside a list item
    /// still lands on the right source position.
    #[must_use]
    pub(crate) fn nested(&self, line_offset: usize, column_offset: usize) -> Self {
        Self {
            origin: self.origin.map(|origin| {
                if origin.is_pinned {
                    return origin;
                }
                let column_offset = u32::try_from(column_offset).unwrap_or(0);
                Origin {
                    line: origin.line + u32::try_from(line_offset).unwrap_or(0),
                    column: origin.column + column_offset,
                    // Only the slice's first line hangs, so a slice starting
                    // on any later line has none.
                    first_line_column: origin
                        .first_line_column
                        .filter(|_| line_offset == 0)
                        .map(|column| column + column_offset),
                    is_pinned: false,
                }
            }),
            ..*self
        }
    }

    /// The context for a nested parse over a line slice that begins
    /// `line_offset` lines below this one's first line, whose first line
    /// starts `first_line_column` characters in, and whose remaining lines
    /// have had `column_offset` leading characters stripped.
    ///
    /// The shape of a directive whose content starts on its marker line:
    /// `.. seealso:: text` puts the first content line after the `::`, while
    /// any continuation sits at the body's indent. A single column cannot
    /// place both, and getting the first wrong would misplace every
    /// diagnostic about a role written there.
    #[must_use]
    pub(crate) fn hanging(
        &self,
        line_offset: usize,
        first_line_column: usize,
        column_offset: usize,
    ) -> Self {
        let nested = self.nested(line_offset, column_offset);
        Self {
            origin: nested.origin.map(|origin| Origin {
                first_line_column: self.origin.map(|outer| {
                    // Measured from wherever the outer slice's line
                    // `line_offset` starts, which is itself hanging when that
                    // is its first line.
                    let base = outer
                        .first_line_column
                        .filter(|_| line_offset == 0)
                        .unwrap_or(outer.column);
                    base + u32::try_from(first_line_column).unwrap_or(0)
                }),
                ..origin
            }),
            ..nested
        }
    }

    /// The context for a nested parse over lines that exist nowhere in the
    /// source — today only the prose `.. needimport::` takes from JSON.
    ///
    /// Everything parsed under it reports positionless diagnostics, which is
    /// honest: pointing at a line of the `.rst` that does not contain the
    /// offending text would be worse than pointing nowhere.
    #[must_use]
    pub(crate) fn synthetic(&self) -> Self {
        Self {
            origin: None,
            ..*self
        }
    }

    /// The context for reading a text in `format` that an error block in the
    /// lines of this one quotes, inside `level` of them, to learn what it says.
    ///
    /// It has the configuration of the document but adds nothing to it: what the
    /// text defines goes to `roles` and `markdown`, no place in it is recorded,
    /// and it reads no files.
    #[must_use]
    pub(crate) fn for_quoted_text<'b>(
        &'b self,
        format: SourceFormat,
        level: usize,
        roles: &'b DocumentRoles,
        markdown: &'b MarkdownState,
    ) -> ParseCtx<'b> {
        ParseCtx {
            default_domain: self.default_domain,
            schema: self.schema,
            format,
            config: self.config,
            page_myst: self.page_myst_in(format),
            configured_default_role: self.configured_default_role,
            document_roles: Some(roles),
            markdown: Some(markdown),
            origin: None,
            nesting: self.nesting + level,
            is_quoted_text: true,
            ..ParseCtx::default()
        }
    }

    /// Whether the lines being parsed are a text that an error block quotes.
    #[must_use]
    pub(crate) const fn is_quoted_text(&self) -> bool {
        self.is_quoted_text
    }

    /// The context for a nested parse over a text written otherwise than it
    /// reads, such as with escapes: all of it is reported at `local_column` of
    /// `local_line`, where it starts.
    #[must_use]
    pub(crate) fn pinned(&self, local_line: usize, local_column: usize) -> Self {
        let place = self.parsed_position(local_line, local_column);
        Self {
            origin: place.map(|Position { line, column }| Origin {
                line,
                column,
                first_line_column: None,
                is_pinned: true,
            }),
            line_shifts: None,
            ..*self
        }
    }

    /// The context for parsing a prolog or epilog, or the file a
    /// `.. csv-table::` reads, whose spans name `file`: positions start again at
    /// line 1 column 1 of that text.
    ///
    /// Unlike [`Self::included`], a file named inside it still resolves
    /// against the document — the text is the document's, as it is when
    /// Sphinx pastes it in — and the Jinja map is dropped, since Sphinx's
    /// `source-read` rendered the document before the prolog joined it.
    #[must_use]
    pub(crate) fn spliced(&self, file: FileId) -> Self {
        Self {
            origin: Some(Origin::START),
            file: Some(file),
            template_map: None,
            tab_columns: None,
            line_shifts: None,
            embedded_text: None,
            ..*self
        }
    }

    /// The context for parsing `text`, written in `format` inside this one's,
    /// as a document of its own: positions start again at its line 1 column 1,
    /// `columns` says where its tabs stood, and `text` where its lines do.
    #[must_use]
    pub(crate) fn embedded<'b>(
        &'b self,
        format: SourceFormat,
        columns: &'b TabColumns,
        text: &'b EmbeddedText<'b>,
    ) -> ParseCtx<'b> {
        ParseCtx {
            format,
            page_myst: self.page_myst_in(format),
            origin: Some(Origin::START),
            template_map: None,
            tab_columns: Some(columns),
            line_shifts: None,
            embedded_text: Some(text),
            ..*self
        }
    }

    /// The context for parsing `cell`, the text of a cell of CSV data: positions
    /// start again at its line 1 column 1, and `cell` says where it is written.
    #[must_use]
    pub(crate) fn in_csv_cell<'b>(&'b self, cell: &'b EmbeddedText<'b>) -> ParseCtx<'b> {
        ParseCtx {
            origin: Some(Origin::START),
            template_map: None,
            tab_columns: None,
            line_shifts: None,
            embedded_text: Some(cell),
            ..self.in_table_cell()
        }
    }

    /// The context for parsing the text of an included file: positions start
    /// again at line 1 column 1, and every span built under it is attributed
    /// to `file`.
    ///
    /// `stack` must be this context's [`include_stack`](Self::include_stack)
    /// extended with `id`; the caller owns it, which is why the returned
    /// context borrows for a possibly shorter lifetime than `'a`.
    #[must_use]
    pub(crate) fn included<'b>(
        &'b self,
        file: FileId,
        id: &'b str,
        stack: &'b [IncludedPart],
    ) -> ParseCtx<'b> {
        ParseCtx {
            default_domain: self.default_domain,
            files: self.files,
            read_files: self.read_files,
            schema: self.schema,
            doc_path: self.doc_path,
            // The text of a file is read as that of the page naming it, unless
            // the include names a parser: see [`Self::with_format`].
            format: self.format,
            page_myst: self.page_myst,
            added_syntax: self.added_syntax,
            markdown: self.markdown,
            markdown_inclusion: self.markdown_inclusion,
            open_substitution: self.open_substitution,
            jinja: self.jinja,
            enclosing_entity: self.enclosing_entity,
            enclosing_entity_id: self.enclosing_entity_id,
            in_grid_row: self.in_grid_row,
            example_pair: self.example_pair,
            import_keys: self.import_keys,
            config: self.config,
            configured_default_role: self.configured_default_role,
            document_roles: self.document_roles,
            document_head: self.document_head,
            syntax: self.syntax,
            // A fragment is text of the document that includes it, which was
            // decorated once already.
            prolog: None,
            epilog: None,
            origin: Some(Origin::START),
            file: Some(file),
            current_file: Some(id),
            include_stack: stack,
            // An `.. include::` fragment is not Jinja-rendered: Sphinx's
            // `source-read` fires for documents, not for transcluded text. Its
            // positions therefore restart at line 1 of its own file.
            template_map: None,
            // Its own are set by [`with_tab_columns`](Self::with_tab_columns):
            // the including file's tabs stood elsewhere.
            tab_columns: None,
            line_shifts: None,
            embedded_text: None,
            // A fragment's titles are allowed exactly where the `.. include::`
            // stands allows them: the splice is transparent.
            section_titles: self.section_titles,
            // Reading the fragment goes one level deeper still.
            nesting: self.nesting,
            writable_suppressions: self.writable_suppressions,
            is_quoted_text: self.is_quoted_text,
        }
    }

    /// The loader id of the file being parsed, or `None` for the document —
    /// what a directive passes as the loader's `relative_to`.
    #[must_use]
    pub(crate) const fn current_file(&self) -> Option<&'a str> {
        self.current_file
    }

    /// The file `path` names, read through this parse's loader as the document's
    /// own text is ([`crate::source_text`]). `relative_to` is passed to the
    /// loader as is.
    ///
    /// # Errors
    ///
    /// The loader's explanation when the file cannot be read.
    pub fn load_file(
        &self,
        path: &str,
        relative_to: Option<&str>,
    ) -> Result<Rc<LoadedFile>, String> {
        let read = || self.read_file(path, relative_to);
        match self.read_files {
            Some(files) => files.get_or_read(path, relative_to, read),
            None => read().map(Rc::new),
        }
    }

    /// Tells the loader that the document includes the file `path` names, see
    /// [`ParseFileLoader::note_included`].
    pub(crate) fn note_included(&self, path: &str, relative_to: Option<&str>) {
        self.files.note_included(path, relative_to);
    }

    /// Reads what [`Self::load_file`] gives.
    fn read_file(&self, path: &str, relative_to: Option<&str>) -> Result<LoadedFile, String> {
        let LoadedFile { id, text } = self.files.load(path, relative_to)?;
        let text = match crate::source_text(&text) {
            std::borrow::Cow::Borrowed(read) if read.len() == text.len() => text,
            read => read.into_owned(),
        };
        Ok(LoadedFile { id, text })
    }

    /// The loader's id for the document being parsed, if it has one.
    #[must_use]
    pub(crate) fn document_id(&self) -> Option<String> {
        self.files.document_id()
    }

    /// The path by which the project names the file the loader calls `id`.
    #[must_use]
    pub(crate) fn project_path(&self, id: &str) -> String {
        self.files.project_path(id)
    }

    /// The chain of parts currently being included, outermost first.
    #[must_use]
    pub(crate) const fn include_stack(&self) -> &'a [IncludedPart] {
        self.include_stack
    }

    /// Where `local_column` on `local_line`, both 0-based indices into the
    /// slice being parsed, stands in the text being parsed — which a Jinja
    /// pass and the expansion of its tabs may have changed from the file.
    fn parsed_position(&self, local_line: usize, local_column: usize) -> Option<Position> {
        let origin = self.origin?;
        if origin.is_pinned {
            return Some(Position::new(origin.line, origin.column));
        }
        let line = origin.line + u32::try_from(local_line).unwrap_or(0);
        let first_column = origin
            .first_line_column
            .filter(|_| local_line == 0)
            .unwrap_or(origin.column);
        let shift = self.line_shifts.map_or(0, |shifts| shifts.at(line));
        let column =
            (first_column + u32::try_from(local_column).unwrap_or(0)).saturating_add_signed(shift);
        Some(Position::new(line, column))
    }

    /// The source position of `local_column` on `local_line`, both 0-based
    /// indices into the slice being parsed, and the file it is measured in.
    #[must_use]
    pub(crate) fn position(&self, local_line: usize, local_column: usize) -> Option<SourcePoint> {
        let Position { line, column } = self.parsed_position(local_line, local_column)?;
        let column = self
            .tab_columns
            .map_or(column, |columns| columns.file_column(line, column));
        if let Some(text) = self.embedded_text {
            return text.position(Position::new(line, column));
        }
        let Some(map) = self.template_map else {
            return Some(SourcePoint {
                position: Position::new(line, column),
                file: self.file,
            });
        };
        let written = map.written_at(line, column);
        Some(SourcePoint {
            position: Position::new(written.line.line, written.column),
            file: written.line.file,
        })
    }

    /// A span covering the whole of `local_line`, whose content is `text`.
    /// The common shape for a block-level diagnostic: it can name the
    /// offending line, but no column within it means anything.
    #[must_use]
    pub(crate) fn line_span(&self, local_line: usize, text: &str) -> Option<Span> {
        let start = self.position(local_line, 0)?;
        let end = self.position(local_line, text.chars().count())?;
        Some(start.to(end))
    }

    /// A span covering `first` through `last` inclusive (0-based indices),
    /// for a diagnostic about a multi-line construct as a whole. `last_text`
    /// is the content of the last line.
    #[must_use]
    pub(crate) fn lines_span(&self, first: usize, last: usize, last_text: &str) -> Option<Span> {
        let start = self.position(first, 0)?;
        let end = self.position(last, last_text.chars().count())?;
        Some(start.to(end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tab_expansion::{TabWidth, expand_tabs};

    /// All of `file`, as an include names it.
    fn whole_file(file: &str) -> IncludedPart {
        IncludedPart {
            file: file.to_string(),
            clip: crate::directives::Clip::default(),
        }
    }

    #[test]
    fn test_default_role_is_title_reference_unless_configured() {
        // Given / When / Then
        assert_eq!(
            ParseCtx::with_domain(Domain::Py).default_role(),
            DefaultRole::TITLE_REFERENCE
        );
    }

    #[test]
    fn test_default_role_prefers_the_documents_choice_to_the_configured_one() {
        // Given
        let base = ParseCtx::with_domain(Domain::Py);
        let configured = DefaultRole::parse("any", &base).unwrap();
        let chosen = DefaultRole::parse("sub", &base).unwrap();
        let configured_ctx = base.with_default_role(&configured);
        let roles = DocumentRoles::default();
        let ctx = configured_ctx.with_document_roles(&roles);
        assert_eq!(ctx.default_role(), configured);

        // When
        roles.set_default(chosen);

        // Then
        assert_eq!(ctx.default_role().role_name(), Some("sub"));
    }

    #[test]
    fn test_what_a_substitution_stands_for_is_at_its_place() {
        // Given
        let recorder = SyntaxRecorder::default();
        let base = ParseCtx::default();
        let ctx = base.with_syntax_recorder(&recorder);
        let place = ctx.line_span(4, "{{ a }}");
        let names = std::collections::BTreeSet::new();
        let open = OpenSubstitution::new(&names, None);

        // When
        let within = ctx.substituted(place, &open);
        let elsewhere = within.line_span(7, "b");
        within.record_block(BlockKind::Comment, elsewhere);
        let nowhere = ctx.substituted(None, &open);

        // Then
        let start = place.map(|place| place.start);
        assert_eq!(elsewhere.map(|span| span.start), start);
        assert_eq!(nowhere.line_span(7, "b"), None);
        assert!(within.open_substitution().is_some() && ctx.open_substitution().is_none());
        assert!(recorder.into_source_map().syntax.blocks.is_empty());
    }

    #[test]
    fn test_the_settings_of_a_page_do_not_reach_through_restructured_text() {
        // Given
        let config = MystConfig {
            title_to_header: true,
            ..MystConfig::default()
        };
        let ctx = ParseCtx::default();
        let page = ctx.with_page_myst(&config);

        // When
        let markdown = page.with_format(SourceFormat::Markdown);
        let through_rst = page
            .with_format(SourceFormat::Rst)
            .with_format(SourceFormat::Markdown);

        // Then
        assert!(!ctx.myst_config().title_to_header);
        assert!(markdown.myst_config().title_to_header);
        assert!(!through_rst.myst_config().title_to_header);
    }

    #[test]
    fn test_with_html_images_adds_to_what_the_configuration_says() {
        // Given
        let config = MystConfig {
            extensions: Syntax::NONE.with(Feature::HtmlAdmonition),
            ..MystConfig::default()
        };
        let ctx = ParseCtx::default();
        let ctx = ctx.with_page_myst(&config);

        // When
        let added = ctx.with_html_images();

        // Then
        assert_eq!(ctx.markdown_syntax(), config.syntax());
        let expected = config.syntax().with(Feature::HtmlImage);
        assert_eq!(added.markdown_syntax(), expected);
    }

    #[test]
    fn test_for_document_reads_the_format_off_the_path() {
        // Given
        let ctx = ParseCtx::default();

        // When
        let formats = ["a.rst", "a.md", "a.txt", ""].map(|path| ctx.for_document(path).format());

        // Then
        let rst = SourceFormat::Rst;
        assert_eq!(formats, [rst, SourceFormat::Markdown, rst, rst]);
    }

    #[test]
    fn test_directive_is_spelled_as_the_document_writes_it() {
        // Given
        let ctx = ParseCtx::default();

        // When
        let names = ["a.rst", "a.md"].map(|path| ctx.for_document(path).directive("note"));

        // Then
        assert_eq!(names, [".. note::", "{note}"]);
    }

    #[test]
    fn test_with_markdown_state_is_kept_by_an_included_file() {
        // Given
        let state = MarkdownState::default();
        let base = ParseCtx::default().for_document("a.md");
        assert!(base.markdown_state().is_none());

        // When
        let ctx = base.with_markdown_state(&state);
        let included = ctx.included(FileId::new(0), "b.md", &[]);

        // Then
        assert!(included.markdown_state().is_some());
        assert_eq!(included.format(), SourceFormat::Markdown);
    }

    #[test]
    fn test_with_domain_keeps_the_requested_domain() {
        // Given / When
        let ctx = ParseCtx::with_domain(Domain::C);

        // Then
        assert_eq!(ctx.default_domain, Domain::C);
    }

    #[test]
    fn test_reject_parse_files_names_the_path_it_refused() {
        // Given
        let loader = RejectParseFiles;

        // When
        let result = loader.load("data/fruits.csv", None);

        // Then
        let message = result
            .err()
            .expect("RejectParseFiles must refuse every path");
        assert!(message.contains("data/fruits.csv"), "{message}");
    }

    #[test]
    fn test_hanging_places_the_first_line_at_its_own_column() {
        // Given a slice starting on line 3 whose first line begins 13
        // characters in and whose other lines had 3 characters stripped
        let ctx = ParseCtx::with_domain(Domain::Py).hanging(2, 13, 3);

        // When
        let first = ctx.position(0, 0).expect("positioned");
        let second = ctx.position(1, 0).expect("positioned");

        // Then
        assert_eq!(first.position, Position::new(3, 14));
        assert_eq!(second.position, Position::new(4, 4));
    }

    #[test]
    fn test_with_tab_columns_reports_a_column_in_the_files_characters() {
        // Given a context over "\tx" expanded to eight spaces, nested past
        // the expanded indent as a block quote's body would be
        let expansion = expand_tabs("\tx", TabWidth::DEFAULT);
        let base = ParseCtx::with_domain(Domain::Py);
        let ctx = base.with_tab_columns(&expansion.columns).nested(0, 8);

        // When
        let point = ctx.position(0, 0).expect("positioned");

        // Then — "x" is the file's second character
        assert_eq!(point.position, Position::new(1, 2));
    }

    /// The parts of `text` with its tabs, as one text.
    fn with_tabs(ctx: &ParseCtx<'_>, line: usize, column: usize, text: &str) -> String {
        let parts = ctx.parts_with_tabs(line, column, text);
        parts.into_iter().map(|(_, part)| part).collect()
    }

    #[test]
    fn test_parts_with_tabs_restores_the_tabs_of_a_nested_line() {
        // Given a context over the expanded "  a\tb", past its indentation
        let expansion = expand_tabs("  a\tb", TabWidth::DEFAULT);
        let base = ParseCtx::with_domain(Domain::Py);
        let ctx = base.with_tab_columns(&expansion.columns).nested(0, 2);

        // When / Then
        assert_eq!(with_tabs(&ctx, 0, 0, "a     b"), "a\tb");
        assert_eq!(with_tabs(&ctx.synthetic(), 0, 0, "a     b"), "a     b");
        assert_eq!(with_tabs(&base, 0, 0, "a     b"), "a     b");
    }

    #[test]
    fn test_parts_with_tabs_restores_the_tabs_of_a_text_within_a_line() {
        // Given the expanded ":x:\ta\tb", whose value starts at column 8
        let expansion = expand_tabs(":x:\ta\tb", TabWidth::DEFAULT);
        let base = ParseCtx::with_domain(Domain::Py);
        let ctx = base.with_tab_columns(&expansion.columns);

        // When / Then
        assert_eq!(with_tabs(&ctx, 0, 8, "a       b"), "a\tb");
    }

    #[test]
    fn test_included_does_not_keep_the_including_files_tab_columns() {
        // Given a context whose file had a tab expanded on line 1
        let expansion = expand_tabs("\tx", TabWidth::DEFAULT);
        let base = ParseCtx::with_domain(Domain::Py);
        let ctx = base.with_tab_columns(&expansion.columns);
        let stack = [whole_file("inner.rst")];

        // When
        let included = ctx.included(FileId::new(0), "inner.rst", &stack);

        // Then — the included file's columns are its own
        let point = included.position(0, 8).expect("positioned");
        assert_eq!(point.position, Position::new(1, 9));
    }

    #[test]
    fn test_line_shifts_move_a_nested_position_and_add_up_when_nested() {
        // Given a cell at column 5 whose first line starts one character
        // earlier, holding one at column 3 whose first line starts one later
        let base = ParseCtx::with_domain(Domain::Py);
        let outer = base.line_shifts(1, [(5, 4), (5, 5)].into_iter());
        let shifted = base.with_line_shifts(&outer);
        let cell = shifted.nested(1, 5);
        let inner = cell.line_shifts(0, [(3, 5)].into_iter());
        let inner_shifted = cell.with_line_shifts(&inner);
        let inner_cell = inner_shifted.nested(0, 3);

        // When
        let columns = [
            cell.position(0, 0),
            cell.position(1, 0),
            inner_cell.position(0, 0),
        ]
        .map(|point| point.map(|point| (point.position.line, point.position.column)));

        // Then
        assert_eq!(columns, [Some((2, 5)), Some((3, 6)), Some((2, 10))]);
    }

    #[test]
    fn test_included_and_spliced_text_does_not_keep_the_line_shifts() {
        // Given
        let base = ParseCtx::with_domain(Domain::Py);
        let shifts = base.line_shifts(0, std::iter::once((0, 4)));
        let ctx = base.with_line_shifts(&shifts);
        assert_eq!(ctx.position(0, 0).map(|at| at.position.column), Some(5));

        // When
        let contexts = [
            ctx.included(FileId::new(0), "a.txt", &[]),
            ctx.spliced(FileId::new(0)),
        ];

        // Then
        for other in contexts {
            assert_eq!(other.position(0, 0).map(|at| at.position.column), Some(1));
        }
    }

    #[test]
    fn test_spliced_does_not_keep_the_tab_columns() {
        // Given
        let expansion = expand_tabs("\tx", TabWidth::DEFAULT);
        let base = ParseCtx::with_domain(Domain::Py);
        let ctx = base.with_tab_columns(&expansion.columns);

        // When
        let spliced = ctx.spliced(FileId::new(0));

        // Then
        let point = spliced.position(0, 8).expect("positioned");
        assert_eq!(point.position, Position::new(1, 9));
    }

    #[test]
    fn test_nested_on_the_first_line_keeps_the_hanging_column() {
        // Given
        let ctx = ParseCtx::with_domain(Domain::Py).hanging(0, 10, 3);

        // When
        let nested = ctx.nested(0, 2);

        // Then
        let point = nested.position(0, 0).expect("positioned");
        assert_eq!(point.position, Position::new(1, 13));
        let below = nested.position(1, 0).expect("positioned");
        assert_eq!(below.position, Position::new(2, 6));
    }

    #[test]
    fn test_nested_below_the_first_line_drops_the_hanging_column() {
        // Given
        let ctx = ParseCtx::with_domain(Domain::Py).hanging(0, 10, 3);

        // When
        let nested = ctx.nested(1, 2);

        // Then
        let point = nested.position(0, 0).expect("positioned");
        assert_eq!(point.position, Position::new(2, 6));
    }

    #[test]
    fn test_hanging_inside_a_hanging_first_line_measures_from_it() {
        // Given a hanging slice, and a hanging slice starting on its first line
        let outer = ParseCtx::with_domain(Domain::Py).hanging(0, 10, 3);

        // When
        let inner = outer.hanging(0, 4, 1);

        // Then
        let point = inner.position(0, 0).expect("positioned");
        assert_eq!(point.position, Position::new(1, 15));
        let below = inner.position(1, 0).expect("positioned");
        assert_eq!(below.position, Position::new(2, 5));
    }

    #[test]
    fn test_hanging_of_a_synthetic_context_stays_positionless() {
        // Given
        let ctx = ParseCtx::with_domain(Domain::Py).synthetic();

        // When
        let hanging = ctx.hanging(1, 5, 3);

        // Then
        assert_eq!(hanging.position(0, 0), None);
    }

    #[test]
    fn test_all_of_a_pinned_text_is_at_one_place() {
        // Given
        let expansion = expand_tabs("a\n\tb\tc", TabWidth::DEFAULT);
        let ctx = ParseCtx::with_domain(Domain::Py);
        let ctx = ctx.with_tab_columns(&expansion.columns);

        // When
        let pinned = ctx.nested(1, 0).pinned(0, 8);

        // Then
        let place = Some(Position::new(2, 2));
        for ctx in [
            pinned.nested(0, 0),
            pinned.nested(3, 4),
            pinned.hanging(1, 5, 3),
        ] {
            assert_eq!(ctx.position(2, 7).map(|point| point.position), place);
            assert_eq!(with_tabs(&ctx, 0, 0, "b       c"), "b       c");
        }
        assert_eq!(ctx.synthetic().pinned(0, 0).position(0, 0), None);
    }

    #[test]
    fn test_with_domain_uses_the_rejecting_loader() {
        // Given
        let ctx = ParseCtx::with_domain(Domain::Py);

        // When
        let result = ctx.load_file("anything.csv", None);

        // Then
        assert!(result.is_err());
    }

    #[test]
    fn test_load_file_writes_the_files_line_endings_as_newlines() {
        // Given a loader whose every file has classic Mac line endings
        struct MacFiles;
        impl ParseFileLoader for MacFiles {
            fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedFile, String> {
                Ok(LoadedFile {
                    id: path.to_string(),
                    text: "\u{feff}one\rtwo\r\nthree\r".to_string(),
                })
            }
        }
        let ctx = ParseCtx::new(Domain::Py, &MacFiles);

        // When
        let file = ctx.load_file("part.rst", None).expect("read");

        // Then
        assert_eq!(file.id, "part.rst");
        assert_eq!(file.text, "one\ntwo\nthree\n");
    }

    #[test]
    fn test_a_new_context_allows_section_titles() {
        // Given / When / Then
        assert_eq!(
            ParseCtx::with_domain(Domain::Py).section_titles(),
            SectionTitles::Allowed
        );
    }

    #[test]
    fn test_without_section_titles_forbids_them() {
        // Given
        let ctx = ParseCtx::with_domain(Domain::Py);

        // When
        let body = ctx.without_section_titles();

        // Then
        assert_eq!(body.section_titles(), SectionTitles::Forbidden);
    }

    #[test]
    fn test_only_a_container_leaves_the_head_of_the_document() {
        // Given
        let head = DocumentHead::default();
        let base = ParseCtx::with_domain(Domain::Py);

        // When
        let ctx = base.with_document_head(Some(&head));

        // Then
        assert!(base.document_head().is_none());
        assert!(ctx.nested(2, 0).document_head().is_some());
        assert!(ctx.spliced(FileId::new(0)).document_head().is_some());
        assert!(
            ctx.included(FileId::new(0), "part.rst", &[])
                .document_head()
                .is_some()
        );
        assert!(ctx.without_section_titles().document_head().is_none());
    }

    #[test]
    fn test_with_section_titles_sets_the_permission() {
        // Given
        let body = ParseCtx::with_domain(Domain::Py).without_section_titles();

        // When
        let splice = body.with_section_titles(SectionTitles::Allowed);

        // Then
        assert_eq!(splice.section_titles(), SectionTitles::Allowed);
    }

    #[test]
    fn test_rebasing_a_context_keeps_its_section_title_permission() {
        // Given — `nested` only re-bases positions; the document's own top
        // level is parsed through it too
        let top = ParseCtx::with_domain(Domain::Py);
        let body = top.without_section_titles();

        // When / Then
        assert_eq!(top.nested(2, 0).section_titles(), SectionTitles::Allowed);
        assert_eq!(body.nested(2, 3).section_titles(), SectionTitles::Forbidden);
        assert_eq!(
            body.hanging(0, 4, 3).section_titles(),
            SectionTitles::Forbidden
        );
        assert_eq!(body.synthetic().section_titles(), SectionTitles::Forbidden);
    }

    #[test]
    fn test_an_included_context_keeps_its_section_title_permission() {
        // Given
        let body = ParseCtx::with_domain(Domain::Py).without_section_titles();
        let stack = [whole_file("part.rst")];

        // When
        let included = body.included(FileId::new(0), "part.rst", &stack);

        // Then
        assert_eq!(included.section_titles(), SectionTitles::Forbidden);
    }

    #[test]
    fn test_a_new_context_has_no_prolog_or_epilog() {
        // Given / When
        let ctx = ParseCtx::with_domain(Domain::Py);

        // Then
        assert_eq!(ctx.prolog(), None);
        assert_eq!(ctx.epilog(), None);
    }

    #[test]
    fn test_with_prolog_and_with_epilog_record_their_texts() {
        // Given
        let prolog = SplicedText {
            name: "prolog.rst",
            text: ".. |a| replace:: A\n",
        };
        let epilog = SplicedText {
            name: "epilog.rst",
            text: ".. _b: https://b.example\n",
        };

        // When
        let ctx = ParseCtx::with_domain(Domain::Py)
            .with_prolog(prolog)
            .with_epilog(epilog);

        // Then
        assert_eq!(ctx.prolog(), Some(prolog));
        assert_eq!(ctx.epilog(), Some(epilog));
    }

    #[test]
    fn test_an_included_context_is_not_decorated() {
        // Given — Sphinx adds `rst_prolog` to documents, never to the text an
        // `.. include::` splices in
        let prolog = SplicedText {
            name: "prolog.rst",
            text: "Prolog.\n",
        };
        let ctx = ParseCtx::with_domain(Domain::Py)
            .with_prolog(prolog)
            .with_epilog(prolog);
        let stack = [whole_file("part.rst")];

        // When
        let included = ctx.included(FileId::new(0), "part.rst", &stack);

        // Then
        assert_eq!(included.prolog(), None);
        assert_eq!(included.epilog(), None);
    }

    #[test]
    fn test_spliced_positions_restart_at_line_one_of_the_spliced_file() {
        // Given a context deep inside a document
        let ctx = ParseCtx::with_domain(Domain::Py).nested(7, 3);

        // When
        let spliced = ctx.spliced(FileId::new(2));

        // Then
        let point = spliced.position(1, 4).expect("positioned");
        assert_eq!(point.position, Position::new(2, 5));
        assert_eq!(point.file, Some(FileId::new(2)));
    }

    #[test]
    fn test_spliced_text_resolves_files_against_the_document() {
        // Given — a prolog is text of the document, so an `.. include::` in it
        // resolves where one written in the document would
        let ctx = ParseCtx::with_domain(Domain::Py);

        // When
        let spliced = ctx.spliced(FileId::new(0));

        // Then
        assert_eq!(spliced.current_file(), None);
        assert!(spliced.include_stack().is_empty());
    }

    #[test]
    fn test_spliced_keeps_the_section_title_permission() {
        // Given
        let ctx = ParseCtx::with_domain(Domain::Py);

        // When / Then
        assert_eq!(
            ctx.spliced(FileId::new(0)).section_titles(),
            SectionTitles::Allowed
        );
    }

    #[test]
    fn test_for_quoted_text_is_as_deep_as_the_text_and_has_no_position() {
        // Given
        let (roles, markdown) = (DocumentRoles::default(), MarkdownState::default());
        let ctx = ParseCtx::with_domain(Domain::C);

        // When
        let quoted = ctx.for_quoted_text(SourceFormat::Markdown, 2, &roles, &markdown);

        // Then
        assert!(quoted.is_quoted_text() && !ctx.is_quoted_text());
        assert_eq!(quoted.format(), SourceFormat::Markdown);
        assert_eq!(quoted.default_domain, Domain::C);
        assert_eq!(quoted.nesting_left(), ctx.nesting_left() - 2);
        assert_eq!(quoted.position(0, 0), None);
    }

    #[test]
    fn test_one_level_deeper_ends_past_the_deepest_level() {
        // Given
        let mut ctx = ParseCtx::default();
        assert_eq!(ctx.nesting_left(), MAX_NESTING + 1);

        // When — the document's own blocks, then those nested in them
        for _ in 0..=MAX_NESTING {
            ctx = ctx.one_level_deeper().expect("a level is left");
        }

        // Then
        assert_eq!(ctx.nesting_left(), 0);
        assert!(ctx.one_level_deeper().is_none());
    }
}
