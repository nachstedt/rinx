//! The `rename_document` subcommand: a document and its embedded images, under
//! the name another site knows the document by.
//!
//! A library's `.ast` is shared by every site that has the library, and names
//! every file as a site of the main repository does: one of the module `extdocs`
//! is `_external/extdocs/guide.rst`, and one of the main module `guide.rst`. In a
//! site of `extdocs` itself, built from elsewhere, the first is `guide.rst` and the
//! second `_external/main/guide.rst`. Renaming the document once, before the site
//! reads it, leaves every later phase with one name for each.

use anyhow::{Context, Result};
use rinx_ast as ast;
use rinx_renderer::EmbeddedAssets;
use std::fs;
use std::path::Path;

use super::artifact_json::read_artifact;
use super::cli_args::flag_value;
use super::parse::site_module_from_args;

/// A site, by the module whose files are at its root, and how it differs from one
/// of the main repository, which a library is parsed for.
#[derive(Debug, Clone, Copy)]
struct OtherSite<'a> {
    /// The main module, where that has a name.
    main_module: Option<&'a ast::ModuleName>,
    /// The module of this site, where its repository is one.
    site_module: Option<&'a ast::ModuleName>,
}

impl OtherSite<'_> {
    /// The name that the file called `path` in a site of the main repository has
    /// in this one.
    ///
    /// # Errors
    ///
    /// Fails for a file of a main repository without a name.
    fn renamed(self, path: &str) -> Result<String> {
        let own = self.site_module.map(|own| ast::module_root(own.as_str()));
        if let Some(path) = own.and_then(|own| path.strip_prefix(&own)) {
            return Ok(path.to_string());
        }
        if !ast::repository_root(path).is_empty() {
            return Ok(path.to_string());
        }
        let main_module = self
            .main_module
            .with_context(|| format!("'{path}' is of a main repository without a name"))?;
        Ok(ast::module_root(main_module.as_str()) + path)
    }
}

/// A document and its embedded images, under the names `site_module`'s site has
/// for them and the files they include. What the document's author wrote is kept in
/// it as written, and starts from the new names.
fn process_rename_document(
    ast_json: &str,
    assets: &EmbeddedAssets,
    site_module: Option<&ast::ModuleName>,
) -> Result<(String, EmbeddedAssets)> {
    let mut doc: ast::Document = read_artifact(ast_json, "AST")?;
    let main_module = doc.site_module.name().cloned();
    let site = OtherSite {
        main_module: main_module.as_ref(),
        site_module,
    };
    doc.path = site.renamed(&doc.path)?;
    for file in &mut doc.source_files {
        *file = site.renamed(file)?;
    }
    doc.site_module = site_module.cloned().into();
    let mut renamed = EmbeddedAssets::new();
    for (path, data_uri) in assets.iter() {
        renamed.insert(Path::new(&site.renamed(path)?), data_uri.to_string());
    }
    let json = serde_json::to_string(&doc).context("Serialization error")?;
    Ok((json, renamed))
}

pub(crate) fn cmd_rename_document(args: &[String]) -> Result<()> {
    let (input, output) = (flag_value(args, "--input")?, flag_value(args, "--output")?);
    let embeds = flag_value(args, "--embeds")?;
    let embeds_output = flag_value(args, "--embeds-output")?;
    let site_module = site_module_from_args(args)?;
    let read =
        |path: &str| fs::read_to_string(path).with_context(|| format!("Error reading '{path}'"));
    let write = |path: &str, text: String| {
        fs::write(path, text).with_context(|| format!("Error writing '{path}'"))
    };

    let assets: EmbeddedAssets = serde_json::from_str(&read(&embeds)?)
        .with_context(|| format!("Error parsing embedded assets '{embeds}'"))?;
    let (document, assets) =
        process_rename_document(&read(&input)?, &assets, site_module.as_ref())?;
    write(&output, document)?;
    let assets = serde_json::to_string(&assets).context("Failed to serialize embedded assets")?;
    write(&embeds_output, assets)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(name: &str) -> ast::ModuleName {
        ast::ModuleName::new(name).unwrap()
    }

    #[test]
    fn test_renamed_moves_the_modules_of_both_sites() {
        // Given
        let (main_module, site_module) = (module("main"), module("extdocs"));
        let site = OtherSite {
            main_module: Some(&main_module),
            site_module: Some(&site_module),
        };
        for (path, expected) in [
            ("_external/extdocs/a/b.rst", "a/b.rst"),
            ("_external/third/b.rst", "_external/third/b.rst"),
            ("a/b.rst", "_external/main/a/b.rst"),
        ] {
            // When / Then
            assert_eq!(site.renamed(path).unwrap(), expected);
        }
    }

    #[test]
    fn test_renamed_refuses_a_file_of_a_main_module_without_a_name() {
        // Given
        let site_module = module("extdocs");
        let site = OtherSite {
            main_module: None,
            site_module: Some(&site_module),
        };

        // When / Then
        assert!(site.renamed("a.rst").is_err());
        assert!(site.renamed("_external/extdocs/a.rst").is_ok());
    }

    #[test]
    fn test_renamed_leaves_every_module_below_the_root_of_a_site_of_none() {
        // Given
        let main_module = module("main");
        let site = OtherSite {
            main_module: Some(&main_module),
            site_module: None,
        };

        // When / Then
        assert_eq!(site.renamed("a.rst").unwrap(), "_external/main/a.rst");
        let other = "_external/extdocs/a.rst";
        assert_eq!(site.renamed(other).unwrap(), other);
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
        doc.source_files = ["_external/extdocs/part.rst", "main.rst"]
            .map(str::to_string)
            .to_vec();
        doc.site_module = Some(module("main")).into();
        let json = serde_json::to_string(&doc).unwrap();
        let mut assets = EmbeddedAssets::new();
        let data_uri = "data:image/png;base64,";
        assets.insert(Path::new("_external/extdocs/a.png"), data_uri.to_string());

        // When
        let (renamed, assets) =
            process_rename_document(&json, &assets, Some(&module("extdocs"))).unwrap();

        // Then
        doc.path = "guide/a.rst".to_string();
        doc.source_files = ["part.rst", "_external/main/main.rst"]
            .map(str::to_string)
            .to_vec();
        doc.site_module = Some(module("extdocs")).into();
        assert_eq!(renamed, serde_json::to_string(&doc).unwrap());
        assert_eq!(assets.iter().collect::<Vec<_>>(), [("a.png", data_uri)]);
    }
}
