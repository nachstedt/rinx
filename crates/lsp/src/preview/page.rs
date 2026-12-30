//! One document's finished page, as the build would write it, rendered
//! against the project's current index.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use lsp_types::TextDocumentIdentifier;
use rinx_analyzer::{DocumentAnalysis, IndexSettings, build_project_index_from_analyses};
use rinx_ast::{Document, SourceMap};
use rinx_entity::EntitySchema;
use rinx_index::ProjectIndex;
use rinx_renderer::config::SiteConfig;
use rinx_renderer::{DiagramPictures, EmbeddedAssets, ImageLocator, PageAssets};
use serde::{Deserialize, Serialize};

use super::resources::{ImageFiles, ResourceRoot, SourceImages};
use crate::project::{BundledFiles, DEFAULT_ROOT_DOC, PageFile, Presentation};

/// The request rendering a document's page.
pub const PREVIEW_METHOD: &str = "rinx/preview";

/// What a `rinx/preview` request asks for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewParams {
    /// The open document whose page is wanted.
    pub text_document: TextDocumentIdentifier,
    /// The address the client serves the file system's root under, such as
    /// a VS Code webview's `asWebviewUri(file:///)`; a file's address is this
    /// followed by its path. Without one, the stylesheet is embedded, as is
    /// each `:loading: embed` image.
    #[serde(default)]
    pub resource_root: Option<String>,
    /// Whether each block names the 0-based line it was written on, as
    /// `data-source-line`, for the client to scroll the page and the editor
    /// together. Without it the page is the build's own.
    #[serde(default)]
    pub source_lines: bool,
}

/// The answer to a `rinx/preview` request.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct PreviewResult {
    /// The page, a complete HTML document.
    pub html: String,
}

/// The build's default page template, which a `rinx_site` naming none uses.
const BUILTIN_TEMPLATE: &str = include_str!("../../theme/default.html");

/// The build's default stylesheet.
const BUILTIN_STYLESHEET: &str = include_str!("../../theme/default.css");

/// How a project's pages are rendered.
pub struct PreviewSettings<'a> {
    pub config: &'a SiteConfig,
    pub schema: &'a EntitySchema,
    pub presentation: &'a Presentation,
    /// The images the site bundles, when the build declares them.
    pub bundled: Option<&'a BundledFiles>,
    /// The directory the documents' names, and an image's path, are taken
    /// from.
    pub source_root: &'a Path,
    /// The files above `source_root` that the document names, by where they
    /// would be under it ([`ProjectModel::files_above_root`]).
    ///
    /// [`ProjectModel::files_above_root`]: crate::project::ProjectModel::files_above_root
    pub above_root: &'a BTreeMap<PathBuf, PathBuf>,
    /// Where the client serves files, when it does.
    pub resources: Option<ResourceRoot<'a>>,
    /// Reads the bytes of an image to embed: one the client does not serve,
    /// or, when it serves none, one the document embeds.
    pub read_image: &'a dyn Fn(&Path) -> io::Result<Vec<u8>>,
    /// Reads when an image or stylesheet the client serves was last
    /// modified, to version its address.
    pub file_modified: &'a dyn Fn(&Path) -> io::Result<SystemTime>,
    /// Where the document's blocks were written, when the page is to name
    /// each one's line.
    pub source_lines: Option<&'a SourceMap>,
}

/// Why a page could not be rendered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewError {
    /// A file of the project's [`Presentation`] could not be read.
    Unreadable { path: PathBuf, error: String },
    /// The page template could not be parsed or rendered.
    Template(String),
}

impl std::fmt::Display for PreviewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreadable { path, error } => {
                write!(f, "cannot read `{}`: {error}", path.display())
            }
            Self::Template(error) => write!(f, "cannot render the page template: {error}"),
        }
    }
}

/// Why the server rendered no page for a `rinx/preview` request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewRefusal {
    /// The document is not open, so the server holds no text of it.
    NotOpen,
    /// The document is Markdown that no project holds, such as a README.
    NoProject,
    /// Rendering failed.
    Failed(PreviewError),
}

impl std::fmt::Display for PreviewRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotOpen => f.write_str("the document is not open"),
            Self::NoProject => f.write_str(
                "no project that rinx reads holds this Markdown file: \
                 neither a Sphinx project whose conf.py declares myst_parser nor a rinx_site",
            ),
            Self::Failed(error) => error.fmt(f),
        }
    }
}

