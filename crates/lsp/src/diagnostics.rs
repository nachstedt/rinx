//! Parsing an open document and reporting what the parser found.
//!
//! The diagnostics are the build's own: the same parser, the same codes, the
//! same messages. Only their shape changes here — a span becomes a protocol
//! range, and the code travels as the dotted id a `.. noqa:` names.
//!
//! One parse can report on several files: a diagnostic found inside an
//! `.. include::`d fragment carries that fragment's [`FileId`](rinx_ast::FileId)
//! and counts lines in it, so it is published under the fragment's URI rather
//! than underlining an unrelated line of the document.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use lsp_types::{CodeDescription, NumberOrString, Range, Uri};
use rinx_analyzer::refused_assets;
use rinx_ast::{
    Diagnostic, DiagnosticCode, Document, SourceFormat, SourceMap, Span, retain_reportable,
    section_slug,
};
use rinx_parser::{MystConfig, ParseCtx, Parsed, PrefixParse, RejectParseFiles, SplicedText};

use crate::documents::DocumentStore;
use crate::files::{FileReads, WorkspaceFiles};
use crate::include_summary::summarize_includes;
use crate::position::{PositionEncoding, to_lsp_range};
use crate::project::{Judgement, ParseSettings, Splice, Strictness, undeclared_uses};
use crate::published_docs::PublishedPage;
use crate::render::RenderFindings;
use crate::uri::{file_path, file_uri};

/// What every published diagnostic names as its producer.
pub(crate) const SOURCE: &str = "rinx";

/// What parsing one open document found, file by file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DocumentDiagnosis {
    /// The diagnostics to publish, by the URI of the file they are in. The
    /// document's own URI is always present, even with nothing to report, so
    /// a fixed mistake is cleared.
    pub by_uri: BTreeMap<Uri, Vec<lsp_types::Diagnostic>>,
    /// Every file the parse asked to read, so a change to one of them can
    /// re-diagnose this document.
    pub reads: BTreeSet<PathBuf>,
    /// The files the document parses as part of itself — an `.. include::`, a
    /// template, a prolog — so that it is judged here what is wrong in them,
    /// also while a mistake keeps one of them out ([`FileReads::included`]). One
    /// that is only shown (`.. literalinclude::`) or read for its data is in
    /// [`Self::reads`] alone.
    pub included: BTreeSet<PathBuf>,
}

/// One parse of a document: its AST, every file it read, and its text as
/// the parser saw it — the input both to its diagnostics and to its entry in
/// the workspace index, so the two can never come from different parses.
#[derive(Debug)]
pub struct ParsedSource {
    pub document: Document,
    /// Where the document's markup was written, which only this parse knows.
    pub source_map: SourceMap,
    /// How the page is read, if it has settings of its own ([`Parsed`]).
    pub page_myst: Option<MystConfig>,
    /// What the build fails on in the document because its library did not
    /// declare it, which only a Bazel project can, or cannot, since it lies above
    /// the source root. Never subject to `.. noqa:`.
    pub undeclared: Vec<Diagnostic>,
    pub reads: FileReads,
    /// The text with the protocol's line endings, which positions count in.
    pub text: String,
}

impl ParsedSource {
    /// Whether the document is written in Markdown.
    #[must_use]
    pub fn is_markdown(&self) -> bool {
        SourceFormat::of_path(&self.document.path) == Some(SourceFormat::Markdown)
    }
}

/// Parses `text`, the content of the document at `uri`. A file a directive
/// reads is taken from `open` when the editor holds it, and from the disk
/// otherwise.
///
/// `doc_path` is the document's path within its source root, as the build
/// names it — what its toctrees and labels are recorded under — when it lies
/// in a workspace folder; otherwise the document is named by its location.
/// Files are resolved from the document's real location either way.
///
/// The text is parsed with its line endings as the protocol and docutils
/// count them (see [`rinx_parser::source_text`]), so every reported
/// line is one the editor shows.
///
/// The parse uses `settings`, the document's library's or project's — its
/// default domain, default role, `rst_prolog` and `rst_epilog`, schema,
/// declared `parse_data`, and the Jinja context its source is rendered with
/// first, if any. A prolog or epilog read from a file is taken from the
/// editor's buffer while that file is open, and recorded as read, as an
/// included fragment is; so is a template an `{% include %}` reads, through
/// the same loader.
#[must_use]
pub fn parse_source(
    uri: &Uri,
    doc_path: Option<&str>,
    source_root: Option<&Path>,
    text: &str,
    settings: &ParseSettings,
    open: &DocumentStore,
) -> ParsedSource {
    let text = rinx_parser::source_text(text).into_owned();
    let (
        Parsed {
            mut document,
            source_map,
            page_myst,
        },
        reads,
    ) = parse_configured(uri, doc_path, source_root, settings, open, |name, ctx| {
        rinx_parser::parse(name, &text, ctx)
    });
    document.site_module.clone_from(&settings.site_module);
    document.namespace.clone_from(&settings.namespace);
    // What `rinx parse` adds to the parser's own warnings, so the two agree.
    let duplicates = rinx_analyzer::report_duplicate_definitions(&document, &source_map);
    document.diagnostics.extend(duplicates);
    let mut undeclared = settings
        .declarations
        .as_ref()
        .map(|declared| undeclared_uses(&document, declared))
        .unwrap_or_default();
    // A document of no project has no source root to lead out of.
    if let Some(source_root) = source_root {
        undeclared.extend(refused_assets(&document, &|refused| {
            refused.names_unknown_module()
                || settings
                    .limit
                    .file_at(refused.path(), source_root)
                    .is_some()
        }));
    }
    ParsedSource {
        document,
        source_map,
        page_myst,
        undeclared,
        reads,
        text,
    }
}

/// Parses `text` as the beginning of the document at `uri`, as
/// [`parse_source`] parses the whole of it but without the epilog, and
/// reports the roles in force at its end — what completion asks of the text
/// above the cursor.
#[must_use]
pub fn parse_prefix(
    uri: &Uri,
    doc_path: Option<&str>,
    source_root: Option<&Path>,
    text: &str,
    settings: &ParseSettings,
    open: &DocumentStore,
) -> PrefixParse {
    let text = rinx_parser::source_text(text).into_owned();
    let (mut parsed, _) =
        parse_configured(uri, doc_path, source_root, settings, open, |name, ctx| {
            rinx_parser::parse_prefix(name, &text, ctx)
        });
    // What a role in it finds depends on these.
    let document = &mut parsed.document;
    document.site_module.clone_from(&settings.site_module);
    document.namespace.clone_from(&settings.namespace);
    parsed
}

