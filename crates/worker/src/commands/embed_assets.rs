//! The `embed_assets` subcommand: the bytes behind every `:loading: embed`
//! image in one document, as a small `uri -> data: URI` sidecar.
//!
//! # Why this is its own build step
//!
//! Three constraints meet here. The renderer performs no I/O, so it cannot
//! open an image file. A `.ast` must stay small and content-addressed, so the
//! bytes must not be baked in at parse time. And a render action must not take
//! the whole site's images as inputs, or every page would re-render whenever
//! any picture changed.
//!
//! A per-document sidecar satisfies all three, and gives the same **cache
//! firewall** the doctest plans have (`docs/decisions/002-doctest-execution.md`):
//! this action's inputs are the document's AST and every declared image, so an
//! image edit re-runs this cheap AST walk for every document — but only a
//! document that actually embeds the changed image produces different bytes,
//! and only that page then re-renders.
//!
//! Keys are the image's *resolved* project path rather than the URI as
//! written, because [`rinx_ast::AssetUri::resolve`] is the one
//! function the renderer resolves with too. Two phases deriving the same key
//! two ways is exactly the drift that function exists to prevent.

use anyhow::{Context, Result};
use rinx_ast as ast;
use rinx_renderer::{EmbeddedAssets, IMAGE_MEDIA_TYPES, image_data_uri, image_media_type};
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::artifact_json::read_artifact;
use super::cli_args::{flag_groups, flag_value};

/// Where the images a document may embed lie on disk.
///
/// A document names an image by its project path. An authored one lies there,
/// but one a Bazel rule generates lies below `bazel-out/`, so the build says
/// where. Only the project path becomes a sidecar key: the output directory's
/// name must not reach a file other actions are keyed on.
#[derive(Debug, Clone, Default)]
pub(super) struct ImageLocations {
    /// The directory project paths resolve against — the build action's
    /// working directory, which under Bazel is the sandbox root.
    base_dir: PathBuf,
    /// The images lying elsewhere than at their project path, by that path.
    relocated: BTreeMap<PathBuf, PathBuf>,
}

impl ImageLocations {
    /// Reads every `--image <project path> <file>` the build passed — once
    /// per image not lying at its project path.
    ///
    /// # Errors
    ///
    /// When a flag is followed by fewer than two values.
    fn from_args(args: &[String]) -> Result<Self> {
        let relocated = flag_groups(args, "--image", 2)?
            .into_iter()
            .map(|group| (PathBuf::from(&group[0]), PathBuf::from(&group[1])))
            .collect();
        Ok(Self {
            base_dir: PathBuf::from("."),
            relocated,
        })
    }

    /// The file holding the image at `project_path`.
    fn locate(&self, project_path: &Path) -> PathBuf {
        let file = self
            .relocated
            .get(project_path)
            .map_or(project_path, PathBuf::as_path);
        self.base_dir.join(file)
    }
}

/// Reads `path` and returns it as a `data:` URI, or `None` when there is no
/// file at `path`.
///
/// A missing file is not this step's error to report: in a Bazel build it
/// means the image was left out of the library's `images` attribute, which
/// `validate_assets` reports as `image.undeclared` at the directive — the
/// code, position and wording the language server shows too. Failing here
/// first would hide that behind an untyped, positionless message.
///
/// # Errors
///
/// Returns an error when the extension names no known media type, whether or
/// not the file exists, or when the file exists but cannot be read.
pub(crate) fn embed_image(path: &Path) -> Result<Option<String>> {
    image_media_type(path).with_context(|| {
        format!(
            "cannot embed '{}': its extension names no image type this build knows \
             (expected one of {})",
            path.display(),
            IMAGE_MEDIA_TYPES
                .iter()
                .map(|(suffix, _)| *suffix)
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error)
                .with_context(|| format!("cannot read '{}' to embed it", path.display()));
        }
    };
    Ok(image_data_uri(path, &bytes))
}