/// The page of `document` against `index`, as `settings` say, reading each
/// file of the presentation with `read`.
///
/// # Errors
///
/// A [`PreviewError`] when a file cannot be read or the template fails.
pub fn render_preview(
    document: &Document,
    index: &ProjectIndex,
    settings: &PreviewSettings<'_>,
    read: &dyn Fn(&Path) -> io::Result<String>,
) -> Result<String, PreviewError> {
    let read_file = |path: &Path| {
        read(path).map_err(|error| PreviewError::Unreadable {
            path: path.to_path_buf(),
            error: error.to_string(),
        })
    };
    let template = match &settings.presentation.template {
        PageFile::Builtin => BUILTIN_TEMPLATE.to_string(),
        PageFile::File(path) => read_file(path)?,
    };
    let entity_templates = rinx_renderer::load_entity_templates(
        settings
            .presentation
            .entity_templates
            .iter()
            .map(PathBuf::as_path),
        read,
    )
    .map_err(|(path, error)| PreviewError::Unreadable {
        path,
        error: error.to_string(),
    })?;
    let files = ImageFiles {
        source_root: settings.source_root,
        above_root: settings.above_root,
        bundled: settings.bundled,
        read: settings.read_image,
    };
    // Served, an image is linked where it lies, `:loading: embed` included,
    // or embedded from its own bytes when the client serves no folder of it.
    // Otherwise only the images the build embeds are.
    let embedded = match settings.resources {
        Some(_) => EmbeddedAssets::new(),
        None => files.embedded_assets(document),
    };
    let images = settings.resources.map(|resources| SourceImages {
        resources,
        files,
        file_modified: settings.file_modified,
    });
    let mut output = rinx_renderer::render_with_page_assets(
        document,
        index,
        &document.path,
        settings.config,
        PageAssets {
            embedded: &embedded,
            images: images.as_ref().map(|images| images as &dyn ImageLocator),
            // A webview given a resource root draws each diagram itself; a
            // page without one is the build's own.
            diagrams: if images.is_some() {
                DiagramPictures::Source
            } else {
                DiagramPictures::Compiled
            },
            source_lines: settings.source_lines,
        },
        settings.schema,
        &entity_templates,
    );
    // Nothing serves `tabs.js` to a preview, whose tabs switch one by one.
    output.synced_tab_sets = 0;
    let css_path = stylesheet_href(
        &settings.presentation.stylesheet,
        settings.resources,
        settings.file_modified,
        &read_file,
    )?;
    rinx_renderer::render_document_page(
        &output,
        document,
        index,
        &document.path,
        settings.config,
        &template,
        &css_path,
    )
    .map_err(|error| PreviewError::Template(format!("{error:#}")))
}

/// The page of `document` as the only document of a project with the
/// build's defaults — for a document in no project. Its file lies outside
/// every workspace folder, so no client serves its images, and none is read.
///
/// # Errors
///
/// A [`PreviewError`] when the template fails.
pub fn render_preview_alone(
    document: &Document,
    source_lines: Option<&SourceMap>,
    read: &dyn Fn(&Path) -> io::Result<String>,
) -> Result<String, PreviewError> {
    let analyses = BTreeMap::from([(document.path.clone(), DocumentAnalysis::of(document, None))]);
    let schema = EntitySchema::empty();
    let index = build_project_index_from_analyses(
        &analyses,
        &IndexSettings::new(DEFAULT_ROOT_DOC),
        &schema,
    )
    .index;
    let settings = PreviewSettings {
        config: &SiteConfig::default(),
        schema: &schema,
        presentation: &Presentation::default(),
        bundled: None,
        source_root: Path::new(""),
        above_root: &BTreeMap::new(),
        resources: None,
        read_image: &no_image,
        file_modified: &no_modification_time,
        source_lines,
    };
    render_preview(document, &index, &settings, read)
}

/// Reads no image: a page no client serves files to links every one.
fn no_image(path: &Path) -> io::Result<Vec<u8>> {
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!(
            "`{}` is not read for a page served no files",
            path.display()
        ),
    ))
}

/// Knows no file's modification time: a page no client serves files to
/// versions no address.
fn no_modification_time(path: &Path) -> io::Result<SystemTime> {
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!(
            "`{}` is not versioned for a page served no files",
            path.display()
        ),
    ))
}