/// What `parse` returns under the context the document at `uri` is parsed
/// in — its project's settings, its files through the overlay, its prolog
/// and epilog — together with every file the parse read.
fn parse_configured<T>(
    uri: &Uri,
    doc_path: Option<&str>,
    source_root: Option<&Path>,
    settings: &ParseSettings,
    open: &DocumentStore,
    parse: impl FnOnce(&str, &ParseCtx<'_>) -> T,
) -> (T, FileReads) {
    let prolog = splice_text(settings.prolog.as_ref(), RST_PROLOG, open);
    let epilog = splice_text(settings.epilog.as_ref(), RST_EPILOG, open);
    let (parsed, mut reads) = if let Some(path) = file_path(uri) {
        let files = WorkspaceFiles::for_document(&path, source_root, open)
            .limited_to(&settings.limit)
            .restricted_to(settings.parse_data.as_ref())
            .in_site_of(&settings.site_module);
        let name = doc_path.map_or_else(|| path.to_string_lossy(), Cow::Borrowed);
        let ctx = configured(
            ParseCtx::new(settings.domain, &files),
            settings,
            [&prolog, &epilog],
        );
        let parsed = parse(&name, &ctx);
        (parsed, files.into_reads())
    } else {
        // An unsaved buffer has no directory to resolve a file against.
        let ctx = configured(
            ParseCtx::new(settings.domain, &RejectParseFiles),
            settings,
            [&prolog, &epilog],
        );
        (parse(uri.as_str(), &ctx), FileReads::default())
    };
    for splice in [&prolog, &epilog].into_iter().flatten() {
        if let Some(file) = &splice.file {
            reads.paths.insert(file.clone());
            reads.included.insert(file.clone());
            reads.texts.insert(file.clone(), splice.text.clone());
        }
    }
    (parsed, reads)
}

/// What a span in a project's `rst_prolog` names as its file: Sphinx's own
/// name for it, which is no path, so the editor places such a diagnostic at
/// the start of the document it was parsed with.
pub const RST_PROLOG: &str = "<rst_prolog>";

/// [`RST_PROLOG`]'s counterpart for `rst_epilog`.
pub const RST_EPILOG: &str = "<rst_epilog>";

/// A prolog or epilog as one parse reads it.
struct SpliceText {
    /// What its spans name: its file's path, or `unnamed`.
    name: String,
    /// Its file, if it has one.
    file: Option<PathBuf>,
    text: String,
}

/// `splice` as a parse reads it: named after its file, or `unnamed` without
/// one, and with an open buffer's text rather than what was read with the
/// project — the buffer being the truth, as for an included fragment.
fn splice_text(splice: Option<&Splice>, unnamed: &str, open: &DocumentStore) -> Option<SpliceText> {
    let splice = splice?;
    let Some(file) = &splice.file else {
        return Some(SpliceText {
            name: unnamed.to_string(),
            file: None,
            text: splice.text.clone(),
        });
    };
    let text = open
        .get_by_path(file)
        .map_or_else(|| splice.text.clone(), |buffer| buffer.text.clone());
    Some(SpliceText {
        name: file.to_string_lossy().into_owned(),
        file: Some(file.clone()),
        text: rinx_parser::source_text(&text).into_owned(),
    })
}

/// `ctx` configured with a project's parse settings: its default role, its
/// schema and import keys, its parse configuration, its Jinja context, and
/// the prolog and epilog in `splices`.
fn configured<'a>(
    ctx: ParseCtx<'a>,
    settings: &'a ParseSettings,
    splices: [&'a Option<SpliceText>; 2],
) -> ParseCtx<'a> {
    let [prolog, epilog] = splices;
    let ctx = ctx
        .with_default_role(&settings.default_role)
        .with_schema(&settings.schema)
        .with_import_keys(&settings.import_keys)
        .with_parser_config(&settings.config);
    let ctx = match &settings.jinja {
        Some(context) => ctx.with_jinja(context),
        None => ctx,
    };
    let ctx = match prolog {
        Some(splice) => ctx.with_prolog(SplicedText {
            name: &splice.name,
            text: &splice.text,
        }),
        None => ctx,
    };
    match epilog {
        Some(splice) => ctx.with_epilog(SplicedText {
            name: &splice.name,
            text: &splice.text,
        }),
        None => ctx,
    }
}

/// Converts what one parse of the document at `uri` reported, and what
/// rendering that parse found (`rendered`, empty until it is rendered), into
/// the diagnostics to publish, file by file, each as `strictness` — its
/// project's — reports it.
#[must_use]
pub fn diagnose_source(
    uri: &Uri,
    parsed: &ParsedSource,
    rendered: &RenderFindings,
    strictness: &Strictness,
    open: &DocumentStore,
    encoding: PositionEncoding,
) -> DocumentDiagnosis {
    let by_uri = to_lsp_diagnostics(
        &parsed.document,
        &parsed.source_map,
        &parsed.undeclared,
        rendered,
        strictness,
        &Placement {
            uri,
            text: &parsed.text,
            reads: &parsed.reads,
            open,
        },
        encoding,
    );
    DocumentDiagnosis {
        by_uri,
        reads: parsed.reads.paths.clone(),
        included: parsed.reads.included.clone(),
    }
}

/// Where the files of one parse are, for placing what it found.
pub struct Placement<'a> {
    /// The document's own URI.
    pub uri: &'a Uri,
    /// The document's text, as parsed.
    pub text: &'a str,
    /// The files the parse read, whose texts place a fragment's diagnostics.
    pub reads: &'a FileReads,
    /// The open documents, whose URIs name an open fragment as the client does.
    pub open: &'a DocumentStore,
}

impl Placement<'_> {
    /// The URI and text of the file a span with `file` points into.
    ///
    /// `None` when the file cannot be named — an id with no entry, or a path
    /// that is no URI — in which case the diagnostic cannot be placed on a line
    /// at all.
    fn file<'b>(&'b self, document: &Document, file: rinx_ast::FileId) -> Option<(Uri, &'b str)> {
        let path = Path::new(document.source_files.get(file.index())?);
        // An open fragment is published under the URI the client knows it by,
        // which may encode its path differently than `file_uri` does.
        let uri = match self.open.uri_of(path) {
            Some(uri) => uri.clone(),
            None => file_uri(path)?,
        };
        let text = self.reads.texts.get(path).map_or("", String::as_str);
        Some((uri, text))
    }

    /// The URI and text of the file a span with `file` points into — the
    /// document's own for `None` — or `None` when it cannot be named.
    pub(crate) fn file_text<'b>(
        &'b self,
        document: &Document,
        file: Option<rinx_ast::FileId>,
    ) -> Option<(Uri, &'b str)> {
        match file {
            None => Some((self.uri.clone(), self.text)),
            Some(file) => self.file(document, file),
        }
    }

    /// `diagnostic`, found in `document`, placed in its file and shown as
    /// `judgement` says.
    fn placed<'d>(
        &self,
        document: &Document,
        diagnostic: &'d Diagnostic,
        judgement: Judgement,
        encoding: PositionEncoding,
    ) -> Placed<'d> {
        let (uri, range) = self.place(document, diagnostic.span, encoding);
        Placed {
            diagnostic,
            judgement,
            uri,
            range,
        }
    }

    /// The URI of the file `span` is in, and its range there.
    ///
    /// A span in a fragment that cannot be named is placed at the start of the
    /// document, as a missing span is: its line counts in another file, so any
    /// line of this one would be the wrong one.
    pub(crate) fn place(
        &self,
        document: &Document,
        span: Option<Span>,
        encoding: PositionEncoding,
    ) -> (Uri, Range) {
        let at_start = || (self.uri.clone(), Range::default());
        let Some(span) = span else {
            return at_start();
        };
        match span.file {
            None => (self.uri.clone(), to_lsp_range(span, self.text, encoding)),
            Some(file) => self
                .file(document, file)
                .map_or_else(at_start, |(uri, text)| {
                    (uri, to_lsp_range(span, text, encoding))
                }),
        }
    }
}