/// Builds the embedded-asset table for one document.
///
/// An image with no file where `images` locates it is left out of the table:
/// the render then reports it as `image.embed-unavailable` and links it, and
/// the site's `validate_assets` fails the build with `image.undeclared`.
///
/// # Errors
///
/// Returns an error when an image asked to be embedded cannot be for a reason
/// of its own: an unknown media type, or a file that exists but is unreadable.
pub(super) fn process_embed_assets(
    ast_json: &str,
    images: &ImageLocations,
) -> Result<EmbeddedAssets> {
    let doc: ast::Document = read_artifact(ast_json, "AST")?;

    let mut assets = EmbeddedAssets::new();
    for path in rinx_analyzer::embedded_image_paths(&doc) {
        if let Some(data_uri) = embed_image(&images.locate(&path))? {
            assets.insert(&path, data_uri);
        }
    }
    Ok(assets)
}

pub(crate) fn cmd_embed_assets(args: &[String]) -> Result<()> {
    let input = flag_value(args, "--input")?;
    let output = flag_value(args, "--output")?;
    let images = ImageLocations::from_args(args)?;

    let ast_json =
        fs::read_to_string(&input).with_context(|| format!("Error reading '{input}'"))?;
    let assets = process_embed_assets(&ast_json, &images)?;

    let json = serde_json::to_string(&assets).context("Failed to serialize embedded assets")?;
    fs::write(&output, json).with_context(|| format!("Error writing '{output}'"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{AssetUri, Directive, ImageLoading, ImageOptions, Node};
    use std::path::PathBuf;

    /// A document at `doc_path` holding one image directive.
    fn document_with(doc_path: &str, options: ImageOptions) -> ast::Document {
        ast::Document::new(
            doc_path.to_string(),
            vec![Node::directive(Directive::Image(Box::new(options)))],
        )
    }

    fn embedding(uri: &str) -> ImageOptions {
        let mut options = ImageOptions::new(AssetUri::new(uri));
        options.loading = ImageLoading::Embed;
        options
    }

    /// Writes `bytes` to `name` inside a fresh temporary directory.
    fn temp_dir_with(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rinx-embed-{}-{name}", std::process::id()));
        let path = dir.join(name);
        fs::create_dir_all(path.parent().expect("has a parent")).expect("should create dir");
        fs::write(&path, bytes).expect("should write fixture");
        dir
    }

    /// Every image at its project path below `base_dir`.
    fn images_in(base_dir: PathBuf) -> ImageLocations {
        ImageLocations {
            base_dir,
            relocated: BTreeMap::new(),
        }
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn test_image_locations_from_args_reads_every_image() {
        // Given
        let args = strings(&[
            "--input",
            "docs/index.ast",
            "--image",
            "docs/a.svg",
            "bazel-out/bin/docs/a.svg",
            "--image",
            "docs/b.svg",
            "bazel-out/bin/docs/b.svg",
        ]);

        // When
        let images = ImageLocations::from_args(&args).expect("should read");

        // Then
        for name in ["docs/a.svg", "docs/b.svg"] {
            assert_eq!(
                images.locate(Path::new(name)),
                Path::new("./bazel-out/bin").join(name)
            );
        }
    }

    #[test]
    fn test_image_locations_from_args_refuses_an_image_without_its_file() {
        // Given
        let args = strings(&["--image", "docs/a.svg"]);

        // When / Then
        assert!(ImageLocations::from_args(&args).is_err());
    }

    #[test]
    fn test_image_locations_locate_an_unlisted_image_at_its_project_path() {
        // Given
        let images = images_in(PathBuf::from("sandbox"));

        // When
        let file = images.locate(Path::new("docs/logo.svg"));

        // Then
        assert_eq!(file, Path::new("sandbox/docs/logo.svg"));
    }

    #[test]
    fn test_embed_image_produces_a_data_uri() {
        // Given
        let dir = temp_dir_with("data-uri.svg", b"<svg/>");

        // When
        let data_uri = embed_image(&dir.join("data-uri.svg")).expect("should embed");
        let data_uri = data_uri.expect("the file exists");

        // Then — `<svg/>` is `PHN2Zy8+` in base64
        assert_eq!(data_uri, "data:image/svg+xml;base64,PHN2Zy8+");
    }

    #[test]
    fn test_embed_image_reports_an_unknown_type() {
        // Given
        let dir = temp_dir_with("unknown.tiff", b"xx");

        // When
        let result = embed_image(&dir.join("unknown.tiff"));

        // Then
        let message = result.expect_err("should refuse").to_string();
        assert!(message.contains("names no image type"), "got: {message}");
    }

    #[test]
    fn test_embed_image_leaves_a_missing_file_unembedded() {
        // Given — what an undeclared image looks like inside a Bazel sandbox
        let path = PathBuf::from("definitely/missing/logo.png");

        // When
        let data_uri = embed_image(&path).expect("should not fail");

        // Then — left to `validate_assets`, which reports `image.undeclared`
        assert_eq!(data_uri, None);
    }

    #[test]
    fn test_embed_image_reports_a_file_it_cannot_read() {
        // Given — a directory where the image should be: there, but unreadable
        let dir = temp_dir_with("unreadable.png/inner", b"");

        // When
        let result = embed_image(&dir.join("unreadable.png"));

        // Then
        let message = result.expect_err("should fail").to_string();
        assert!(message.contains("cannot read"), "got: {message}");
    }

    #[test]
    fn test_embed_image_reports_an_unknown_type_even_when_the_file_is_missing() {
        // Given
        let path = PathBuf::from("definitely/missing/logo.tiff");

        // When
        let result = embed_image(&path);

        // Then
        let message = result.expect_err("should refuse").to_string();
        assert!(message.contains("names no image type"), "got: {message}");
    }

    #[test]
    fn test_process_embed_assets_builds_the_table() {
        // Given
        let dir = temp_dir_with("process.svg", b"<svg/>");
        let doc = document_with("index.rst", embedding("process.svg"));
        let json = serde_json::to_string(&doc).expect("should serialize");

        // When
        let assets = process_embed_assets(&json, &images_in(dir)).expect("should embed");

        // Then
        assert_eq!(
            assets.get(Path::new("process.svg")),
            Some("data:image/svg+xml;base64,PHN2Zy8+")
        );
    }

    #[test]
    fn test_process_embed_assets_files_a_generated_image_under_its_project_path() {
        // Given — the image lies in the build's output tree only
        let dir = temp_dir_with("bazel-out/bin/docs/chart.svg", b"<svg/>");
        let doc = document_with("docs/index.rst", embedding("chart.svg"));
        let json = serde_json::to_string(&doc).expect("should serialize");
        let images = ImageLocations {
            base_dir: dir,
            relocated: BTreeMap::from([(
                PathBuf::from("docs/chart.svg"),
                PathBuf::from("bazel-out/bin/docs/chart.svg"),
            )]),
        };

        // When
        let assets = process_embed_assets(&json, &images).expect("should embed");

        // Then — and where it lay is nowhere in the sidecar
        assert_eq!(
            serde_json::to_string(&assets).expect("should serialize"),
            r#"{"docs/chart.svg":"data:image/svg+xml;base64,PHN2Zy8+"}"#
        );
    }

    #[test]
    fn test_process_embed_assets_is_empty_when_nothing_embeds() {
        // Given
        let doc = document_with("index.rst", ImageOptions::new(AssetUri::new("logo.svg")));
        let json = serde_json::to_string(&doc).expect("should serialize");

        // When
        let assets =
            process_embed_assets(&json, &ImageLocations::default()).expect("should succeed");

        // Then
        assert!(assets.is_empty());
    }

    #[test]
    fn test_process_embed_assets_skips_a_missing_file() {
        // Given — one image in the sandbox, one never declared
        let dir = temp_dir_with("present.svg", b"<svg/>");
        let doc = ast::Document::new(
            "index.rst".to_string(),
            vec![
                Node::directive(Directive::Image(Box::new(embedding("present.svg")))),
                Node::directive(Directive::Image(Box::new(embedding("missing.svg")))),
            ],
        );
        let json = serde_json::to_string(&doc).expect("should serialize");

        // When
        let assets = process_embed_assets(&json, &images_in(dir)).expect("should succeed");

        // Then — only the present one is embedded; the render reports the
        // other as `image.embed-unavailable` and `validate_assets` fails the
        // build with `image.undeclared` at the directive
        assert_eq!(assets.len(), 1);
        assert!(assets.get(Path::new("present.svg")).is_some());
        assert_eq!(assets.get(Path::new("missing.svg")), None);
    }
}
