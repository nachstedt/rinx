//! Where the preview's page finds the files it shows: under the address the
//! client serves the file system at, within its workspace folders, and
//! embedded as a `data:` address when the client serves no folder holding
//! one — an image beyond the opened folder, or one a Bazel build generated
//! under its execution root. For a client serving no files, the images a
//! document embeds itself are read here too.

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rinx_ast::{AboveSourceRoot, Document};
use rinx_renderer::{EmbeddedAssets, ImageLocator, image_data_uri, image_media_type};

use crate::project::{BundledFiles, SourceLimit};
use crate::uri::file_uri;

/// Where a client serves the file system: under the address
/// [`PreviewParams::resource_root`](super::PreviewParams::resource_root) names, and only within its workspace
/// folders — a VS Code webview's `localResourceRoots`.
#[derive(Debug, Clone, Copy)]
pub struct ResourceRoot<'a> {
    address: &'a str,
    folders: &'a [PathBuf],
}

impl<'a> ResourceRoot<'a> {
    /// The files within `folders`, served under `address`.
    #[must_use]
    pub fn new(address: &'a str, folders: &'a [PathBuf]) -> Self {
        Self { address, folders }
    }

    /// The address of the file at `path` — its path encoded as in a `file:`
    /// URI — or `None` for a file under no folder, or one no URI spells.
    fn href(&self, path: &Path) -> Option<String> {
        if !self.folders.iter().any(|folder| path.starts_with(folder)) {
            return None;
        }
        let uri = file_uri(path)?;
        Some(format!(
            "{}{}",
            self.address.trim_end_matches('/'),
            uri.path()
        ))
    }

    /// The address of the file at `path`, as [`Self::href`] gives it, naming
    /// when `file_modified` says the file was last modified.
    pub(crate) fn versioned_href(
        &self,
        path: &Path,
        file_modified: &dyn Fn(&Path) -> io::Result<SystemTime>,
    ) -> Option<String> {
        self.href(path)
            .map(|href| versioned(href, file_modified(path)))
    }
}

/// The files of the images a project's pages show.
#[derive(Clone, Copy)]
pub(crate) struct ImageFiles<'a> {
    pub(crate) source_root: &'a Path,
    /// Above which directory a build has no files.
    pub(crate) limit: &'a SourceLimit,
    /// The images the site bundles, and where each one the build generates
    /// lies, when the build declares them.
    pub(crate) bundled: Option<&'a BundledFiles>,
    /// Reads the bytes of an image to embed.
    pub(crate) read: &'a dyn Fn(&Path) -> io::Result<Vec<u8>>,
}

impl ImageFiles<'_> {
    /// The file of the image at `resolved`, a path from the source root:
    /// where the build generated it, else where it lies under the source root or
    /// above it — `None` above the limit, where no build has files.
    fn file_of(&self, resolved: &Path) -> Option<PathBuf> {
        self.bundled
            .and_then(|bundled| bundled.locations.get(resolved))
            .cloned()
            .or_else(|| self.limit.file_at(resolved, self.source_root))
    }

    /// The image `file` as a `data:` address, as the build embeds one —
    /// `None` for a file it cannot read or of no type an image is embedded
    /// as.
    fn embedded(&self, file: &Path) -> Option<String> {
        image_media_type(file)?;
        let bytes = (self.read)(file).ok()?;
        image_data_uri(file, &bytes)
    }

    /// The bytes of each image `document` shows with `:loading: embed`, as
    /// the build's embed action inlines them: of those the site bundles, or
    /// of any when no build declares them. One that cannot be embedded is
    /// left out, so the page links it.
    pub(crate) fn embedded_assets(&self, document: &Document) -> EmbeddedAssets {
        let mut assets = EmbeddedAssets::new();
        for path in rinx_analyzer::embedded_image_paths(document) {
            let path = path.unwrap_or_else(AboveSourceRoot::into_path);
            let available = self
                .bundled
                .is_none_or(|bundled| bundled.images.contains(&path));
            if available
                && let Some(file) = self.file_of(&path)
                && let Some(data_uri) = self.embedded(&file)
            {
                assets.insert(&path, data_uri);
            }
        }
        assets
    }
}