/// One diagnostic the editor shows, and where: the file's URI and the range
/// in it — and how it is shown.
pub(crate) struct Placed<'a> {
    pub diagnostic: &'a Diagnostic,
    pub judgement: Judgement,
    pub uri: Uri,
    pub range: Range,
}

/// What of `document`'s findings — those its parse recorded and those
/// rendering it found (`rendered`) — the editor shows and a `.. noqa:` could
/// silence: what its comments do not silence already, judged by
/// `strictness` (or, when it fails the build, as a
/// [`Judgement::as_failure`]) and placed in the file each is in.
///
/// The filter is the build's own [`rinx_ast::retain_reportable`], so the
/// editor and CI cannot disagree about what a comment silences — and since a
/// suppression records its file, a comment only silences its own file. The
/// quick fix writing a `.. noqa:` offers itself for exactly these.
pub(crate) fn shown_findings<'a>(
    document: &'a Document,
    rendered: &'a RenderFindings,
    strictness: &Strictness,
    placement: &Placement<'_>,
    encoding: PositionEncoding,
) -> Vec<Placed<'a>> {
    let reported = retain_reportable(&document.diagnostics, &document.suppressions)
        .chain(retain_reportable(
            &rendered.reported,
            &document.suppressions,
        ))
        .map(|diagnostic| (diagnostic, strictness.judge(diagnostic)));
    let failing = retain_reportable(&rendered.failing, &document.suppressions)
        .map(|diagnostic| (diagnostic, Judgement::as_failure(diagnostic)));
    reported
        .chain(failing)
        .map(|(diagnostic, judgement)| placement.placed(document, diagnostic, judgement, encoding))
        .collect()
}

/// Converts the diagnostics found in `document` — its [`shown_findings`],
/// and what the build fails on that its library did not declare
/// (`undeclared`) — by the URI of the file each one is in, and adds, on each
/// `.. include::` that brought problems in, a summary of them (see
/// [`crate::include_summary`]) — the includes `source_map`, the parse's,
/// records.
///
/// `undeclared` is spared the `.. noqa:` filter, as the build spares it: no
/// document's comment silences a fault of its build file. It fails the
/// build, so it is a [`Judgement::as_failure`].
#[must_use]
pub fn to_lsp_diagnostics(
    document: &Document,
    source_map: &SourceMap,
    undeclared: &[Diagnostic],
    rendered: &RenderFindings,
    strictness: &Strictness,
    placement: &Placement<'_>,
    encoding: PositionEncoding,
) -> BTreeMap<Uri, Vec<lsp_types::Diagnostic>> {
    let mut placed = shown_findings(document, rendered, strictness, placement, encoding);
    placed.extend(undeclared.iter().map(|diagnostic| {
        placement.placed(
            document,
            diagnostic,
            Judgement::as_failure(diagnostic),
            encoding,
        )
    }));
    let mut by_uri: BTreeMap<Uri, Vec<lsp_types::Diagnostic>> = BTreeMap::new();
    by_uri.insert(placement.uri.clone(), Vec::new());
    for found in &placed {
        by_uri
            .entry(found.uri.clone())
            .or_default()
            .push(to_lsp_diagnostic(
                found.diagnostic,
                &found.judgement,
                found.range,
            ));
    }
    for (uri, summary) in summarize_includes(document, source_map, &placed, placement, encoding) {
        by_uri.entry(uri).or_default().push(summary);
    }
    by_uri
}

/// The diagnostics to publish for a project's `conf.py`, whose text is
/// `text`, from what reading it found. No `.. noqa:` applies: a fault in the
/// project's configuration is no document's to silence.
#[must_use]
pub fn conf_diagnostics(
    findings: &[Diagnostic],
    text: &str,
    encoding: PositionEncoding,
) -> Vec<lsp_types::Diagnostic> {
    let text = rinx_parser::source_text(text);
    findings
        .iter()
        .map(|finding| {
            let range = finding
                .span
                .map_or_else(Range::default, |span| to_lsp_range(span, &text, encoding));
            to_lsp_diagnostic(finding, &Judgement::as_reported(finding), range)
        })
        .collect()
}

/// Converts one diagnostic, placed at `range`, shown as `judgement` says.
pub(crate) fn to_lsp_diagnostic(
    diagnostic: &Diagnostic,
    judgement: &Judgement,
    range: Range,
) -> lsp_types::Diagnostic {
    lsp_types::Diagnostic {
        range,
        severity: Some(judgement.severity),
        code: Some(NumberOrString::String(diagnostic.code.as_str().to_string())),
        code_description: code_description(diagnostic.code),
        source: Some(SOURCE.to_string()),
        message: judgement.message.clone(),
        ..lsp_types::Diagnostic::default()
    }
}