/// Where the page finds `stylesheet`: under `resources` when it is a file
/// the client serves, versioned by when it was `file_modified`, else embedded
/// as a `data:` address, which changes with the text itself.
fn stylesheet_href(
    stylesheet: &PageFile,
    resources: Option<ResourceRoot<'_>>,
    file_modified: &dyn Fn(&Path) -> io::Result<SystemTime>,
    read_file: &dyn Fn(&Path) -> Result<String, PreviewError>,
) -> Result<String, PreviewError> {
    let text = match stylesheet {
        PageFile::File(path) => {
            if let Some(href) =
                resources.and_then(|resources| resources.versioned_href(path, file_modified))
            {
                return Ok(href);
            }
            read_file(path)?
        }
        PageFile::Builtin => BUILTIN_STYLESHEET.to_string(),
    };
    Ok(format!("data:text/css;base64,{}", BASE64.encode(text)))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::time::Duration;

    use super::*;

    const DOCUMENT: &str = "Guide\n=====\n\nSee :doc:`setup`.\n";
    const SETUP: &str = "Setting up\n==========\n";

    /// The index the documents `(path, text)` fold into.
    fn index_of(documents: &[(&str, &str)]) -> ProjectIndex {
        let analyses = documents
            .iter()
            .map(|(path, text)| {
                let document =
                    rinx_parser::parse(path, text, &rinx_parser::ParseCtx::default()).document;
                ((*path).to_string(), DocumentAnalysis::of(&document, None))
            })
            .collect();
        build_project_index_from_analyses(
            &analyses,
            &IndexSettings::new("index"),
            &EntitySchema::empty(),
        )
        .index
    }

    /// A reader serving `files` (path, text), and nothing else.
    fn disk(files: &[(&str, &str)]) -> impl Fn(&Path) -> io::Result<String> + use<> {
        let files: Vec<(PathBuf, String)> = files
            .iter()
            .map(|(path, text)| (PathBuf::from(path), (*text).to_string()))
            .collect();
        move |path: &Path| {
            files
                .iter()
                .find(|(file, _)| file == path)
                .map(|(_, text)| text.clone())
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "not found"))
        }
    }

    /// The page of `index.rst` holding `DOCUMENT` beside `setup.rst`,
    /// presented as `presentation` and reading `files`.
    fn preview(
        presentation: &Presentation,
        resource_root: Option<&str>,
        files: &[(&str, &str)],
    ) -> Result<String, PreviewError> {
        preview_of("index.rst", DOCUMENT, presentation, resource_root, files)
    }

    /// The page of the document `path` holding `text`, beside `setup.rst`,
    /// in a project whose source root is the workspace folder `/work`.
    fn preview_of(
        path: &str,
        text: &str,
        presentation: &Presentation,
        resource_root: Option<&str>,
        files: &[(&str, &str)],
    ) -> Result<String, PreviewError> {
        let document = rinx_parser::parse(path, text, &rinx_parser::ParseCtx::default()).document;
        let index = index_of(&[(path, text), ("setup.rst", SETUP)]);
        let folders = [PathBuf::from("/work")];
        let settings = PreviewSettings {
            config: &SiteConfig::default(),
            schema: &EntitySchema::empty(),
            presentation,
            bundled: None,
            source_root: Path::new("/work"),
            above_root: &BTreeMap::new(),
            resources: resource_root.map(|address| ResourceRoot::new(address, &folders)),
            read_image: &image_disk(&[]),
            file_modified: &no_modification_time,
            source_lines: None,
        };
        render_preview(&document, &index, &settings, &disk(files))
    }

    /// A reader serving the images `files` (path, bytes), and nothing else.
    fn image_disk(files: &[(&str, &[u8])]) -> impl Fn(&Path) -> io::Result<Vec<u8>> + use<> {
        let files: Vec<(PathBuf, Vec<u8>)> = files
            .iter()
            .map(|(path, bytes)| (PathBuf::from(path), bytes.to_vec()))
            .collect();
        move |path: &Path| {
            files
                .iter()
                .find(|(file, _)| file == path)
                .map(|(_, bytes)| bytes.clone())
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "not found"))
        }
    }

    /// The page of `index.rst` holding `text`, in a project whose source
    /// root is `/work` and which bundles `bundled`, served to a client
    /// serving `folders` and reading the images `images`.
    fn served_preview(
        text: &str,
        folders: &[PathBuf],
        bundled: Option<&BundledFiles>,
        images: &[(&str, &[u8])],
    ) -> String {
        let document =
            rinx_parser::parse("index.rst", text, &rinx_parser::ParseCtx::default()).document;
        let index = index_of(&[("index.rst", text)]);
        let settings = PreviewSettings {
            config: &SiteConfig::default(),
            schema: &EntitySchema::empty(),
            presentation: &Presentation::default(),
            bundled,
            source_root: Path::new("/work"),
            above_root: &BTreeMap::new(),
            resources: Some(ResourceRoot::new("https://webview/", folders)),
            read_image: &image_disk(images),
            file_modified: &no_modification_time,
            source_lines: None,
        };
        render_preview(&document, &index, &settings, &disk(&[])).unwrap()
    }

    /// The page of `index.rst` holding `text`, in a project whose source
    /// root is `/work` and which bundles `bundled`, for a client serving no
    /// files, reading the images `images`.
    fn unserved_preview(
        text: &str,
        bundled: Option<&BundledFiles>,
        images: &[(&str, &[u8])],
    ) -> String {
        let document =
            rinx_parser::parse("index.rst", text, &rinx_parser::ParseCtx::default()).document;
        let index = index_of(&[("index.rst", text)]);
        let settings = PreviewSettings {
            config: &SiteConfig::default(),
            schema: &EntitySchema::empty(),
            presentation: &Presentation::default(),
            bundled,
            source_root: Path::new("/work"),
            above_root: &BTreeMap::new(),
            resources: None,
            read_image: &image_disk(images),
            file_modified: &no_modification_time,
            source_lines: None,
        };
        render_preview(&document, &index, &settings, &disk(&[])).unwrap()
    }

    #[test]
    fn test_no_image_reads_nothing() {
        // Given
        let path = Path::new("/work/logo.png");

        // When
        let read = no_image(path);

        // Then
        assert_eq!(read.unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn test_no_modification_time_knows_none() {
        // Given
        let path = Path::new("/work/logo.png");

        // When
        let modified = no_modification_time(path);

        // Then
        assert_eq!(modified.unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn test_render_preview_names_each_blocks_line_given_the_source_map() {
        // Given
        let parsed = rinx_parser::parse("index.rst", DOCUMENT, &rinx_parser::ParseCtx::default());
        let index = index_of(&[("index.rst", DOCUMENT), ("setup.rst", SETUP)]);
        let settings = PreviewSettings {
            config: &SiteConfig::default(),
            schema: &EntitySchema::empty(),
            presentation: &Presentation::default(),
            bundled: None,
            source_root: Path::new("/work"),
            above_root: &BTreeMap::new(),
            resources: None,
            read_image: &no_image,
            file_modified: &no_modification_time,
            source_lines: Some(&parsed.source_map),
        };

        // When
        let page = render_preview(&parsed.document, &index, &settings, &disk(&[])).unwrap();

        // Then
        assert!(page.contains("<p data-source-line=\"3\">See"), "{page}");
    }

    #[test]
    fn test_render_preview_names_no_line_without_the_source_map() {
        // When
        let page = preview(&Presentation::default(), None, &[]).unwrap();

        // Then
        assert!(!page.contains("data-source-line"), "{page}");
    }

    #[test]
    fn test_render_preview_draws_the_page_with_another_documents_title() {
        // Given / When
        let page = preview(&Presentation::default(), None, &[]).unwrap();

        // Then — the default template, the page's own title, and the link
        // text the index gives `setup`
        assert!(page.starts_with("<!DOCTYPE html>"), "{page}");
        assert!(page.contains("<title>Guide"), "{page}");
        assert!(page.contains("Setting up</span></a>"), "{page}");
    }

    #[test]
    fn test_render_preview_embeds_the_builtin_stylesheet() {
        // Given / When
        let page = preview(&Presentation::default(), Some("https://webview/"), &[]).unwrap();

        // Then
        let embedded = format!(
            "href=\"data:text/css;base64,{}\"",
            BASE64.encode(BUILTIN_STYLESHEET)
        );
        assert!(page.contains(&embedded));
    }

    #[test]
    fn test_render_preview_uses_the_sites_template() {
        // Given
        let presentation = Presentation {
            template: PageFile::File(PathBuf::from("/work/page.html")),
            ..Presentation::default()
        };
        let template = "<h1>{{ page_title }}</h1>{{ body }}";

        // When
        let page = preview(&presentation, None, &[("/work/page.html", template)]).unwrap();

        // Then
        assert!(page.starts_with("<h1>Guide</h1>"), "{page}");
    }

    #[test]
    fn test_render_preview_links_the_sites_stylesheet_under_the_resource_root() {
        // Given
        let presentation = Presentation {
            template: PageFile::File(PathBuf::from("/work/page.html")),
            stylesheet: PageFile::File(PathBuf::from("/work/my site.css")),
            ..Presentation::default()
        };

        // When
        let page = preview(
            &presentation,
            Some("https://webview/"),
            &[("/work/page.html", "{{ css_path }}")],
        )
        .unwrap();

        // Then
        assert_eq!(page, "https://webview/work/my%20site.css");
    }

    #[test]
    fn test_stylesheet_href_versions_a_served_stylesheet_by_its_modification_time() {
        // Given — a stylesheet last modified 1.5 seconds after the epoch
        let folders = [PathBuf::from("/work")];
        let resources = ResourceRoot::new("https://webview/", &folders);
        let stylesheet = PageFile::File(PathBuf::from("/work/site.css"));
        let modified = |_: &Path| Ok(SystemTime::UNIX_EPOCH + Duration::from_millis(1500));

        // When
        let href = stylesheet_href(&stylesheet, Some(resources), &modified, &|path| {
            panic!("`{}` is linked, not read", path.display())
        });

        // Then — an edited stylesheet is a new address, which no cache holds
        assert_eq!(
            href.as_deref(),
            Ok("https://webview/work/site.css?v=1500000000")
        );
    }

    #[test]
    fn test_render_preview_embeds_the_sites_stylesheet_without_a_resource_root() {
        // Given
        let presentation = Presentation {
            template: PageFile::File(PathBuf::from("/work/page.html")),
            stylesheet: PageFile::File(PathBuf::from("/work/site.css")),
            ..Presentation::default()
        };

        // When
        let page = preview(
            &presentation,
            None,
            &[
                ("/work/page.html", "{{ css_path }}"),
                ("/work/site.css", "p {}"),
            ],
        )
        .unwrap();

        // Then
        assert_eq!(
            page,
            format!("data:text/css;base64,{}", BASE64.encode("p {}"))
        );
    }

    #[test]
    fn test_render_preview_embeds_a_stylesheet_outside_every_folder() {
        // Given — a file the client serves no folder of, as a Bazel site's
        // stylesheet under the execution root is
        let presentation = Presentation {
            template: PageFile::File(PathBuf::from("/work/page.html")),
            stylesheet: PageFile::File(PathBuf::from("/cache/site.css")),
            ..Presentation::default()
        };

        // When
        let page = preview(
            &presentation,
            Some("https://webview/"),
            &[
                ("/work/page.html", "{{ css_path }}"),
                ("/cache/site.css", "p {}"),
            ],
        )
        .unwrap();

        // Then
        assert_eq!(
            page,
            format!("data:text/css;base64,{}", BASE64.encode("p {}"))
        );
    }

    #[test]
    fn test_render_preview_links_an_image_where_it_lies() {
        // Given — a page one directory down, showing a file whose name
        // needs encoding: an escaped space, the one docutils keeps in an
        // image's address
        let text = "Intro\n=====\n\n.. image:: my\\ logo.png\n";

        // When
        let page = preview_of(
            "guide/intro.rst",
            text,
            &Presentation::default(),
            Some("https://webview/"),
            &[],
        )
        .unwrap();

        // Then
        assert!(
            page.contains("src=\"https://webview/work/guide/my%20logo.png\""),
            "{page}"
        );
    }

    #[test]
    fn test_render_preview_links_an_embedded_image_where_it_lies() {
        // Given — the bytes the build would embed are not read for a preview
        let text = "Intro\n=====\n\n.. image:: logo.svg\n   :loading: embed\n";

        // When
        let page = preview_of(
            "index.rst",
            text,
            &Presentation::default(),
            Some("https://webview/"),
            &[],
        )
        .unwrap();

        // Then
        assert!(
            page.contains("src=\"https://webview/work/logo.svg\""),
            "{page}"
        );
    }

    #[test]
    fn test_render_preview_embeds_an_image_outside_every_folder() {
        // Given — only a subfolder of the source root is open in the editor
        let text = "Intro\n=====\n\n.. image:: logo.png\n";
        let folders = [PathBuf::from("/work/guide")];

        // When
        let page = served_preview(text, &folders, None, &[("/work/logo.png", b"PNG")]);

        // Then — `PNG` is `UE5H` in base64
        assert!(
            page.contains("src=\"data:image/png;base64,UE5H\""),
            "{page}"
        );
    }

    #[test]
    fn test_render_preview_embeds_a_generated_image_from_where_the_build_wrote_it() {
        // Given — a Bazel-generated image, found only under the execution root
        let text = "Intro\n=====\n\n.. image:: gen/chart.svg\n";
        let written = "/exec/bazel-out/k8-fastbuild/bin/gen/chart.svg";
        let bundled = BundledFiles {
            locations: BTreeMap::from([(PathBuf::from("gen/chart.svg"), PathBuf::from(written))]),
            ..BundledFiles::default()
        };

        // When
        let page = served_preview(
            text,
            &[PathBuf::from("/work")],
            Some(&bundled),
            &[(written, b"<svg/>")],
        );

        // Then
        assert!(
            page.contains("src=\"data:image/svg+xml;base64,PHN2Zy8+\""),
            "{page}"
        );
    }

    #[test]
    fn test_render_preview_links_into_the_site_an_unreadable_image_outside_every_folder() {
        // Given — no file where the image should be
        let text = "Intro\n=====\n\n.. image:: logo.png\n";

        // When
        let page = served_preview(text, &[PathBuf::from("/elsewhere")], None, &[]);

        // Then — what the build would link, as before
        assert!(page.contains("src=\"_images/logo.png\""), "{page}");
    }

    const DIAGRAM: &str = "Intro\n=====\n\n.. plantuml::\n\n   A -> B\n";

    #[test]
    fn test_render_preview_puts_a_diagrams_text_on_the_page_for_the_webview_to_draw() {
        // Given — the server compiles no diagram, so `_images/` holds none

        // When
        let page = preview_of(
            "index.rst",
            DIAGRAM,
            &Presentation::default(),
            Some("https://webview/"),
            &[],
        )
        .unwrap();

        // Then
        assert!(
            page.contains("<pre class=\"plantuml-source\" data-rinx-plantuml><code>@startuml"),
            "{page}"
        );
        assert!(!page.contains("_images/"), "{page}");
    }

    #[test]
    fn test_render_preview_links_a_diagram_into_the_site_without_a_resource_root() {
        // Given — as the build writes the page, which the parity test compares

        // When
        let page = preview_of("index.rst", DIAGRAM, &Presentation::default(), None, &[]).unwrap();

        // Then
        assert!(page.contains("src=\"_images/"), "{page}");
        assert!(!page.contains("data-rinx-plantuml"), "{page}");
    }

    #[test]
    fn test_render_preview_links_an_image_into_the_site_without_a_resource_root() {
        // Given — as the build writes the page, which the parity test compares
        let text = "Intro\n=====\n\n.. image:: logo.png\n";

        // When
        let page =
            preview_of("guide/intro.rst", text, &Presentation::default(), None, &[]).unwrap();

        // Then
        assert!(page.contains("src=\"../_images/guide/logo.png\""), "{page}");
    }

    const EMBEDDING: &str = "Intro\n=====\n\n.. image:: logo.png\n   :loading: embed\n";

    /// A site bundling the image `logo.png`, generated at `written` if at all.
    fn bundling_logo(written: Option<&str>) -> BundledFiles {
        BundledFiles {
            images: BTreeSet::from([PathBuf::from("logo.png")]),
            locations: written
                .map(|file| (PathBuf::from("logo.png"), PathBuf::from(file)))
                .into_iter()
                .collect(),
            ..BundledFiles::default()
        }
    }

    #[test]
    fn test_render_preview_embeds_a_bundled_images_bytes_without_a_resource_root() {
        // Given — as the build's embed action inlines the file
        let bundled = bundling_logo(None);

        // When
        let page = unserved_preview(EMBEDDING, Some(&bundled), &[("/work/logo.png", b"PNG")]);

        // Then — `PNG` is `UE5H` in base64
        assert!(
            page.contains("src=\"data:image/png;base64,UE5H\""),
            "{page}"
        );
    }

    #[test]
    fn test_render_preview_embeds_a_generated_images_bytes_without_a_resource_root() {
        // Given — the image exists only under the execution root
        let written = "/exec/bazel-out/k8-fastbuild/bin/logo.png";
        let bundled = bundling_logo(Some(written));

        // When
        let page = unserved_preview(EMBEDDING, Some(&bundled), &[(written, b"PNG")]);

        // Then
        assert!(
            page.contains("src=\"data:image/png;base64,UE5H\""),
            "{page}"
        );
    }

    #[test]
    fn test_render_preview_embeds_an_image_on_disk_when_no_build_declares_any() {
        // Given / When — a Sphinx project, whose images lie in its source tree
        let page = unserved_preview(EMBEDDING, None, &[("/work/logo.png", b"PNG")]);

        // Then
        assert!(
            page.contains("src=\"data:image/png;base64,UE5H\""),
            "{page}"
        );
    }

    #[test]
    fn test_render_preview_links_a_bundled_image_it_cannot_read_without_a_resource_root() {
        // Given — a generated image the build has not written yet
        let bundled = bundling_logo(Some("/exec/bazel-out/k8-fastbuild/bin/logo.png"));

        // When
        let page = unserved_preview(EMBEDDING, Some(&bundled), &[]);

        // Then — what the build links when it has no bytes to embed
        assert!(page.contains("src=\"_images/logo.png\""), "{page}");
    }

    #[test]
    fn test_render_preview_links_an_undeclared_image_without_a_resource_root() {
        // Given — a file the build's embed action is not given
        let bundled = BundledFiles::default();

        // When
        let page = unserved_preview(EMBEDDING, Some(&bundled), &[("/work/logo.png", b"PNG")]);

        // Then
        assert!(page.contains("src=\"_images/logo.png\""), "{page}");
    }

    #[test]
    fn test_render_preview_alone_draws_a_document_with_the_defaults() {
        // Given — a document whose `:doc:` names one no project holds
        let document =
            rinx_parser::parse("notes.rst", DOCUMENT, &rinx_parser::ParseCtx::default()).document;

        // When
        let page = render_preview_alone(&document, None, &disk(&[])).unwrap();

        // Then
        assert!(page.contains("<title>Guide"), "{page}");
        assert!(!page.contains("Setting up"), "{page}");
    }

    #[test]
    fn test_render_preview_alone_names_each_blocks_line_given_the_source_map() {
        // Given
        let parsed = rinx_parser::parse("notes.rst", DOCUMENT, &rinx_parser::ParseCtx::default());

        // When
        let page =
            render_preview_alone(&parsed.document, Some(&parsed.source_map), &disk(&[])).unwrap();

        // Then
        assert!(page.contains("<h1 data-source-line=\"0\""), "{page}");
    }

    #[test]
    fn test_render_preview_names_a_file_it_cannot_read() {
        // Given
        let presentation = Presentation {
            template: PageFile::File(PathBuf::from("/work/gone.html")),
            ..Presentation::default()
        };

        // When
        let error = preview(&presentation, None, &[]).unwrap_err();

        // Then
        assert_eq!(
            error.to_string(),
            "cannot read `/work/gone.html`: not found"
        );
    }

    #[test]
    fn test_render_preview_names_an_entity_template_it_cannot_read() {
        // Given
        let presentation = Presentation {
            entity_templates: vec![PathBuf::from("/work/req.html")],
            ..Presentation::default()
        };

        // When
        let error = preview(&presentation, None, &[]).unwrap_err();

        // Then
        assert_eq!(
            error,
            PreviewError::Unreadable {
                path: PathBuf::from("/work/req.html"),
                error: "not found".to_string()
            }
        );
    }

    #[test]
    fn test_render_preview_reports_a_broken_template() {
        // Given
        let presentation = Presentation {
            template: PageFile::File(PathBuf::from("/work/page.html")),
            ..Presentation::default()
        };

        // When
        let error = preview(&presentation, None, &[("/work/page.html", "{% if %}")]).unwrap_err();

        // Then
        assert!(matches!(error, PreviewError::Template(_)), "{error}");
    }
}