/// Locates a page's images where they lie on the disk: linked as the client
/// serves them, else embedded from their bytes.
pub(crate) struct SourceImages<'a> {
    pub(crate) resources: ResourceRoot<'a>,
    pub(crate) files: ImageFiles<'a>,
    /// Reads when an image the client serves was last modified.
    pub(crate) file_modified: &'a dyn Fn(&Path) -> io::Result<SystemTime>,
}

/// `href` with a query naming when its file was `modified`, so the client
/// loads a changed file anew rather than showing the copy it cached — as VS
/// Code's Markdown preview versions each local resource. Unknown, or before
/// the epoch, the address is kept as it is.
fn versioned(href: String, modified: io::Result<SystemTime>) -> String {
    let since_epoch = modified
        .ok()
        .and_then(|modified| modified.duration_since(SystemTime::UNIX_EPOCH).ok());
    match since_epoch {
        Some(since_epoch) => format!("{href}?v={}", since_epoch.as_nanos()),
        None => href,
    }
}

impl ImageLocator for SourceImages<'_> {
    fn image_href(&self, resolved: &Path) -> Option<String> {
        let file = self.files.file_of(resolved)?;
        self.resources
            .versioned_href(&file, self.file_modified)
            .or_else(|| self.files.embedded(&file))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::time::Duration;

    use super::*;

    #[test]
    fn test_resource_root_serves_a_file_under_a_folder() {
        // Given
        let folders = [PathBuf::from("/work")];
        let resources = ResourceRoot::new("https://webview/", &folders);

        // When
        let href = resources.href(Path::new("/work/a b.png"));

        // Then
        assert_eq!(href.as_deref(), Some("https://webview/work/a%20b.png"));
    }

    #[test]
    fn test_resource_root_versions_a_served_file_only() {
        // Given
        let folders = [PathBuf::from("/work")];
        let resources = ResourceRoot::new("https://webview/", &folders);
        let modified = |_: &Path| Ok(SystemTime::UNIX_EPOCH + Duration::from_nanos(42));

        // When
        let served = resources.versioned_href(Path::new("/work/site.css"), &modified);
        let outside = resources.versioned_href(Path::new("/cache/site.css"), &modified);

        // Then
        assert_eq!(
            served.as_deref(),
            Some("https://webview/work/site.css?v=42")
        );
        assert_eq!(outside, None);
    }

    #[test]
    fn test_resource_root_serves_no_file_outside_every_folder() {
        // Given — a sibling whose name merely starts like the folder's
        let folders = [PathBuf::from("/work")];
        let resources = ResourceRoot::new("https://webview/", &folders);

        // When
        let href = resources.href(Path::new("/workshop/logo.png"));

        // Then
        assert_eq!(href, None);
    }

    /// A reader serving the one image `file` holding `bytes`.
    fn one_image(
        file: &'static str,
        bytes: &'static [u8],
    ) -> impl Fn(&Path) -> io::Result<Vec<u8>> {
        move |path: &Path| {
            if path == Path::new(file) {
                Ok(bytes.to_vec())
            } else {
                Err(io::Error::new(io::ErrorKind::NotFound, "not found"))
            }
        }
    }

    /// A file system on which no image's modification time can be read.
    fn no_modified(_: &Path) -> io::Result<SystemTime> {
        Err(io::Error::new(io::ErrorKind::NotFound, "not found"))
    }

    /// The image files of a source root `/work/docs`, bundled as `bundled`
    /// says and read with `read`.
    fn files_of<'a>(
        bundled: Option<&'a BundledFiles>,
        read: &'a dyn Fn(&Path) -> io::Result<Vec<u8>>,
    ) -> ImageFiles<'a> {
        ImageFiles {
            source_root: Path::new("/work/docs"),
            limit: &SourceLimit::SourceRoot,
            bundled,
            read,
        }
    }

    /// The images of a source root `/work/docs`, served within `folders` and
    /// read with `read`, no modification time known.
    fn images_of<'a>(
        folders: &'a [PathBuf],
        read: &'a dyn Fn(&Path) -> io::Result<Vec<u8>>,
    ) -> SourceImages<'a> {
        SourceImages {
            resources: ResourceRoot::new("https://webview", folders),
            files: files_of(None, read),
            file_modified: &no_modified,
        }
    }

    #[test]
    fn test_image_files_find_an_image_under_the_source_root() {
        // Given
        let read = one_image("/work/docs/logo.png", b"PNG");
        let files = files_of(None, &read);

        // When
        let file = files.file_of(Path::new("img/logo.png"));

        // Then
        assert_eq!(file, Some(PathBuf::from("/work/docs/img/logo.png")));
    }

    #[test]
    fn test_image_files_find_an_image_above_the_source_root_within_the_workspace() {
        // Given
        let read = one_image("/work/docs/logo.png", b"PNG");
        let alone = files_of(None, &read);
        let workspace = SourceLimit::Directory(PathBuf::from("/work"));
        let in_workspace = ImageFiles {
            limit: &workspace,
            ..files_of(None, &read)
        };

        // When / Then
        for (files, path, expected) in [
            (&alone, "../logo.png", None),
            (&in_workspace, "../logo.png", Some("/work/logo.png")),
            (&in_workspace, "../../logo.png", None),
        ] {
            let file = files.file_of(Path::new(path));
            assert_eq!(file, expected.map(PathBuf::from), "{path}");
        }
    }

    #[test]
    fn test_image_files_find_a_generated_image_where_the_build_wrote_it() {
        // Given
        let read = one_image("/work/docs/logo.png", b"PNG");
        let bundled = BundledFiles {
            locations: BTreeMap::from([(
                PathBuf::from("img/chart.svg"),
                PathBuf::from("/exec/bazel-out/k8/bin/img/chart.svg"),
            )]),
            ..BundledFiles::default()
        };
        let files = files_of(Some(&bundled), &read);

        // When
        let file = files.file_of(Path::new("img/chart.svg"));

        // Then
        assert_eq!(
            file,
            Some(PathBuf::from("/exec/bazel-out/k8/bin/img/chart.svg"))
        );
    }

    #[test]
    fn test_image_files_embed_a_file_they_can_read() {
        // Given
        let read = one_image("/work/docs/logo.png", b"PNG");
        let files = files_of(None, &read);

        // When
        let embedded = files.embedded(Path::new("/work/docs/logo.png"));

        // Then — `PNG` is `UE5H` in base64
        assert_eq!(embedded.as_deref(), Some("data:image/png;base64,UE5H"));
    }

    #[test]
    fn test_image_files_embed_no_file_they_cannot_read() {
        // Given
        let read = one_image("/work/docs/logo.png", b"PNG");
        let files = files_of(None, &read);

        // When
        let embedded = files.embedded(Path::new("/work/docs/other.png"));

        // Then
        assert_eq!(embedded, None);
    }

    #[test]
    fn test_image_files_embed_no_file_of_an_unknown_type() {
        // Given — readable, but no browser is told what it is
        let read = one_image("/work/docs/logo.tiff", b"TIFF");
        let files = files_of(None, &read);

        // When
        let embedded = files.embedded(Path::new("/work/docs/logo.tiff"));

        // Then
        assert_eq!(embedded, None);
    }

    /// A document at the source root embedding `logo.png` and `gone.png`, and
    /// linking `linked.png`.
    fn embedding_document() -> Document {
        let text = ".. image:: logo.png\n   :loading: embed\n\n\
                    .. image:: gone.png\n   :loading: embed\n\n\
                    .. image:: linked.png\n";
        rinx_parser::parse("index.rst", text, &rinx_parser::ParseCtx::default()).document
    }

    #[test]
    fn test_image_files_embed_the_readable_images_a_document_embeds() {
        // Given — no build declares which images there are
        let read = one_image("/work/docs/logo.png", b"PNG");
        let files = files_of(None, &read);

        // When
        let assets = files.embedded_assets(&embedding_document());

        // Then
        assert_eq!(assets.len(), 1);
        assert_eq!(
            assets.get(Path::new("logo.png")),
            Some("data:image/png;base64,UE5H")
        );
    }

    #[test]
    fn test_image_files_embed_only_the_images_the_site_bundles() {
        // Given — `logo.png` lies on the disk, but no library declares it
        let read = one_image("/work/docs/logo.png", b"PNG");
        let bundled = BundledFiles {
            images: BTreeSet::from([PathBuf::from("gone.png")]),
            ..BundledFiles::default()
        };
        let files = files_of(Some(&bundled), &read);

        // When
        let assets = files.embedded_assets(&embedding_document());

        // Then
        assert!(assets.is_empty(), "{assets:?}");
    }

    #[test]
    fn test_source_images_embed_an_image_outside_every_folder() {
        // Given
        let folders = [PathBuf::from("/work/docs/guide")];
        let read = one_image("/work/docs/logo.png", b"PNG");
        let images = images_of(&folders, &read);

        // When
        let href = images.image_href(Path::new("logo.png"));

        // Then
        assert_eq!(href.as_deref(), Some("data:image/png;base64,UE5H"));
    }

    #[test]
    fn test_source_images_locate_an_image_under_the_source_root() {
        // Given
        let folders = [PathBuf::from("/work")];
        let read = one_image("/work/docs/logo.png", b"PNG");
        let images = images_of(&folders, &read);

        // When
        let href = images.image_href(Path::new("img/logo.png"));

        // Then
        assert_eq!(
            href.as_deref(),
            Some("https://webview/work/docs/img/logo.png")
        );
    }

    #[test]
    fn test_source_images_version_a_served_image_by_its_modification_time() {
        // Given — an image last modified 1.5 seconds after the epoch
        let folders = [PathBuf::from("/work")];
        let read = one_image("/work/docs/logo.png", b"PNG");
        let modified = |_: &Path| Ok(SystemTime::UNIX_EPOCH + Duration::from_millis(1500));
        let images = SourceImages {
            file_modified: &modified,
            ..images_of(&folders, &read)
        };

        // When
        let href = images.image_href(Path::new("logo.png"));

        // Then — a changed file is a new address, which no cache holds
        assert_eq!(
            href.as_deref(),
            Some("https://webview/work/docs/logo.png?v=1500000000")
        );
    }

    #[test]
    fn test_versioned_appends_the_nanoseconds_since_the_epoch() {
        // Given
        let modified = SystemTime::UNIX_EPOCH + Duration::from_nanos(42);

        // When
        let href = versioned("https://webview/a.png".to_string(), Ok(modified));

        // Then
        assert_eq!(href, "https://webview/a.png?v=42");
    }

    #[test]
    fn test_versioned_keeps_the_address_without_a_modification_time() {
        // Given
        let unknown = no_modified(Path::new("/work/a.png"));

        // When
        let href = versioned("https://webview/a.png".to_string(), unknown);

        // Then
        assert_eq!(href, "https://webview/a.png");
    }

    #[test]
    fn test_versioned_keeps_the_address_of_a_file_modified_before_the_epoch() {
        // Given
        let modified = SystemTime::UNIX_EPOCH - Duration::from_secs(1);

        // When
        let href = versioned("https://webview/a.png".to_string(), Ok(modified));

        // Then
        assert_eq!(href, "https://webview/a.png");
    }
}
