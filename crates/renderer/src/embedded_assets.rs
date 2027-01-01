//! The `data:` URIs a page's `:loading: embed` images are rendered with.
//!
//! The renderer performs no I/O, so it cannot open an image file itself — the
//! same rule that makes `rinx_parser` read a `:file:` through an
//! injected loader. Here the answer is a lookup table rather than a loader,
//! because the bytes are read once per document by a separate build step (the
//! worker's `embed_assets` command) whose whole purpose is to be cached: an
//! image edit re-runs that cheap step for every document, but only a document
//! that actually embeds the changed image gets different bytes, so only that
//! page re-renders. See `docs/decisions/007-image-assets.md`.
//!
//! Keys are the image's *resolved* project path — what
//! [`rinx_ast::AssetUri::resolve`] returns — never the URI as written,
//! so `logo.png` and `./logo.png` in the same document find one entry.

use std::collections::BTreeMap;
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Deserializer, Serialize};

/// The media types an image may be embedded as, by file extension.
///
/// A closed list rather than a guess: a `data:` URI carries its own media type
/// and a browser trusts it, so emitting one for a file whose type we do not
/// actually know would render a broken image with no way to find out why.
/// Anything not listed is reported and linked instead.
pub const IMAGE_MEDIA_TYPES: &[(&str, &str)] = &[
    ("svg", "image/svg+xml"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("avif", "image/avif"),
    ("ico", "image/x-icon"),
    ("bmp", "image/bmp"),
];

/// The media type for `path`'s extension, if it names one an image may be
/// embedded as.
#[must_use]
pub fn image_media_type(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_lowercase();
    IMAGE_MEDIA_TYPES
        .iter()
        .find(|(suffix, _)| *suffix == extension)
        .map(|(_, media_type)| *media_type)
}

/// The image at `path`, holding `bytes`, as a `data:` URI — `None` when its
/// extension names no media type an image may be embedded as.
///
/// The one encoding both the build's embed action and the editor's preview
/// write an image with, so the two cannot draw it differently.
#[must_use]
pub fn image_data_uri(path: &Path, bytes: &[u8]) -> Option<String> {
    let media_type = image_media_type(path)?;
    Some(format!("data:{media_type};base64,{}", BASE64.encode(bytes)))
}

/// The embeddable assets one document needs, keyed by resolved project path.
///
/// A `BTreeMap` rather than a `HashMap` so the serialized sidecar has a stable
/// byte-for-byte order: an unordered map would make the cache firewall leak,
/// re-writing the file — and so re-rendering the page — whenever the hash seed
/// changed.
///
/// Every key is in the form [`path_key`] gives it, which `Deserialize` checks:
/// a lookup normalizes its path, so an image filed under any other spelling
/// would silently not be embedded.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct EmbeddedAssets(BTreeMap<String, String>);

impl EmbeddedAssets {
    /// An empty table — every image renders as an ordinary link.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records `data_uri` as the embedded form of the asset at `path`.
    pub fn insert(&mut self, path: &Path, data_uri: String) {
        self.0.insert(path_key(path), data_uri);
    }

    /// The `data:` URI for the asset at `path`, if it was embedded.
    #[must_use]
    pub fn get(&self, path: &Path) -> Option<&str> {
        self.0.get(&path_key(path)).map(String::as_str)
    }

    /// Every embedded asset: its path and its `data:` URI.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        let assets = self.0.iter();
        assets.map(|(path, data_uri)| (path.as_str(), data_uri.as_str()))
    }

    /// Whether nothing at all was embedded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How many assets were embedded.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

impl<'de> Deserialize<'de> for EmbeddedAssets {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let assets = BTreeMap::<String, String>::deserialize(deserializer)?;
        match assets.keys().find(|key| path_key(Path::new(key)) != **key) {
            Some(path) => Err(serde::de::Error::custom(format!(
                "asset path {path:?} is not in normalized form"
            ))),
            None => Ok(Self(assets)),
        }
    }
}

