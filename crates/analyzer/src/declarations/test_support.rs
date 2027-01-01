//! What the tests of [`super`] share.

use super::*;
use rinx_ast::{AssetUri, Position};

/// A site bundling exactly the images and downloads listed.
pub(super) struct Bundled {
    pub(super) images: Vec<&'static str>,
    pub(super) downloads: Vec<&'static str>,
}

impl DeclaredFiles for Bundled {
    fn has_image(&self, path: &Path) -> bool {
        self.images.iter().any(|image| Path::new(image) == path)
    }
    fn has_download(&self, path: &Path) -> bool {
        self.downloads.iter().any(|file| Path::new(file) == path)
    }
    fn has_module(&self, module: &str) -> bool {
        module == "extdocs"
    }
}

/// A site bundling nothing.
pub(super) fn nothing_bundled() -> Bundled {
    Bundled {
        images: Vec::new(),
        downloads: Vec::new(),
    }
}

/// Where each of `files` is from the source root, and where it was written.
pub(super) fn placed(files: Vec<WrittenFile>) -> Vec<(Result<PathBuf, RefusedPath>, Option<Span>)> {
    let placed = files.into_iter().map(|file| (file.path, file.span));
    placed.collect()
}

pub(super) fn span_on(line: u32) -> Span {
    Span::new(Position::new(line, 1), Position::new(line, 20))
}

/// An image of `uri` written on `line`.
pub(super) fn image(uri: &str, line: u32) -> ImageOptions {
    ImageOptions {
        span: Some(span_on(line)),
        ..ImageOptions::new(AssetUri::new(uri))
    }
}

/// A linked `:download:` of `target`, written on `line`.
pub(super) fn download(target: &str, line: u32) -> InlineNode {
    InlineNode::DownloadReference {
        display: None,
        target: AssetUri::new(target),
        link: true,
        span: Some(span_on(line)),
    }
}

pub(super) fn document(path: &str, nodes: Vec<Node>) -> Document {
    Document::new(path.to_string(), nodes)
}

pub(super) fn codes(found: &[Diagnostic]) -> Vec<DiagnosticCode> {
    found.iter().map(|diagnostic| diagnostic.code).collect()
}

pub(super) fn lines(found: &[Diagnostic]) -> Vec<u32> {
    found
        .iter()
        .map(|diagnostic| diagnostic.span.expect("a position").start.line)
        .collect()
}
