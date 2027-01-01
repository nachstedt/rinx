//! The `rename_document` subcommand: a document and its embedded images, under
//! the name another site knows the document by.
//!
//! A library's `.ast` is shared by every site that has the library, and names
//! the document as a site of the main repository does: one of the module
//! `extdocs` is `_external/extdocs/guide.rst`. In a site of `extdocs` itself,
//! built from elsewhere, the page is `guide.html`. Renaming the document once,
//! before the site reads it, leaves every later phase with one name for it.

use anyhow::{Context, Result};
use rinx_ast as ast;
use rinx_renderer::EmbeddedAssets;
use std::fs;
use std::path::Path;

use super::artifact_json::read_artifact;
use super::cli_args::flag_value;

/// Where a repository's files are before and after: each empty, or a path from
/// the source root that ends in `/`.
#[derive(Debug, Clone, Copy)]
struct Roots<'a> {
    from: &'a str,
    to: &'a str,
}

impl Roots<'_> {
    /// The new name of the file at `path`; that of a file elsewhere stays.
    fn renamed(self, path: &str) -> String {
        match path.strip_prefix(self.from) {
            Some(path) => format!("{}{path}", self.to),
            None => path.to_string(),
        }
    }
}

/// The document `ast_json` with its name, and those of the files it includes,
/// under `roots`. What its author wrote is kept in it as written, and follows.
fn process_rename_document(ast_json: &str, roots: Roots<'_>) -> Result<String> {
    let mut doc: ast::Document = read_artifact(ast_json, "AST")?;
    doc.path = roots.renamed(&doc.path);
    for file in &mut doc.source_files {
        *file = roots.renamed(file);
    }
    serde_json::to_string(&doc).context("Serialization error")
}

/// `assets`, each found by its new name.
fn rename_embedded_assets(assets: &EmbeddedAssets, roots: Roots<'_>) -> EmbeddedAssets {
    let mut renamed = EmbeddedAssets::new();
    for (path, data_uri) in assets.iter() {
        renamed.insert(Path::new(&roots.renamed(path)), data_uri.to_string());
    }
    renamed
}

pub(crate) fn cmd_rename_document(args: &[String]) -> Result<()> {
    let (input, output) = (flag_value(args, "--input")?, flag_value(args, "--output")?);
    let embeds = flag_value(args, "--embeds")?;
    let embeds_output = flag_value(args, "--embeds-output")?;
    let (from, to) = (
        flag_value(args, "--from-root")?,
        flag_value(args, "--to-root")?,
    );
    let roots = Roots {
        from: &from,
        to: &to,
    };
    let read =
        |path: &str| fs::read_to_string(path).with_context(|| format!("Error reading '{path}'"));
    let write = |path: &str, text: String| {
        fs::write(path, text).with_context(|| format!("Error writing '{path}'"))
    };

    let assets: EmbeddedAssets = serde_json::from_str(&read(&embeds)?)
        .with_context(|| format!("Error parsing embedded assets '{embeds}'"))?;
    write(&output, process_rename_document(&read(&input)?, roots)?)?;
    let assets = serde_json::to_string(&rename_embedded_assets(&assets, roots))
        .context("Failed to serialize embedded assets")?;
    write(&embeds_output, assets)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN_SITE: Roots<'static> = Roots {
        from: "_external/extdocs/",
        to: "",
    };
    const OF_THE_MAIN_REPOSITORY: Roots<'static> = Roots {
        from: "",
        to: "_external/main/",
    };

    #[test]
    fn test_renamed_exchanges_the_root() {
        for (roots, path, expected) in [
            (OWN_SITE, "_external/extdocs/a/b.rst", "a/b.rst"),
            (OWN_SITE, "_external/other/b.rst", "_external/other/b.rst"),
            (OF_THE_MAIN_REPOSITORY, "a/b.rst", "_external/main/a/b.rst"),
        ] {
            // Given / When / Then
            assert_eq!(roots.renamed(path), expected);
        }
    }

    #[test]
    fn test_process_rename_document_changes_the_names_and_nothing_else() {
        // Given
        let mut doc = ast::Document::new(
            "_external/extdocs/guide/a.rst".to_string(),
            vec![ast::Node::paragraph(vec![ast::InlineNode::Text(
                "_external/extdocs/ as text".to_string(),
            )])],
        );
        doc.source_files = vec!["_external/extdocs/part.rst".to_string()];
        let json = serde_json::to_string(&doc).unwrap();

        // When
        let renamed = process_rename_document(&json, OWN_SITE).unwrap();

        // Then
        doc.path = "guide/a.rst".to_string();
        doc.source_files = vec!["part.rst".to_string()];
        assert_eq!(renamed, serde_json::to_string(&doc).unwrap());
    }

    #[test]
    fn test_rename_embedded_assets_finds_an_image_by_its_new_name() {
        // Given
        let mut assets = EmbeddedAssets::new();
        assets.insert(
            Path::new("_external/extdocs/a.png"),
            "data:image/png;base64,".to_string(),
        );

        // When
        let renamed = rename_embedded_assets(&assets, OWN_SITE);

        // Then
        assert_eq!(
            renamed.iter().collect::<Vec<_>>(),
            [("a.png", "data:image/png;base64,")]
        );
    }
}
