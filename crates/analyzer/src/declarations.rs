//! Whether a document uses only what its Bazel build declared.
//!
//! The parser is resilient and unaware of build configuration: it parses a
//! diagram or an image whether or not anything will compile or bundle it. The
//! build is strict, and fails on what a library left out — `diagrams = True`,
//! an `images` or a `downloads` entry. The worker's `parse` and
//! `validate_assets` actions and the language server both ask these
//! functions, so the editor underlines exactly what fails the build. Which
//! files a page embeds is answered here too, for the worker's `embed_assets`
//! action and the language server's render alike.
//!
//! None of these is subject to `.. noqa:`: each is a fault of the build file,
//! which no comment in a document should be able to hide.
//!
//! A picture or a download above the source root ([`refused_assets`]) is a
//! fault of the document, which no declaration mends. No comment hides it
//! either, as none hides a file that could not be read: the page would lack it.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use rinx_ast::{
    AssetUri, Diagnostic, DiagnosticCode, Directive, Document, ImageLoading, ImageOptions,
    InlineNode, MarkdownTarget, ModulePath, Node, RefusedPath, Span, SubstitutionKind,
    escape_control_characters, for_each_inline_list, inline_nodes, resolve_from_document,
    unknown_module_message, walk_nodes,
};

/// The files a site bundles, as paths from the source root — what
/// [`rinx_ast::AssetUri::resolve`] yields.
///
/// A trait because the two callers know it differently: the worker by what
/// reached the site's bundle directories, the language server by what the
/// manifest's libraries declare.
pub trait DeclaredFiles {
    /// Whether the site bundles `path` into `_images/`.
    fn has_image(&self, path: &Path) -> bool;
    /// Whether the site bundles `path` into `_downloads/`.
    fn has_download(&self, path: &Path) -> bool;
    /// Whether the site has anything of `module`, whose own files are not at the
    /// source root.
    fn has_module(&self, module: &str) -> bool;
}

/// One error per picture, per linked `:download:` and per Markdown link to a
/// `path:` in `doc` naming a project file `declared` does not hold, at the
/// construct.
///
/// External URLs and the `!` form of `:download:` name nothing to bundle and
/// are skipped, and so is a file above the source root, which
/// [`refused_assets`] reports. A role a `replace::` substitution copies into
/// several places is reported once, where it was written.
#[must_use]
pub fn undeclared_assets(doc: &Document, declared: &dyn DeclaredFiles) -> Vec<Diagnostic> {
    let images = image_paths(doc)
        .into_iter()
        .filter(|file| !matches!(&file.path, Ok(path) if declared.has_image(path)))
        .filter_map(|file| undeclared_asset(doc, declared, &file, AssetKind::Image));
    let downloads = download_paths(doc)
        .into_iter()
        .filter(|file| !matches!(&file.path, Ok(path) if declared.has_download(path)))
        .filter_map(|file| undeclared_asset(doc, declared, &file, AssetKind::Download));
    images.chain(downloads).collect()
}

/// What a document names a file for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssetKind {
    Image,
    Download,
}

impl AssetKind {
    /// What a message calls the file.
    const fn name(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Download => "download file",
        }
    }

    /// The attribute of a library that declares it.
    const fn attribute(self) -> &'static str {
        match self {
            Self::Image => "images",
            Self::Download => "downloads",
        }
    }

    /// The code of one that the site does not have.
    const fn undeclared(self) -> DiagnosticCode {
        match self {
            Self::Image => DiagnosticCode::ImageUndeclared,
            Self::Download => DiagnosticCode::DownloadUndeclared,
        }
    }

    /// The code of one whose path no build follows, for the reason in `refused`.
    const fn refused(self, refused: &RefusedPath) -> DiagnosticCode {
        match self {
            _ if !refused.is_above_source_root() => self.undeclared(),
            Self::Image => DiagnosticCode::ImageAboveSourceRoot,
            Self::Download => DiagnosticCode::DownloadAboveSourceRoot,
        }
    }
}