/// The map key for `path`.
///
/// Normalized to forward slashes so a sidecar written on one platform is read
/// correctly on another — the path is a document-relative identity, not a
/// location on the building machine's filesystem.
fn path_key(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_image_media_type_maps_every_known_extension() {
        for (suffix, expected) in IMAGE_MEDIA_TYPES {
            // Given
            let path = PathBuf::from(format!("logo.{suffix}"));

            // When
            let found = image_media_type(&path);

            // Then
            assert_eq!(found, Some(*expected));
        }
    }

    #[test]
    fn test_image_media_type_ignores_extension_case() {
        // Given
        let path = PathBuf::from("LOGO.PNG");

        // When / Then
        assert_eq!(image_media_type(&path), Some("image/png"));
    }

    #[test]
    fn test_image_media_type_rejects_an_unknown_extension() {
        // Given
        let path = PathBuf::from("logo.tiff");

        // When / Then
        assert_eq!(image_media_type(&path), None);
    }

    #[test]
    fn test_image_media_type_rejects_a_file_with_no_extension() {
        // Given
        let path = PathBuf::from("logo");

        // When / Then
        assert_eq!(image_media_type(&path), None);
    }

    #[test]
    fn test_image_data_uri_encodes_the_bytes_with_their_media_type() {
        // Given
        let path = Path::new("img/logo.svg");

        // When
        let data_uri = image_data_uri(path, b"<svg/>");

        // Then — `<svg/>` is `PHN2Zy8+` in base64
        assert_eq!(
            data_uri.as_deref(),
            Some("data:image/svg+xml;base64,PHN2Zy8+")
        );
    }

    #[test]
    fn test_image_data_uri_refuses_an_unknown_media_type() {
        // Given
        let path = Path::new("logo.tiff");

        // When
        let data_uri = image_data_uri(path, b"xx");

        // Then
        assert_eq!(data_uri, None);
    }

    #[test]
    fn test_new_is_empty() {
        // Given / When
        let assets = EmbeddedAssets::new();

        // Then
        assert!(assets.is_empty());
        assert_eq!(assets.len(), 0);
    }

    #[test]
    fn test_get_returns_an_inserted_asset() {
        // Given
        let mut assets = EmbeddedAssets::new();
        assets.insert(
            Path::new("images/logo.svg"),
            "data:image/svg+xml;base64,AAA".into(),
        );

        // When
        let found = assets.get(Path::new("images/logo.svg"));

        // Then
        assert_eq!(found, Some("data:image/svg+xml;base64,AAA"));
        assert_eq!(assets.len(), 1);
    }

    #[test]
    fn test_get_returns_nothing_for_an_unknown_asset() {
        // Given
        let assets = EmbeddedAssets::new();

        // When / Then
        assert_eq!(assets.get(Path::new("missing.png")), None);
    }

    #[test]
    fn test_lookup_is_independent_of_the_path_separator() {
        // Given — a sidecar written where the separator differs from the reader's
        let mut assets = EmbeddedAssets::new();
        let written: PathBuf = ["images", "logo.svg"].iter().collect();
        assets.insert(&written, "data:image/svg+xml;base64,AAA".into());

        // When
        let found = assets.get(Path::new("images/logo.svg"));

        // Then
        assert_eq!(found, Some("data:image/svg+xml;base64,AAA"));
    }

    #[test]
    fn test_serializes_as_a_plain_map() {
        // Given
        let mut assets = EmbeddedAssets::new();
        assets.insert(
            Path::new("logo.svg"),
            "data:image/svg+xml;base64,AAA".into(),
        );

        // When
        let json = serde_json::to_string(&assets).expect("should serialize");

        // Then — no wrapper object, so the sidecar reads as what it is
        assert_eq!(json, r#"{"logo.svg":"data:image/svg+xml;base64,AAA"}"#);
    }

    #[test]
    fn test_deserialization_rejects_a_path_no_lookup_reaches() {
        // Given
        for path in ["images//logo.svg", "images/./logo.svg", "images/"] {
            let json = format!(r#"{{"{path}":"data:image/svg+xml;base64,AAA"}}"#);

            // When
            let error = serde_json::from_str::<EmbeddedAssets>(&json).unwrap_err();

            // Then
            assert!(
                error
                    .to_string()
                    .contains(&format!("asset path {path:?} is not in normalized form")),
                "for {path:?}: {error}"
            );
        }
    }

    #[test]
    fn test_path_key_is_idempotent() {
        // Given
        for path in [
            "logo.svg",
            "./logo.svg",
            "../shared//logo.svg",
            "a/./b/",
            "/srv/logo.svg",
            "",
        ] {
            let once = path_key(Path::new(path));

            // When
            let twice = path_key(Path::new(&once));

            // Then
            assert_eq!(twice, once, "for {path:?}");
        }
    }

    #[test]
    fn test_serialization_round_trips() {
        // Given
        let mut assets = EmbeddedAssets::new();
        assets.insert(Path::new("a/logo.svg"), "data:image/png;base64,BBB".into());

        // When
        let json = serde_json::to_string(&assets).expect("should serialize");
        let restored: EmbeddedAssets = serde_json::from_str(&json).expect("should deserialize");

        // Then
        assert_eq!(restored, assets);
    }

    #[test]
    fn test_serialization_order_is_stable() {
        // Given — the cache firewall depends on identical bytes for identical
        // content, so insertion order must not reach the file
        let mut one = EmbeddedAssets::new();
        one.insert(Path::new("b.svg"), "data:b".into());
        one.insert(Path::new("a.svg"), "data:a".into());
        let mut other = EmbeddedAssets::new();
        other.insert(Path::new("a.svg"), "data:a".into());
        other.insert(Path::new("b.svg"), "data:b".into());

        // When
        let one_json = serde_json::to_string(&one).expect("should serialize");
        let other_json = serde_json::to_string(&other).expect("should serialize");

        // Then
        assert_eq!(one_json, other_json);
    }
}