/// Where `code` is documented: its section of the published page, whose id is
/// the one the page's heading — the bare code — gets from [`section_slug`].
///
/// `None` only if that address were not a URI, which a test rules out for
/// every code.
fn code_description(code: DiagnosticCode) -> Option<CodeDescription> {
    let href = PublishedPage::Diagnostics.section_url(&section_slug(code.as_str()));
    href.parse().ok().map(|href| CodeDescription { href })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::DeclaredReads;
    use lsp_types::DiagnosticSeverity;
    /// Parses `text`, the content of the document at `uri`, and converts what the
    /// parser reported — [`parse_source`] then [`diagnose_source`], for a
    /// document outside every workspace folder.
    fn document_diagnostics(
        uri: &Uri,
        text: &str,
        open: &DocumentStore,
        encoding: PositionEncoding,
    ) -> DocumentDiagnosis {
        diagnose_source(
            uri,
            &parse_source(uri, None, None, text, &ParseSettings::default(), open),
            &RenderFindings::default(),
            &Strictness::default(),
            open,
            encoding,
        )
    }

    use rinx_ast::{FileId, Position, Span, Suppression, SuppressionCodes};

    fn uri(text: &str) -> Uri {
        text.parse().expect("valid uri")
    }

    /// What parsing `text` at `uri`, with nothing else open, reports on the
    /// document itself.
    fn own_diagnostics(uri: &Uri, text: &str) -> Vec<lsp_types::Diagnostic> {
        let mut diagnosis = document_diagnostics(
            uri,
            text,
            &DocumentStore::default(),
            PositionEncoding::Utf16,
        );
        diagnosis
            .by_uri
            .remove(uri)
            .expect("the document's own entry")
    }

    /// A scratch directory holding `files`.
    fn temp_directory(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rinx_lsp_diagnostics_{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        for (relative, contents) in files {
            let target = dir.join(relative);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).expect("create temp subdir");
            }
            std::fs::write(target, contents).expect("write temp file");
        }
        dir
    }

    fn file(path: &Path) -> Uri {
        file_uri(path).expect("an absolute path")
    }

    /// The `(line, code)` of every diagnostic in `diagnostics`.
    fn lines_and_codes(diagnostics: &[lsp_types::Diagnostic]) -> Vec<(u32, String)> {
        diagnostics
            .iter()
            .map(|diagnostic| {
                let code = match &diagnostic.code {
                    Some(NumberOrString::String(code)) => code.clone(),
                    other => format!("{other:?}"),
                };
                (diagnostic.range.start.line, code)
            })
            .collect()
    }

    #[test]
    fn test_document_diagnostics_reports_an_unknown_directive() {
        // Given
        let text = "Title\n=====\n\n.. foo::\n";

        // When
        let diagnostics = own_diagnostics(&uri("file:///docs/index.rst"), text);

        // Then
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        let diagnostic = &diagnostics[0];
        assert_eq!(
            diagnostic.code,
            Some(NumberOrString::String("directive.unknown".to_string()))
        );
        assert_eq!(diagnostic.range.start.line, 3);
        assert_eq!(diagnostic.source.as_deref(), Some("rinx"));
    }

    #[test]
    fn test_document_diagnostics_reports_nothing_for_clean_text() {
        // Given
        let text = "Title\n=====\n\nSome *prose*.\n";

        // When
        let diagnostics = own_diagnostics(&uri("file:///docs/index.rst"), text);

        // Then
        assert_eq!(diagnostics, Vec::new());
    }

    #[test]
    fn test_document_diagnostics_honours_a_noqa_naming_the_code() {
        // Given
        let text = ".. noqa: directive.unknown\n\n.. foo::\n";

        // When
        let diagnostics = own_diagnostics(&uri("untitled:Untitled-1"), text);

        // Then
        assert_eq!(diagnostics, Vec::new());
    }

    #[test]
    fn test_document_diagnostics_keeps_what_a_noqa_does_not_name() {
        // Given
        let text = ".. noqa: link.broken-ref\n\n.. foo::\n";

        // When
        let diagnostics = own_diagnostics(&uri("untitled:Untitled-1"), text);

        // Then
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    }

    #[test]
    fn test_document_diagnostics_parses_an_unsaved_buffer() {
        // Given
        let text = ".. foo::\n";

        // When
        let diagnostics = own_diagnostics(&uri("untitled:Untitled-1"), text);

        // Then
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    }

    #[test]
    fn test_document_diagnostics_counts_a_lone_carriage_return_as_a_line_end() {
        // Given — old Mac line endings, which an editor shows as two lines
        let text = "Prose.\r\r.. foo::\r";

        // When
        let diagnostics = own_diagnostics(&uri("untitled:Untitled-1"), text);

        // Then
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].range.start, lsp_types::Position::new(2, 0));
    }

    /// What parsing `text` at `uri` under `settings` reports, by URI.
    fn diagnostics_under(
        uri: &Uri,
        text: &str,
        settings: &ParseSettings,
    ) -> BTreeMap<Uri, Vec<lsp_types::Diagnostic>> {
        let open = DocumentStore::default();
        diagnose_source(
            uri,
            &parse_source(uri, None, None, text, settings, &open),
            &RenderFindings::default(),
            &Strictness::default(),
            &open,
            PositionEncoding::Utf16,
        )
        .by_uri
        .into_iter()
        .collect()
    }

    fn with_splices(prolog: &str, epilog: &str) -> ParseSettings {
        ParseSettings {
            prolog: Some(Splice::unnamed(prolog.to_string())),
            epilog: Some(Splice::unnamed(epilog.to_string())),
            ..ParseSettings::default()
        }
    }

    #[test]
    fn test_parse_source_reports_a_domain_object_described_twice() {
        // When
        let diagnostics = own_diagnostics(
            &uri("file:///docs/api.rst"),
            ".. py:function:: f()\n\n.. py:function:: f()\n",
        );

        // Then — at the later description, as `rinx parse` reports it
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].code,
            Some(lsp_types::NumberOrString::String(
                "object.duplicate-description".to_string()
            ))
        );
        assert_eq!(diagnostics[0].range.start, lsp_types::Position::new(2, 0));
    }

    #[test]
    fn test_parse_source_parses_the_projects_prolog_and_epilog() {
        // Given
        let settings = with_splices(".. |a| replace:: A\n", ".. |b| replace:: B\n");
        let dir = temp_directory("splices", &[]);

        // When — a document on disk, and an unsaved buffer
        let on_disk = diagnostics_under(&file(&dir.join("index.rst")), "|a| and |b|.\n", &settings);
        let unsaved = diagnostics_under(&uri("untitled:Untitled-1"), "|a| and |b|.\n", &settings);

        // Then
        assert!(on_disk.values().all(Vec::is_empty), "{on_disk:?}");
        assert!(unsaved.values().all(Vec::is_empty), "{unsaved:?}");
    }

    #[test]
    fn test_parse_source_names_the_prolog_as_sphinx_does() {
        // When
        let parsed = parse_source(
            &uri("untitled:Untitled-1"),
            None,
            None,
            "Text.\n",
            &with_splices("Prolog.\n", "Epilog.\n"),
            &DocumentStore::default(),
        );

        // Then
        assert_eq!(parsed.document.source_files, [RST_PROLOG, RST_EPILOG]);
    }

    #[test]
    fn test_a_mistake_in_the_prolog_is_placed_at_the_documents_start() {
        // Given — `<rst_prolog>` is no file the editor could open
        let document = uri("file:///docs/index.rst");

        // When
        let by_uri = diagnostics_under(
            &document,
            "Title\n=====\n\nText.\n",
            &with_splices("\n.. nonsense::\n", ""),
        );

        // Then
        assert_eq!(by_uri.keys().collect::<Vec<_>>(), [&document]);
        assert_eq!(
            lines_and_codes(&by_uri[&document]),
            [(0, "directive.unknown".to_string())]
        );
    }

    /// `diagnostics` and `suppressions` on a document at `/docs/index.rst`
    /// whose text is `text`, which included the files `included` (path, text).
    fn convert(
        diagnostics: Vec<Diagnostic>,
        suppressions: Vec<Suppression>,
        text: &str,
        included: &[(&str, &str)],
        open: &DocumentStore,
    ) -> BTreeMap<Uri, Vec<lsp_types::Diagnostic>> {
        convert_with_rendered(diagnostics, &[], suppressions, text, included, open)
    }

    /// [`convert`] of `diagnostics` found in a document of a project with
    /// `strictness`.
    fn convert_under(
        diagnostics: Vec<Diagnostic>,
        strictness: &Strictness,
    ) -> Vec<lsp_types::Diagnostic> {
        let mut document = Document::new("/docs/index.rst".to_string(), Vec::new());
        document.diagnostics = diagnostics;
        let index = uri("file:///docs/index.rst");
        let mut converted = to_lsp_diagnostics(
            &document,
            &SourceMap::default(),
            &[],
            &RenderFindings::default(),
            strictness,
            &Placement {
                uri: &index,
                text: "a\nb\nc\n",
                reads: &FileReads::default(),
                open: &DocumentStore::default(),
            },
            PositionEncoding::Utf16,
        );
        converted.remove(&index).unwrap_or_default()
    }

    /// [`convert`], with `rendered` found by rendering the document.
    fn convert_with_rendered(
        diagnostics: Vec<Diagnostic>,
        rendered: &[Diagnostic],
        suppressions: Vec<Suppression>,
        text: &str,
        included: &[(&str, &str)],
        open: &DocumentStore,
    ) -> BTreeMap<Uri, Vec<lsp_types::Diagnostic>> {
        let mut document = Document::new("/docs/index.rst".to_string(), Vec::new());
        document.diagnostics = diagnostics;
        document.suppressions = suppressions;
        let mut reads = FileReads::default();
        for (path, contents) in included {
            document.intern_source_file(*path);
            reads.paths.insert(PathBuf::from(path));
            reads
                .texts
                .insert(PathBuf::from(path), (*contents).to_string());
        }
        to_lsp_diagnostics(
            &document,
            &SourceMap::default(),
            &[],
            &RenderFindings {
                reported: rendered.to_vec(),
                ..RenderFindings::default()
            },
            &Strictness::default(),
            &Placement {
                uri: &uri("file:///docs/index.rst"),
                text,
                reads: &reads,
                open,
            },
            PositionEncoding::Utf16,
        )
    }

    fn in_fragment(line: u32, column: u32) -> Span {
        Span::new(Position::new(line, column), Position::new(line, column + 1))
            .with_file(Some(FileId::new(0)))
    }

    #[test]
    fn test_to_lsp_diagnostics_reports_what_rendering_found_beside_the_parse() {
        // Given a broken reference on line 2 and an unknown directive on line 1
        let parsed = vec![Diagnostic::new(
            DiagnosticCode::DirectiveUnknown,
            "unknown directive type 'foo'",
            Span::new(Position::new(1, 1), Position::new(1, 9)),
        )];
        let rendered = [Diagnostic::new(
            DiagnosticCode::LinkBrokenRef,
            "broken ref 'missing'",
            Span::new(Position::new(2, 5), Position::new(2, 19)),
        )];

        // When
        let converted = convert_with_rendered(
            parsed,
            &rendered,
            Vec::new(),
            ".. foo::\nSee :ref:`missing`.\n",
            &[],
            &DocumentStore::default(),
        );

        // Then
        let own = &converted[&uri("file:///docs/index.rst")];
        let shown: Vec<(&str, u32)> = own
            .iter()
            .map(|diagnostic| (diagnostic.message.as_str(), diagnostic.range.start.line))
            .collect();
        assert_eq!(
            shown,
            [
                ("unknown directive type 'foo'", 0),
                ("broken ref 'missing'", 1)
            ]
        );
        assert_eq!(
            own[1].code,
            Some(NumberOrString::String("link.broken-ref".to_string()))
        );
    }

    #[test]
    fn test_shown_findings_leave_out_the_undeclared_and_the_silenced() {
        // Given — a parse finding, a silenced one, and a build-file fault
        let found = |line| {
            Diagnostic::new(
                DiagnosticCode::DirectiveUnknown,
                "unknown",
                Span::new(Position::new(line, 1), Position::new(line, 9)),
            )
        };
        let mut document = Document::new("/docs/index.rst".to_string(), Vec::new());
        document.diagnostics = vec![found(1), found(3)];
        document.suppressions = vec![Suppression {
            start_line: 3,
            end_line: 3,
            codes: SuppressionCodes::All,
            file: None,
        }];
        let undeclared = [found(2)];
        let index = uri("file:///docs/index.rst");
        let reads = FileReads::default();
        let open = DocumentStore::default();
        let placement = Placement {
            uri: &index,
            text: ".. foo::\n.. foo::\n.. foo::\n",
            reads: &reads,
            open: &open,
        };
        let rendered = RenderFindings::default();

        // When
        let shown = shown_findings(
            &document,
            &rendered,
            &Strictness::default(),
            &placement,
            PositionEncoding::Utf16,
        );
        let published = to_lsp_diagnostics(
            &document,
            &SourceMap::default(),
            &undeclared,
            &rendered,
            &Strictness::default(),
            &placement,
            PositionEncoding::Utf16,
        );

        // Then — the one shown that a comment could silence
        let lines: Vec<u32> = shown.iter().map(|found| found.range.start.line).collect();
        assert_eq!(lines, [0]);
        assert_eq!(published[&index].len(), 2);
    }

    #[test]
    fn test_to_lsp_diagnostics_lets_a_noqa_silence_what_rendering_found() {
        // Given
        let span = Span::new(Position::new(3, 1), Position::new(3, 5));
        let rendered = [Diagnostic::new(
            DiagnosticCode::LinkBrokenRef,
            "broken ref 'x'",
            span,
        )];
        let suppressions = vec![Suppression {
            start_line: 3,
            end_line: 3,
            codes: SuppressionCodes::Only(vec![DiagnosticCode::LinkBrokenRef]),
            file: None,
        }];

        // When
        let converted = convert_with_rendered(
            Vec::new(),
            &rendered,
            suppressions,
            "a\nb\nc\n",
            &[],
            &DocumentStore::default(),
        );

        // Then
        assert_eq!(converted[&uri("file:///docs/index.rst")], Vec::new());
    }

    #[test]
    fn test_to_lsp_diagnostics_places_a_rendered_finding_in_its_fragment() {
        // Given a broken reference found inside an included fragment
        let rendered = [Diagnostic::new(
            DiagnosticCode::LinkBrokenRef,
            "broken ref 'x'",
            in_fragment(2, 1),
        )];

        // When
        let converted = convert_with_rendered(
            Vec::new(),
            &rendered,
            Vec::new(),
            "a\n",
            &[("/docs/part.rst", "x\n:ref:`x`\n")],
            &DocumentStore::default(),
        );

        // Then
        let fragment = &converted[&uri("file:///docs/part.rst")];
        assert_eq!(fragment[0].range.start, lsp_types::Position::new(1, 0));
    }

    #[test]
    fn test_to_lsp_diagnostics_places_a_spanless_diagnostic_at_the_start() {
        // Given
        let diagnostics = vec![Diagnostic::without_span(
            DiagnosticCode::CsvMalformedData,
            "bad row",
        )];

        // When
        let converted = convert(
            diagnostics,
            Vec::new(),
            "text\n",
            &[],
            &DocumentStore::default(),
        );

        // Then
        let own = &converted[&uri("file:///docs/index.rst")];
        assert_eq!(own.len(), 1);
        assert_eq!(own[0].range, Range::default());
        assert_eq!(own[0].message, "bad row");
    }

    #[test]
    fn test_to_lsp_diagnostics_leaves_out_a_suppressed_diagnostic() {
        // Given
        let span = Span::new(Position::new(3, 1), Position::new(3, 5));
        let diagnostics = vec![Diagnostic::new(DiagnosticCode::CsvNoData, "no data", span)];
        let suppressions = vec![Suppression {
            start_line: 3,
            end_line: 3,
            codes: SuppressionCodes::Only(vec![DiagnosticCode::CsvNoData]),
            file: None,
        }];

        // When
        let converted = convert(
            diagnostics,
            suppressions,
            "a\nb\nc\n",
            &[],
            &DocumentStore::default(),
        );

        // Then — the document is still listed, with nothing to show
        assert_eq!(
            converted,
            BTreeMap::from([(uri("file:///docs/index.rst"), Vec::new())])
        );
    }

    #[test]
    fn test_to_lsp_diagnostics_places_a_fragment_diagnostic_in_the_fragment() {
        // Given a diagnostic on the fragment's second line, after an astral
        // character the range must count in the fragment's own text
        let diagnostics = vec![Diagnostic::new(
            DiagnosticCode::DirectiveUnknown,
            "unknown",
            in_fragment(2, 2),
        )];

        // When
        let converted = convert(
            diagnostics,
            Vec::new(),
            "a\n",
            &[("/docs/part.rst", "x\n🦀.. foo::\n")],
            &DocumentStore::default(),
        );

        // Then
        assert_eq!(converted[&uri("file:///docs/index.rst")], Vec::new());
        let fragment = &converted[&uri("file:///docs/part.rst")];
        assert_eq!(fragment[0].range.start, lsp_types::Position::new(1, 2));
    }

    #[test]
    fn test_to_lsp_diagnostics_names_an_open_fragment_by_the_clients_uri() {
        // Given a fragment the client opened under a differently encoded URI
        let client_uri = uri("file:///docs/p%61rt.rst");
        let mut open = DocumentStore::default();
        open.open(client_uri.clone(), 1, "x\n".to_string());
        let diagnostics = vec![Diagnostic::new(
            DiagnosticCode::DirectiveUnknown,
            "unknown",
            in_fragment(1, 1),
        )];

        // When
        let converted = convert(
            diagnostics,
            Vec::new(),
            "a\n",
            &[("/docs/part.rst", "x\n")],
            &open,
        );

        // Then
        assert!(converted.contains_key(&client_uri), "{converted:?}");
    }

    #[test]
    fn test_to_lsp_diagnostics_places_an_unnamed_fragment_at_the_documents_start() {
        // Given a span whose file id the document never recorded
        let diagnostics = vec![Diagnostic::new(
            DiagnosticCode::DirectiveUnknown,
            "unknown",
            in_fragment(5, 1),
        )];

        // When
        let converted = convert(
            diagnostics,
            Vec::new(),
            "a\n",
            &[],
            &DocumentStore::default(),
        );

        // Then — never on line 5 of the document, which is another file's line
        let own = &converted[&uri("file:///docs/index.rst")];
        assert_eq!(own[0].range, Range::default());
    }

    #[test]
    fn test_to_lsp_diagnostic_converts_code_message_and_range() {
        // Given
        let span = Span::new(Position::new(1, 2), Position::new(1, 4));
        let diagnostic = Diagnostic::new(DiagnosticCode::CsvNoData, "no data", span);
        let range = to_lsp_range(span, "π abc\n", PositionEncoding::Utf16);

        // When
        let converted = to_lsp_diagnostic(&diagnostic, &Judgement::as_reported(&diagnostic), range);

        // Then
        assert_eq!(
            converted.range,
            lsp_types::Range::new(
                lsp_types::Position::new(0, 1),
                lsp_types::Position::new(0, 3)
            )
        );
        assert_eq!(
            converted.code,
            Some(NumberOrString::String(
                DiagnosticCode::CsvNoData.as_str().to_string()
            ))
        );
        assert_eq!(converted.severity, Some(DiagnosticSeverity::WARNING));
        assert_eq!(
            converted.code_description,
            code_description(DiagnosticCode::CsvNoData)
        );
    }

    #[test]
    fn test_to_lsp_diagnostic_shows_the_severity_and_message_it_is_judged_with() {
        // Given
        let diagnostic = Diagnostic::new(
            DiagnosticCode::LinkBrokenObject,
            "broken",
            Span::new(Position::new(1, 1), Position::new(1, 2)),
        );
        let judgement = Judgement {
            severity: DiagnosticSeverity::HINT,
            message: "broken; it may be defined elsewhere".to_string(),
        };

        // When
        let converted = to_lsp_diagnostic(&diagnostic, &judgement, Range::default());

        // Then — the code still names what the build reports
        assert_eq!(converted.severity, Some(DiagnosticSeverity::HINT));
        assert_eq!(converted.message, "broken; it may be defined elsewhere");
        assert_eq!(
            converted.code,
            Some(NumberOrString::String("link.broken-object".to_string()))
        );
    }

    #[test]
    fn test_to_lsp_diagnostics_judges_each_diagnostic_by_the_projects_strictness() {
        // Given an autodoc project, a directive autodoc provides and a typo
        let strictness = Strictness::legacy(&["sphinx.ext.autodoc".to_string()]);
        let found = ["automodule", "automodul"].map(|name| {
            Diagnostic::new(
                DiagnosticCode::DirectiveUnknown,
                format!("unknown directive type '{name}'"),
                Span::new(Position::new(1, 1), Position::new(1, 2)),
            )
            .about(rinx_ast::DiagnosticSubject::Directive(name.to_string()))
        });

        // When
        let converted = convert_under(found.to_vec(), &strictness);

        // Then
        let severities: Vec<_> = converted.iter().map(|d| d.severity).collect();
        assert_eq!(
            severities,
            [
                Some(DiagnosticSeverity::INFORMATION),
                Some(DiagnosticSeverity::WARNING)
            ]
        );
    }

    #[test]
    fn test_document_diagnostics_underlines_a_mistake_in_an_included_file() {
        // Given
        let dir = temp_directory("included", &[("part.rst", "Fine.\n\n.. foo::\n")]);
        let index = dir.join("index.rst");

        // When
        let diagnosis = document_diagnostics(
            &file(&index),
            "Title\n=====\n\n.. include:: part.rst\n",
            &DocumentStore::default(),
            PositionEncoding::Utf16,
        );

        // Then — on the fragment, and summarized on the include's line
        let summary = &diagnosis.by_uri[&file(&index)];
        assert_eq!(summary.len(), 1, "{summary:?}");
        assert_eq!(summary[0].range.start.line, 3);
        assert_eq!(summary[0].severity, Some(DiagnosticSeverity::INFORMATION));
        assert_eq!(
            lines_and_codes(&diagnosis.by_uri[&file(&dir.join("part.rst"))]),
            vec![(2, "directive.unknown".to_string())]
        );
        assert_eq!(diagnosis.reads, BTreeSet::from([dir.join("part.rst")]));
    }

    /// Settings rendering a document as a Jinja template with `context`,
    /// reading only `parse_data` when it is given.
    fn templated(context: &[(&str, &str)], parse_data: Option<&[PathBuf]>) -> ParseSettings {
        ParseSettings {
            jinja: Some(
                context
                    .iter()
                    .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
                    .collect(),
            ),
            parse_data: parse_data
                .map(|files| DeclaredReads::new(files.iter().cloned().collect(), BTreeMap::new())),
            ..ParseSettings::default()
        }
    }

    /// What parsing `text` as `dir`'s `index.rst` under `settings` reports,
    /// with `dir` the source root.
    fn diagnose_in(
        dir: &Path,
        text: &str,
        settings: &ParseSettings,
        open: &DocumentStore,
    ) -> DocumentDiagnosis {
        let uri = file(&dir.join("index.rst"));
        diagnose_source(
            &uri,
            &parse_source(&uri, Some("index.rst"), Some(dir), text, settings, open),
            &RenderFindings::default(),
            &Strictness::default(),
            open,
            PositionEncoding::Utf16,
        )
    }

    /// A heading whose rendered title fits its underline, and whose written
    /// one does not.
    const RELEASE_HEADING: &str = "Release {{ release }}\n===========\n";

    #[test]
    fn test_parse_source_renders_a_templated_document_with_its_context() {
        // Given
        let dir = temp_directory("jinja_context", &[]);
        let settings = templated(&[("release", "0.1")], None);

        // When
        let diagnosis = diagnose_in(&dir, RELEASE_HEADING, &settings, &DocumentStore::default());

        // Then the title is `Release 0.1`, which its underline fits
        assert_eq!(diagnosis.by_uri[&file(&dir.join("index.rst"))], Vec::new());
    }

    #[test]
    fn test_parse_source_leaves_a_document_unrendered_without_jinja() {
        // Given
        let dir = temp_directory("jinja_off", &[]);

        // When
        let diagnosis = diagnose_in(
            &dir,
            RELEASE_HEADING,
            &ParseSettings::default(),
            &DocumentStore::default(),
        );

        // Then the written title is too long for its underline
        assert_eq!(
            lines_and_codes(&diagnosis.by_uri[&file(&dir.join("index.rst"))]),
            vec![(0, "heading.underline-too-short".to_string())]
        );
    }

    #[test]
    fn test_parse_source_reports_an_undefined_name_on_its_written_line() {
        // Given
        let dir = temp_directory("jinja_undefined", &[]);
        let settings = templated(&[], None);

        // When
        let diagnosis = diagnose_in(
            &dir,
            "Prose.\n\nRelease {{ release }}.\n",
            &settings,
            &DocumentStore::default(),
        );

        // Then
        assert_eq!(
            lines_and_codes(&diagnosis.by_uri[&file(&dir.join("index.rst"))]),
            vec![(2, "jinja.undefined-value".to_string())]
        );
    }

    #[test]
    fn test_parse_source_places_a_mistake_below_an_include_on_its_written_line() {
        // Given a template of three lines, included above a mistake
        let dir = temp_directory(
            "jinja_below",
            &[("_templates/header.rst", "One.\n\nTwo.\n")],
        );
        let settings = templated(&[], None);

        // When
        let diagnosis = diagnose_in(
            &dir,
            "{% include \"_templates/header.rst\" %}\n\n.. foo::\n",
            &settings,
            &DocumentStore::default(),
        );

        // Then the template was rendered in, and the mistake is on the line
        // it was written on, not the line the rendered text holds it on
        assert_eq!(
            diagnosis.reads,
            BTreeSet::from([dir.join("_templates/header.rst")])
        );
        assert_eq!(
            lines_and_codes(&diagnosis.by_uri[&file(&dir.join("index.rst"))]),
            vec![(2, "directive.unknown".to_string())]
        );
    }

    #[test]
    fn test_parse_source_places_a_mistake_in_a_template_in_the_template() {
        // Given
        let dir = temp_directory(
            "jinja_inside",
            &[("_templates/header.rst", "Fine.\n\n.. foo::\n")],
        );
        let settings = templated(&[], None);

        // When
        let diagnosis = diagnose_in(
            &dir,
            "Prose.\n\n{% include \"_templates/header.rst\" %}\n",
            &settings,
            &DocumentStore::default(),
        );

        // Then
        let template = dir.join("_templates/header.rst");
        assert_eq!(
            lines_and_codes(&diagnosis.by_uri[&file(&template)]),
            vec![(2, "directive.unknown".to_string())]
        );
        assert_eq!(diagnosis.reads, BTreeSet::from([template]));
    }

    #[test]
    fn test_parse_source_reads_an_open_template_from_its_buffer() {
        // Given a template saved clean but broken in the editor
        let dir = temp_directory("jinja_buffered", &[("_templates/header.rst", "Fine.\n")]);
        let template = file(&dir.join("_templates/header.rst"));
        let mut open = DocumentStore::default();
        open.open(template.clone(), 3, "Fine.\n\n.. foo::\n".to_string());

        // When
        let diagnosis = diagnose_in(
            &dir,
            "{% include \"_templates/header.rst\" %}\n",
            &templated(&[], None),
            &open,
        );

        // Then
        assert_eq!(
            lines_and_codes(&diagnosis.by_uri[&template]),
            vec![(2, "directive.unknown".to_string())]
        );
    }

    #[test]
    fn test_parse_source_refuses_a_template_outside_parse_data() {
        // Given a template on the disk that the library did not declare
        let dir = temp_directory("jinja_undeclared", &[("_templates/header.rst", "Fine.\n")]);
        let settings = templated(&[], Some(&[]));

        // When
        let diagnosis = diagnose_in(
            &dir,
            "{% include \"_templates/header.rst\" %}\n",
            &settings,
            &DocumentStore::default(),
        );

        // Then it is refused as the build's parse action refuses it
        let own = &diagnosis.by_uri[&file(&dir.join("index.rst"))];
        assert_eq!(
            lines_and_codes(own),
            vec![(0, "jinja.template-not-found".to_string())]
        );
        assert!(own[0].message.contains("parse_data"), "{}", own[0].message);
    }

    #[test]
    fn test_document_diagnostics_reads_an_open_fragment_from_its_buffer() {
        // Given a fragment saved clean but broken in the editor
        let dir = temp_directory("buffered", &[("part.rst", "Fine.\n")]);
        let part = file(&dir.join("part.rst"));
        let mut open = DocumentStore::default();
        open.open(part.clone(), 3, "Fine.\n\n.. foo::\n".to_string());

        // When
        let diagnosis = document_diagnostics(
            &file(&dir.join("index.rst")),
            ".. include:: part.rst\n",
            &open,
            PositionEncoding::Utf16,
        );

        // Then
        assert_eq!(
            lines_and_codes(&diagnosis.by_uri[&part]),
            vec![(2, "directive.unknown".to_string())]
        );
    }

    #[test]
    fn test_document_diagnostics_honours_a_noqa_in_the_fragment_only_there() {
        // Given one fragment silencing its own mistake, and an includer whose
        // noqa names the same code for its own following block
        let dir = temp_directory(
            "noqa",
            &[
                ("quiet.rst", ".. noqa: directive.unknown\n\n.. foo::\n"),
                ("loud.rst", ".. foo::\n"),
            ],
        );

        // When
        let diagnosis = document_diagnostics(
            &file(&dir.join("index.rst")),
            ".. include:: quiet.rst\n\n.. noqa: directive.unknown\n\n.. include:: loud.rst\n",
            &DocumentStore::default(),
            PositionEncoding::Utf16,
        );

        // Then — the includer's comment does not reach into the fragment
        assert_eq!(diagnosis.by_uri.get(&file(&dir.join("quiet.rst"))), None);
        assert_eq!(
            lines_and_codes(&diagnosis.by_uri[&file(&dir.join("loud.rst"))]),
            vec![(0, "directive.unknown".to_string())]
        );
    }

    #[test]
    fn test_document_diagnostics_attributes_a_nested_include_to_the_inner_file() {
        // Given
        let dir = temp_directory(
            "nested",
            &[
                ("outer.rst", ".. include:: inner/inner.rst\n"),
                ("inner/inner.rst", "\n.. foo::\n"),
            ],
        );

        // When
        let diagnosis = document_diagnostics(
            &file(&dir.join("index.rst")),
            ".. include:: outer.rst\n",
            &DocumentStore::default(),
            PositionEncoding::Utf16,
        );

        // Then
        assert_eq!(
            lines_and_codes(&diagnosis.by_uri[&file(&dir.join("inner/inner.rst"))]),
            vec![(1, "directive.unknown".to_string())]
        );
        assert_eq!(
            diagnosis.reads,
            BTreeSet::from([dir.join("inner/inner.rst"), dir.join("outer.rst")])
        );
    }

    #[test]
    fn test_code_description_links_the_codes_section() {
        // Given / When
        let description = code_description(DiagnosticCode::DirectiveUnknown);

        // Then
        assert_eq!(
            description.map(|description| description.href.as_str().to_string()),
            Some(
                "https://nachstedt.github.io/rinx/latest/docs/diagnostics.html#directive-unknown"
                    .to_string()
            )
        );
    }

    #[test]
    fn test_every_code_has_a_code_description() {
        // Given / When
        let undescribed: Vec<&str> = DiagnosticCode::ALL
            .iter()
            .filter(|code| code_description(**code).is_none())
            .map(|code| code.as_str())
            .collect();

        // Then
        assert_eq!(undescribed, Vec::<&str>::new());
    }

    /// Properties over generated documents: whatever the text, the parse must
    /// not panic and every range must point into the text the editor shows.
    mod properties {
        use super::*;
        use proptest::prelude::*;

        /// Text built from reStructuredText's building blocks, so the
        /// constructs that report diagnostics are actually reached — plus
        /// arbitrary characters, astral ones and every line terminator.
        fn rst_like_text() -> impl Strategy<Value = String> {
            let piece = prop_oneof![
                Just(".. ".to_string()),
                Just("::".to_string()),
                Just(":ref:`".to_string()),
                Just("`".to_string()),
                Just("|".to_string()),
                Just("*".to_string()),
                Just("_".to_string()),
                Just("=====".to_string()),
                Just("- ".to_string()),
                Just("#. ".to_string()),
                Just("+---+".to_string()),
                Just(":option: ".to_string()),
                Just("   ".to_string()),
                Just("\t".to_string()),
                Just("\n".to_string()),
                Just("\n\n".to_string()),
                Just("\r\n".to_string()),
                Just("\r".to_string()),
                Just("🦀".to_string()),
                Just("foo".to_string()),
                Just("include".to_string()),
                Just("toctree".to_string()),
                "\\PC{0,8}",
            ];
            prop::collection::vec(piece, 0..40).prop_map(|pieces| pieces.concat())
        }

        /// The document's lines as the protocol counts them: `\r\n`, `\n`
        /// and a lone `\r` each end one.
        fn protocol_lines(text: &str) -> Vec<String> {
            let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
            normalized.split('\n').map(str::to_string).collect()
        }

        proptest! {
            #[test]
            fn test_document_diagnostics_never_panics_and_stays_in_the_text(
                text in rst_like_text(),
            ) {
                // Given
                let lines = protocol_lines(&text);

                // When
                let diagnostics = own_diagnostics(&uri("untitled:Untitled-1"), &text);

                // Then
                for diagnostic in &diagnostics {
                    for point in [diagnostic.range.start, diagnostic.range.end] {
                        let line = lines.get(point.line as usize);
                        prop_assert!(line.is_some(), "{diagnostic:?} past the end of {text:?}");
                        let width = line.map_or(0, |line| line.encode_utf16().count());
                        prop_assert!(
                            point.character as usize <= width,
                            "{diagnostic:?} past the end of its line in {text:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn test_conf_diagnostics_places_each_finding_in_conf_py() {
        // Given
        let text = "# é\nroot_doc = compute()\n";
        let findings = crate::project::read_sphinx_conf(text).findings;

        // When
        let diagnostics = conf_diagnostics(&findings, text, PositionEncoding::Utf16);

        // Then
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].range.start, lsp_types::Position::new(1, 11));
        assert_eq!(
            diagnostics[0].code,
            Some(NumberOrString::String("conf.unread-setting".to_string()))
        );
        assert!(diagnostics[0].code_description.is_some());
    }

    #[test]
    fn test_conf_diagnostics_places_a_finding_without_a_position_at_the_start() {
        // Given
        let findings = [Diagnostic::without_span(
            DiagnosticCode::ConfDuplicateSource,
            "two",
        )];

        // When
        let diagnostics = conf_diagnostics(&findings, "", PositionEncoding::Utf16);

        // Then
        assert_eq!(diagnostics[0].range, Range::default());
    }

    /// The conversion of a document whose every line `.. noqa:` silences,
    /// with `undeclared` and `rendered` found about it.
    fn convert_silenced(
        undeclared: &[Diagnostic],
        rendered: &RenderFindings,
    ) -> Vec<lsp_types::Diagnostic> {
        let mut document = Document::new("/docs/index.rst".to_string(), Vec::new());
        document.suppressions = vec![Suppression {
            start_line: 1,
            end_line: 3,
            codes: SuppressionCodes::All,
            file: None,
        }];
        let index = uri("file:///docs/index.rst");
        to_lsp_diagnostics(
            &document,
            &SourceMap::default(),
            undeclared,
            rendered,
            &Strictness::Rinx,
            &Placement {
                uri: &index,
                text: "a\nb\nc\n",
                reads: &FileReads::default(),
                open: &DocumentStore::default(),
            },
            PositionEncoding::Utf16,
        )
        .remove(&index)
        .unwrap_or_default()
    }

    fn on_line_two(code: DiagnosticCode) -> Diagnostic {
        Diagnostic::new(
            code,
            "found",
            Span::new(Position::new(2, 1), Position::new(2, 2)),
        )
    }

    #[test]
    fn test_an_undeclared_use_is_an_error_no_noqa_silences() {
        // Given
        let undeclared = [on_line_two(DiagnosticCode::ToctreeUndeclaredDependency)];

        // When
        let converted = convert_silenced(&undeclared, &RenderFindings::default());

        // Then
        assert_eq!(converted.len(), 1);
        assert_eq!(converted[0].severity, Some(DiagnosticSeverity::ERROR));
        assert_eq!(converted[0].range.start.line, 1);
    }

    #[test]
    fn test_a_failing_render_finding_is_an_error_a_noqa_silences() {
        // Given — as the build applies `.. noqa:` before `strict_links` fails
        let rendered = RenderFindings {
            failing: vec![on_line_two(DiagnosticCode::LinkBrokenRef)],
            ..RenderFindings::default()
        };

        // When
        let silenced = convert_silenced(&[], &rendered);
        let shown = convert_with_failing(&rendered);

        // Then
        assert!(silenced.is_empty(), "{silenced:?}");
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].severity, Some(DiagnosticSeverity::ERROR));
    }

    /// The conversion of a document with no `.. noqa:`, rendered as
    /// `rendered`.
    fn convert_with_failing(rendered: &RenderFindings) -> Vec<lsp_types::Diagnostic> {
        let document = Document::new("/docs/index.rst".to_string(), Vec::new());
        let index = uri("file:///docs/index.rst");
        to_lsp_diagnostics(
            &document,
            &SourceMap::default(),
            &[],
            rendered,
            &Strictness::Rinx,
            &Placement {
                uri: &index,
                text: "a\nb\nc\n",
                reads: &FileReads::default(),
                open: &DocumentStore::default(),
            },
            PositionEncoding::Utf16,
        )
        .remove(&index)
        .unwrap_or_default()
    }

    #[test]
    fn test_parse_prefix_reports_the_roles_the_text_defined() {
        // Given
        let text = ".. role:: python(code)\n\nCall :\n";

        // When
        let parsed = parse_prefix(
            &uri("untitled:notes"),
            None,
            None,
            text,
            &ParseSettings::default(),
            &DocumentStore::default(),
        );

        // Then
        let names: Vec<&str> = parsed
            .roles
            .defined
            .iter()
            .map(|role| role.name.as_str())
            .collect();
        assert_eq!(names, ["python"]);
    }
}