/// The error for `file`, which the site does not have, unless its path is refused.
fn undeclared_asset(
    doc: &Document,
    declared: &dyn DeclaredFiles,
    file: &WrittenFile,
    kind: AssetKind,
) -> Option<Diagnostic> {
    let path = file.path.as_ref().ok()?;
    let attribute = kind.attribute();
    let mut remedy =
        format!("if this is a Bazel build, add it to the library's {attribute} attribute");
    let has_module = |module: &str| declared.has_module(module);
    if let Some(module) = doc.written_in().unknown_module(&file.written, has_module) {
        let _ = write!(
            remedy,
            "; {}",
            unknown_module_message(module, kind.attribute())
        );
    }
    // One in a module is called as its author does, and else by where it is.
    let named = ModulePath::parse(&file.written)
        .is_none()
        .then(|| shown_path(path));
    let shown = named
        .clone()
        .unwrap_or_else(|| escape_control_characters(&file.written).into_owned());
    let message = format!("{} {shown} was not bundled — {remedy}", kind.name());
    Some(Diagnostic::at(kind.undeclared(), message, file.span).naming(named))
}

/// One error per picture, per linked `:download:` and per Markdown link to a
/// `path:` in `doc` whose path no build follows, at the construct: it names a file
/// above the source root, or one of another module without naming the module.
/// Where `is_reachable` says that the build may get there all the same, there is
/// none: a Sphinx project may lie in a folder of a Bazel workspace, whose root
/// is that of its build, and without a build, nobody knows what a module has.
///
/// A plain Markdown link is not here, but a broken link where it leads out.
#[must_use]
pub fn refused_assets(
    doc: &Document,
    is_reachable: &dyn Fn(&RefusedPath) -> bool,
) -> Vec<Diagnostic> {
    let of_kind = |kind| move |file| (kind, file);
    let images = image_paths(doc).into_iter().map(of_kind(AssetKind::Image));
    let downloads = download_paths(doc)
        .into_iter()
        .map(of_kind(AssetKind::Download));
    images
        .chain(downloads)
        .filter_map(|(kind, file): (AssetKind, WrittenFile)| {
            let refused = file.path.err()?;
            let is_spelled_right = refused.is_above_source_root() || refused.names_unknown_module();
            if is_spelled_right && is_reachable(&refused) {
                return None;
            }
            let message = format!("{} {refused}", kind.name());
            Some(Diagnostic::at(kind.refused(&refused), message, file.span))
        })
        .collect()
}

/// `path`, from the source root, as a message names it: on one line, and the
/// root itself as `.`.
fn shown_path(path: &Path) -> String {
    let path = path.to_string_lossy();
    match &*path {
        "" => ".".to_string(),
        path => escape_control_characters(path).into_owned(),
    }
}

/// What a document needs its Bazel library to declare: the inverse of
/// [`undeclared_assets`] and [`disabled_diagrams`], answered by the same walks
/// so a generated build file declares exactly what the checks ask for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RequiredDeclarations {
    /// The project files its pictures show, as paths from the source root. One
    /// above it starts with `..` ([`RefusedPath::path`]).
    pub images: BTreeSet<PathBuf>,
    /// The project files its linked `:download:` roles and its `path:` links
    /// name, as paths like those of the images.
    pub downloads: BTreeSet<PathBuf>,
    /// What its plain Markdown links name, as paths like those of the images:
    /// documents, files, or nothing that is there.
    pub links: BTreeSet<PathBuf>,
    /// Whether it draws a diagram, needing `diagrams = True`.
    pub diagrams: bool,
}

/// What `doc` needs its library to declare.
#[must_use]
pub fn required_declarations(doc: &Document) -> RequiredDeclarations {
    RequiredDeclarations {
        images: paths_from_root(image_paths(doc)),
        downloads: paths_from_root(download_paths(doc)),
        links: plain_links(doc),
        diagrams: !disabled_diagrams(doc).is_empty(),
    }
}

/// The paths of `files`, one above the source root starting with `..`.
fn paths_from_root(files: Vec<WrittenFile>) -> BTreeSet<PathBuf> {
    files
        .into_iter()
        .map(|file| file.path.unwrap_or_else(RefusedPath::into_path))
        .collect()
}

/// What the Markdown links of `doc` to a path without a scheme name.
fn plain_links(doc: &Document) -> BTreeSet<PathBuf> {
    let mut paths = BTreeSet::new();
    for_each_inline_list(&doc.nodes, &mut |inlines| {
        for inline in inline_nodes(inlines) {
            if let InlineNode::MarkdownLink(link) = inline
                && let MarkdownTarget::Path(path) = &link.target
            {
                let path = resolve_from_document(&path.path, doc.written_in());
                paths.insert(path.unwrap_or_else(RefusedPath::into_path));
            }
        }
    });
    paths
}

/// A file that a document names, as written and from the source root, and where it
/// does.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct WrittenFile {
    written: String,
    path: Result<PathBuf, RefusedPath>,
    span: Option<Span>,
}

/// The project file each `.. image::`, `.. figure::`, `.. |name| image::` and
/// image in a text of `doc` shows, with where it was written, once per place.
fn image_paths(doc: &Document) -> Vec<WrittenFile> {
    let mut files = WrittenFiles::default();
    for_each_image(doc, &mut |options, fallback| {
        if let Some(path) = options.uri.resolve(doc.written_in()) {
            files.add(options.uri.as_written(), path, options.span.or(fallback));
        }
    });
    files.paths
}

/// The project file each picture in `doc` written with `:loading: embed`
/// shows, once each — the files whose bytes its page inlines, or that one leads
/// above the source root.
///
/// An external URL is skipped: embedding one would mean fetching it, which
/// the parser already reports. The build's `embed_assets` action reads these
/// files; the language server asks which of them it could read.
#[must_use]
pub fn embedded_image_paths(doc: &Document) -> Vec<Result<PathBuf, RefusedPath>> {
    let mut paths = Vec::new();
    for_each_image(doc, &mut |options, _| {
        if options.loading == ImageLoading::Embed
            && let Some(resolved) = options.uri.resolve(doc.written_in())
            && !paths.contains(&resolved)
        {
            paths.push(resolved);
        }
    });
    paths
}

/// Calls `visit` with each `.. image::`, `.. figure::` and `.. |name| image::`
/// in `doc`, however deeply nested, then with each image in a text, and the span
/// standing in for an image written without its own: a substitution
/// definition's.
///
/// An image in a text of reStructuredText is a copy of the definition of the
/// substitution that names it, its position included, so it is no other one.
/// In Markdown (`![alt](uri)`) that is the only place it stands in.
fn for_each_image(doc: &Document, visit: &mut dyn FnMut(&ImageOptions, Option<Span>)) {
    walk_nodes(&doc.nodes, &mut |node| match node {
        Node::Directive {
            directive: Directive::Image(options),
            ..
        } => visit(options, None),
        Node::Directive {
            directive: Directive::Figure(figure),
            ..
        } => visit(&figure.image, None),
        // A `.. |name| image::` definition names a real image too, subject to
        // the same `images` attribute requirement, used or not.
        Node::Directive {
            directive: Directive::SubstitutionDefinition(definition),
            ..
        } => {
            if let SubstitutionKind::Image(options) = &definition.kind {
                visit(options, definition.span);
            }
        }
        _ => {}
    });
    for_each_inline_list(&doc.nodes, &mut |inlines| {
        for inline in inline_nodes(inlines) {
            if let InlineNode::InlineImage(options) = inline {
                visit(options, None);
            }
        }
    });
}

/// The project file each linked `:download:` and each `path:` link in `doc`
/// names, with where it was written, once per place.
///
/// A Markdown link to a path without that scheme is not here: whether it means
/// a file, only the index knows, and there it is a broken link when none is
/// declared.
fn download_paths(doc: &Document) -> Vec<WrittenFile> {
    let mut files = WrittenFiles::default();
    let mut record = |inlines: &Vec<InlineNode>| {
        for inline in inline_nodes(inlines) {
            if let Some((path, span)) = named_download(inline) {
                files.add(path, resolve_from_document(path, doc.written_in()), span);
            }
        }
    };
    for_each_inline_list(&doc.nodes, &mut record);
    // A `replace::` definition is no inline list of the document's, but its
    // roles are written there: reported even when unused, as an image
    // definition is.
    walk_nodes(&doc.nodes, &mut |node| {
        if let Node::Directive {
            directive: Directive::SubstitutionDefinition(definition),
            ..
        } = node
            && let SubstitutionKind::Replace(inlines) = &definition.kind
        {
            record(inlines);
        }
    });
    files.paths
}

/// The project file that `inline` links for download, as it is written, and
/// where that was.
fn named_download(inline: &InlineNode) -> Option<(&str, Option<Span>)> {
    match inline {
        InlineNode::DownloadReference {
            target: AssetUri::Document(path),
            link: true,
            span,
            ..
        } => Some((path, *span)),
        InlineNode::MarkdownLink(link) => match &link.target {
            MarkdownTarget::File(path) => Some((path, link.span)),
            _ => None,
        },
        _ => None,
    }
}

/// Files a document names, in the order in which it does, each once per place.
#[derive(Debug, Default)]
struct WrittenFiles {
    paths: Vec<WrittenFile>,
    seen: BTreeSet<WrittenFile>,
}

impl WrittenFiles {
    /// Adds `path`, `written` at `span`, unless it was added from there before.
    fn add(&mut self, written: &str, path: Result<PathBuf, RefusedPath>, span: Option<Span>) {
        let written = written.to_string();
        let entry = WrittenFile {
            written,
            path,
            span,
        };
        if self.seen.insert(entry.clone()) {
            self.paths.push(entry);
        }
    }
}

/// One error per diagram in `doc`, however deeply nested — what a library
/// without `diagrams = True` fails on, since nothing would compile the
/// picture its page names.
#[must_use]
pub fn disabled_diagrams(doc: &Document) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    walk_nodes(&doc.nodes, &mut |node| {
        let (directive, code, span) = match node {
            Node::Directive {
                directive: Directive::Uml(uml),
                ..
            } => (
                uml.source.as_str(),
                DiagnosticCode::UmlDiagramsDisabled,
                uml.span,
            ),
            // A flowchart draws no less of a picture for having generated it,
            // so it needs the same opt-in — under its own code, because a code
            // names the construct.
            Node::Directive {
                directive: Directive::EntityFlow(flow),
                ..
            } => (
                flow.source.as_str(),
                DiagnosticCode::EntityFlowDiagramsDisabled,
                flow.span,
            ),
            // A sequence diagram is generated like a flowchart, and needs the
            // opt-in for the flowchart's reason.
            Node::Directive {
                directive: Directive::EntitySequence(sequence),
                ..
            } => (
                sequence.source.as_str(),
                DiagnosticCode::EntitySequenceDiagramsDisabled,
                sequence.span,
            ),
            _ => return,
        };
        found.push(Diagnostic::at(
            code,
            format!(
                "{directive}: this library does not compile diagrams; set `diagrams = True` on \
                 its rinx_library to enable them"
            ),
            span,
        ));
    });
    found
}

#[cfg(test)]
mod check_tests;
#[cfg(test)]
mod download_tests;
#[cfg(test)]
mod image_tests;
#[cfg(test)]
mod test_support;
