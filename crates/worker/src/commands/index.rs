//! The `index` subcommand: merges every document's local analysis into one
//! global `rinx_index::ProjectIndex`.

use anyhow::{Context, Result, bail};
use rinx_analyzer as analyzer;
use rinx_ast as ast;
use rinx_renderer::config;
use std::collections::BTreeSet;
use std::fs;

use rinx_index::{
    DomainIndex, ExternalInventory, UnprefixedEntry, UnprefixedTypes, name_shared_with_inventory,
};
use rinx_inventory::{InventoryName, MalformedLine, read_inventory};

use super::artifact_json::read_artifact;
use super::build_warning::{
    BuildWarning, WarningLocation, WarningPosition, print_warnings, write_warnings_sidecar,
};
use super::cli_args::{flag_groups, flag_value, flag_value_opt, flag_values, read_domain_indices};
use super::diagnostics::{WarningOrigin, format_error_diagnostic};
use super::entity_schema::load_entity_schema;
use super::shown_paths::ShownPaths;
use super::written_references::{written_inventory_filters, written_reference_targets};

/// The serialized index, plus the warnings the caller should print.
pub(super) struct IndexedProject {
    pub json: String,
    /// Already filtered through each document's own `.. noqa:` suppressions.
    pub warnings: Vec<BuildWarning>,
}

/// What the build says of the site besides its documents, stored on the index
/// as it is, for every later phase to read.
#[derive(Default)]
pub(super) struct SiteInputs {
    pub external_inventories: Vec<ExternalInventory>,
    /// The types a reference finds in those without a prefix, as configured.
    pub unprefixed_types: Vec<UnprefixedEntry>,
    pub domain_indices: BTreeSet<DomainIndex>,
    /// Whether the site has a search.
    pub search: bool,
    /// The files the site serves for download, from the source root.
    pub downloads: BTreeSet<String>,
    /// Where a message shows the site's files. Nothing of it gets on the index.
    pub shown: ShownPaths,
}

/// `settings` carries the configured root document (without its `.rst`
/// extension), which decides where navigation, page order and section and
/// figure numbering start, and how deep a figure's number follows its section.
pub(super) fn process_index(
    ast_jsons: &[String],
    settings: &analyzer::IndexSettings<'_>,
    schema: &rinx_entity::EntitySchema,
    site: SiteInputs,
) -> Result<IndexedProject> {
    let docs: Vec<ast::Document> = ast_jsons
        .iter()
        .map(|json| read_artifact(json, "AST"))
        .collect::<Result<_>>()?;

    refuse_shared_names(&docs, &site)?;

    // Before the inventories lose what no document names, as their types are
    // among those that may be listed.
    let unprefixed_types =
        UnprefixedTypes::listed(&site.unprefixed_types, schema, &site.external_inventories)?;
    let settings = analyzer::IndexSettings {
        unprefixed_types: Some(&unprefixed_types),
        ..*settings
    };
    let mut build = analyzer::build_project_index_reporting(&docs, &settings, schema);
    refuse_failures(&build.failures, &site.shown)?;
    build.link_files(|path| site.downloads.contains(path));
    let written = written_reference_targets(ast_jsons)?;
    let filters = written_inventory_filters(&docs);
    build.index.domain_indices = site.domain_indices;
    build.index.search = site.search;
    build.index.external_inventories = site
        .external_inventories
        .into_iter()
        .map(|mut inventory| {
            inventory.retain_referenced(&written, &filters);
            inventory
        })
        .collect();

    // Each document's suppressions travel with its own AST, so a `.. noqa:`
    // written in the document holding the toctree silences the warning about
    // it even though the problem was only visible project-wide.
    let suppressions: std::collections::BTreeMap<&str, &[ast::Suppression]> = docs
        .iter()
        .map(|doc| (doc.path.as_str(), doc.suppressions.as_slice()))
        .collect();
    // …and so does its table of included files, without which a span from an
    // `.. include::` could not be resolved back to the fragment it names.
    let source_files: std::collections::BTreeMap<&str, &[String]> = docs
        .iter()
        .map(|doc| (doc.path.as_str(), doc.source_files.as_slice()))
        .collect();

    let mut warnings = Vec::new();
    for reported in &build.diagnostics {
        let empty: &[ast::Suppression] = &[];
        let doc_suppressions = suppressions
            .get(reported.source_path.as_str())
            .copied()
            .unwrap_or(empty);
        let empty_files: &[String] = &[];
        let origin = WarningOrigin::new(
            &reported.source_path,
            source_files
                .get(reported.source_path.as_str())
                .copied()
                .unwrap_or(empty_files),
            &site.shown,
        );
        for diagnostic in ast::retain_reportable(&reported.diagnostics, doc_suppressions) {
            warnings.push(origin.warning(diagnostic));
        }
    }

    Ok(IndexedProject {
        json: serde_json::to_string(&build.index).context("Serialization error")?,
        warnings,
    })
}

/// Fails when an inventory is called as the namespace of one of `docs`, either of
/// which a prefix could mean.
fn refuse_shared_names(docs: &[ast::Document], site: &SiteInputs) -> Result<()> {
    for inventory in &site.external_inventories {
        let name = inventory.name.as_str();
        if let Some(doc) = docs.iter().find(|doc| doc.namespace.name() == Some(name)) {
            bail!(name_shared_with_inventory(name, &site.shown.of(&doc.path)));
        }
    }
    Ok(())
}

/// Fails with one `error:` line per diagnostic of `failures`, when there is
/// any. No `.. noqa:` is consulted: none could make the site buildable.
fn refuse_failures(failures: &[analyzer::DocumentDiagnostics], shown: &ShownPaths) -> Result<()> {
    if failures.is_empty() {
        return Ok(());
    }
    let lines: Vec<String> = failures
        .iter()
        .flat_map(|reported| {
            let origin = WarningOrigin::new(&reported.source_path, &[], shown);
            reported
                .diagnostics
                .iter()
                .map(move |diagnostic| format_error_diagnostic(&origin, diagnostic))
        })
        .collect();
    bail!("Indexing failed:\n{}", lines.join("\n"))
}

pub(crate) fn cmd_index(args: &[String]) -> Result<()> {
    let output = flag_value(args, "--output")?;
    let inputs = flag_values(args, "--inputs")?;

    // `--config` is optional so that an invocation predating the root-document
    // option still works; without it the roots are inferred as before.
    let site_config = match flag_value_opt(args, "--config") {
        Some(path) => {
            let text = fs::read_to_string(&path)
                .with_context(|| format!("Error reading config '{path}'"))?;
            toml::from_str(&text).with_context(|| format!("Error parsing config '{path}'"))?
        }
        None => config::SiteConfig::default(),
    };

    let files: Vec<String> = inputs
        .iter()
        .map(|p| fs::read_to_string(p).with_context(|| format!("Error reading '{p}'")))
        .collect::<Result<_>>()?;

    let schema = load_entity_schema(args)?;
    let declared = flag_groups(args, "--inventory", 3)?
        .into_iter()
        .map(|group| {
            let [name, base_url, path] = <[String; 3]>::try_from(group)
                .expect("flag_groups returns groups of the requested arity");
            let bytes =
                fs::read(&path).with_context(|| format!("Error reading inventory '{path}'"))?;
            Ok(DeclaredInventory {
                name,
                base_url,
                path,
                bytes,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let (external_inventories, mut warnings) = read_external_inventories(declared)?;
    print_warnings(&warnings);

    let settings = analyzer::IndexSettings {
        root_doc: &site_config.root_doc,
        numfig_secnum_depth: site_config.numfig_secnum_depth,
        asks_for_root_doc: true,
        // Known once the schema and the inventories are, in `process_index`.
        unprefixed_types: None,
    };
    let indexed = process_index(
        &files,
        &settings,
        &schema,
        SiteInputs {
            external_inventories,
            unprefixed_types: site_config.unprefixed_types,
            domain_indices: read_domain_indices(args)?,
            search: args.iter().any(|arg| arg == "--search"),
            downloads: flag_groups(args, "--download", 1)?
                .into_iter()
                .flatten()
                .collect(),
            shown: ShownPaths::from_args(args)?,
        },
    )?;
    print_warnings(&indexed.warnings);
    warnings.extend(indexed.warnings);
    write_warnings_sidecar(args, &warnings)?;
    fs::write(&output, indexed.json).with_context(|| format!("Error writing '{output}'"))?;
    Ok(())
}

/// An inventory the build declared, read but not yet parsed.
pub(super) struct DeclaredInventory {
    pub name: String,
    pub base_url: String,
    /// Where it was read from, for naming it in a message.
    pub path: String,
    pub bytes: Vec<u8>,
}

/// Parses every declared inventory, in declaration order, and returns them
/// with a warning for each body line Sphinx itself would have skipped.
///
/// Everything wrong with an inventory *as a whole* — an invalid or repeated
/// name, a file that is not an inventory — is an error rather than a
/// warning: it is a fault in the build's configuration, not in any document,
/// so no `.. noqa:` should be able to silence it, and every reference into
/// the inventory would otherwise break at once for a reason the page cannot
/// show.
pub(super) fn read_external_inventories(
    declared: Vec<DeclaredInventory>,
) -> Result<(Vec<ExternalInventory>, Vec<BuildWarning>)> {
    let mut inventories: Vec<ExternalInventory> = Vec::new();
    let mut warnings = Vec::new();
    for DeclaredInventory {
        name,
        base_url,
        path,
        bytes,
    } in declared
    {
        let name = InventoryName::new(&name)
            .with_context(|| format!("Invalid name for inventory '{path}'"))?;
        if inventories.iter().any(|existing| existing.name == name) {
            bail!("Inventory name '{name}' is declared twice; every inventory needs its own name");
        }
        let read =
            read_inventory(&bytes).with_context(|| format!("Error reading inventory '{path}'"))?;
        warnings.extend(
            read.malformed_lines
                .iter()
                .map(|malformed| malformed_line_warning(&path, malformed)),
        );
        inventories.push(ExternalInventory::new(name, base_url, read.inventory));
    }
    Ok((inventories, warnings))
}

/// The warning for one inventory line Sphinx would have skipped.
fn malformed_line_warning(path: &str, malformed: &MalformedLine) -> BuildWarning {
    BuildWarning {
        location: WarningLocation {
            position: Some(WarningPosition {
                line: malformed.line,
                column: None,
            }),
            ..WarningLocation::file(path)
        },
        code: None,
        message: format!("{}: `{}`", malformed.reason, malformed.text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_entity::EntitySchema;

    /// One document's AST as the `index` subcommand receives it.
    fn ast_json(path: &str, nodes_json: &str) -> String {
        format!(r#"{{"path":"{path}","nodes":[{nodes_json}]}}"#)
    }

    /// A toctree naming one document, its entry spanning source line 3.
    fn toctree_json(docname: &str) -> String {
        format!(
            r#"{{"Directive":{{"directive":{{"Toctree":{{"entries":[{{"Document":{{"title":null,"docname":"{docname}","span":{{"start":{{"line":3,"column":4}},"end":{{"line":3,"column":9}}}}}}}}],"options":{{}}}}}}}}}}"#
        )
    }

    #[test]
    fn test_process_index_warns_about_an_entry_naming_no_document() {
        // Given — a project-wide problem no single parse could see.
        let docs = vec![ast_json("index.rst", &toctree_json("missing"))];

        // When
        let indexed = process_index(
            &docs,
            &analyzer::IndexSettings::new("index"),
            &EntitySchema::empty(),
            SiteInputs::default(),
        )
        .unwrap();

        // Then
        assert_eq!(indexed.warnings.len(), 1, "{:?}", indexed.warnings);
        assert!(
            indexed.warnings[0]
                .to_string()
                .contains("toctree.missing-document"),
            "{:?}",
            indexed.warnings
        );
        assert!(
            indexed.warnings[0]
                .to_string()
                .starts_with("warning: index.rst:")
        );
    }

    #[test]
    fn test_process_index_honours_a_noqa_suppression() {
        // Given — the same document, with the code suppressed in it. The
        // problem is found project-wide but excused by a comment the parser
        // recorded, which is why suppressions travel on the AST.
        let docs = vec![format!(
            r#"{{"path":"index.rst","nodes":[{}],"suppressions":[{{"start_line":1,"end_line":9999,"codes":"All"}}]}}"#,
            toctree_json("missing")
        )];

        // When
        let indexed = process_index(
            &docs,
            &analyzer::IndexSettings::new("index"),
            &EntitySchema::empty(),
            SiteInputs::default(),
        )
        .unwrap();

        // Then
        assert!(indexed.warnings.is_empty(), "{:?}", indexed.warnings);
    }

    #[test]
    fn test_process_index_shows_where_a_document_of_another_module_is_but_in_the_index() {
        // Given
        let args = ["--repository", "_external/extdocs/", "external/extdocs+/"];
        let shown = ShownPaths::from_args(&args.map(str::to_string)).unwrap();
        let docs = vec![
            ast_json("index.rst", ""),
            ast_json("_external/extdocs/a.rst", ""),
        ];

        // When
        let indexed = process_index(
            &docs,
            &analyzer::IndexSettings::new("index"),
            &EntitySchema::empty(),
            SiteInputs {
                shown,
                ..SiteInputs::default()
            },
        )
        .unwrap();

        // Then
        let warning = indexed.warnings[0].to_string();
        let expected = "warning: external/extdocs+/a.rst: toctree.orphan-document: \
                        Document 'external/extdocs+/a.rst' is in no toctree";
        assert!(warning.starts_with(expected), "{warning}");
        assert!(indexed.json.contains("_external/extdocs/a"));
        assert!(!indexed.json.contains("extdocs+"), "{}", indexed.json);
    }

    #[test]
    fn test_process_index_refuses_an_inventory_called_as_a_namespace() {
        // Given
        let docs = vec![
            ast_json("index.rst", ""),
            r#"{"path":"a.rst","nodes":[],"namespace":"extdocs"}"#.to_string(),
        ];
        let with_inventory = |name: &str| {
            let inventory = ExternalInventory::new(
                InventoryName::new(name).unwrap(),
                "https://example.com/".to_string(),
                rinx_inventory::Inventory {
                    project: String::new(),
                    version: String::new(),
                    entries: Vec::new(),
                },
            );
            process_index(
                &docs,
                &analyzer::IndexSettings::new("index"),
                &EntitySchema::empty(),
                SiteInputs {
                    external_inventories: vec![inventory],
                    ..SiteInputs::default()
                },
            )
        };

        // When
        let shared = with_inventory("extdocs").err().expect("one name for two");

        // Then
        assert!(
            shared
                .to_string()
                .starts_with("'extdocs' is the name of an inventory and the namespace of 'a.rst'"),
            "{shared}"
        );
        assert!(with_inventory("other").is_ok());
    }

    #[test]
    fn test_process_index_allows_a_label_in_each_of_two_namespaces_unless_listed() {
        // Given
        let document = |path: &str, of: &str| {
            let text = ".. _x:\n\nA\n=\n";
            let mut document =
                rinx_parser::parse(path, text, &rinx_parser::ParseCtx::default()).document;
            document.namespace = ast::Namespace::try_from(of.to_string()).unwrap();
            serde_json::to_string(&document).unwrap()
        };
        let docs = [document("index.rst", "a"), document("b.rst", "b")];

        for (listed, duplicates) in [(&[][..], 0), (&["std:label"], 2)] {
            // When
            let entries = listed.iter().map(|raw: &&str| {
                UnprefixedEntry::try_from((*raw).to_string()).expect("a type of an entry")
            });
            let indexed = process_index(
                &docs,
                &analyzer::IndexSettings::new("index"),
                &EntitySchema::empty(),
                SiteInputs {
                    unprefixed_types: entries.collect(),
                    ..SiteInputs::default()
                },
            )
            .unwrap();

            // Then
            let warnings = indexed.warnings.iter().map(ToString::to_string);
            let found = warnings.filter(|it| it.contains("duplicate")).count();
            assert_eq!(found, duplicates, "{:?}", indexed.warnings);
        }
    }

    #[test]
    fn test_process_index_refuses_two_documents_of_one_name() {
        // Given
        let docs = vec![ast_json("a.rst", ""), ast_json("a.md", "")];

        // When
        let indexed = process_index(
            &docs,
            &analyzer::IndexSettings::new("index"),
            &EntitySchema::empty(),
            SiteInputs::default(),
        );

        // Then
        let message = indexed
            .err()
            .expect("one page for two documents")
            .to_string();
        assert!(
            message.contains(
                "error: a.md: document.duplicate-name: Documents 'a.md' and 'a.rst' would both \
                 be written to 'a.html'"
            ),
            "{message}"
        );
        assert!(message.contains("error: a.rst: "), "{message}");
    }

    #[test]
    fn test_refuse_failures_accepts_a_site_without_any() {
        // When / Then
        assert!(refuse_failures(&[], &ShownPaths::default()).is_ok());
    }

    #[test]
    fn test_process_index_warns_about_an_orphan_document() {
        // Given
        let docs = vec![
            ast_json("index.rst", &toctree_json("a")),
            ast_json("a.rst", ""),
            ast_json("stray.rst", ""),
        ];

        // When
        let indexed = process_index(
            &docs,
            &analyzer::IndexSettings::new("index"),
            &EntitySchema::empty(),
            SiteInputs::default(),
        )
        .unwrap();

        // Then
        assert_eq!(indexed.warnings.len(), 1, "{:?}", indexed.warnings);
        assert!(
            indexed.warnings[0]
                .to_string()
                .contains("toctree.orphan-document")
        );
        assert!(indexed.warnings[0].to_string().contains("stray.rst"));
    }

    #[test]
    fn test_process_index_is_quiet_for_a_well_formed_project() {
        // Given
        let docs = vec![
            ast_json("index.rst", &toctree_json("a")),
            ast_json("a.rst", ""),
        ];

        // When
        let indexed = process_index(
            &docs,
            &analyzer::IndexSettings::new("index"),
            &EntitySchema::empty(),
            SiteInputs::default(),
        )
        .unwrap();

        // Then
        assert!(indexed.warnings.is_empty(), "{:?}", indexed.warnings);
    }

    #[test]
    fn test_process_index_returns_serialized_project_index() {
        // Given
        let docs = vec![
            r#"{"path":"test.rst","nodes":[{"Heading":{"level":1,"text":[{"Text":"Title"}]}}]}"#
                .to_string(),
        ];

        // When
        let index = process_index(
            &docs,
            &analyzer::IndexSettings::new("index"),
            &EntitySchema::empty(),
            SiteInputs::default(),
        )
        .unwrap()
        .json;

        // Then
        assert_eq!(
            index,
            r#"{"names":{"":{"targets":{},"target_titles":{},"target_anchors":{},"target_aliases":{},"numref_targets":{},"glossary_terms":{},"domain_objects":{},"modules":{},"equations":{}}},"document_titles":{"test.rst":"Title"},"documents":["test.rst"],"toctrees":{},"root_documents":["test.rst"],"page_order":["test.rst"],"section_numbers":{},"document_outlines":{},"genindex_entries":[],"genindex_redirects":[],"numbering_steps":{},"element_numbers":{},"sectnum":{},"entities":{},"entity_backlinks":{},"entity_updates":[],"entity_update_history":{},"external_inventories":[],"domain_indices":[],"search":false}"#
        );
    }

    /// An inventory file listing one Python class.
    fn declared(name: &str) -> DeclaredInventory {
        let inventory = rinx_inventory::Inventory {
            project: "Python".to_string(),
            version: "3.12".to_string(),
            entries: vec![rinx_inventory::InventoryEntry {
                name: "dict".to_string(),
                entry_type: rinx_inventory::EntryType::new("py:class").unwrap(),
                priority: 1,
                uri: "library/stdtypes.html#dict".to_string(),
                display_name: None,
            }],
        };
        DeclaredInventory {
            name: name.to_string(),
            base_url: "https://docs.python.org/3/".to_string(),
            path: format!("{name}.inv"),
            bytes: rinx_inventory::write_inventory(&inventory),
        }
    }

    #[test]
    fn test_read_external_inventories_keeps_declaration_order() {
        // Given
        let declared = vec![declared("python"), declared("numpy")];

        // When
        let (inventories, warnings) = read_external_inventories(declared).unwrap();

        // Then
        let names: Vec<&str> = inventories.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["python", "numpy"]);
        assert!(inventories[0].lookup("py:class", "dict").is_some());
        assert!(warnings.is_empty());
    }

    #[test]
    fn test_read_external_inventories_refuses_a_repeated_name() {
        // Given
        let declared = vec![declared("python"), declared("python")];

        // When
        let result = read_external_inventories(declared);

        // Then
        let message = format!("{:#}", result.unwrap_err());
        assert!(message.contains("'python' is declared twice"), "{message}");
    }

    #[test]
    fn test_read_external_inventories_refuses_an_invalid_name() {
        // Given
        let declared = vec![declared("py:thon")];

        // When
        let result = read_external_inventories(declared);

        // Then
        let message = format!("{:#}", result.unwrap_err());
        assert!(message.contains("py:thon.inv"), "{message}");
    }

    #[test]
    fn test_read_external_inventories_refuses_a_file_that_is_no_inventory() {
        // Given
        let mut not_an_inventory = declared("python");
        not_an_inventory.bytes = b"<html>404</html>\n".to_vec();

        // When
        let result = read_external_inventories(vec![not_an_inventory]);

        // Then
        let message = format!("{:#}", result.unwrap_err());
        assert!(message.contains("python.inv"), "{message}");
        assert!(message.contains("not a Sphinx inventory"), "{message}");
    }

    #[test]
    fn test_malformed_line_warning_names_file_line_and_text() {
        // Given
        let malformed = MalformedLine {
            line: 6,
            text: "garbage".to_string(),
            reason: "not five fields",
        };

        // When
        let warning = malformed_line_warning("python.inv", &malformed).to_string();

        // Then
        assert_eq!(warning, "warning: python.inv:6: not five fields: `garbage`");
    }

    #[test]
    fn test_process_index_stores_the_external_inventories() {
        // Given
        let (inventories, _) = read_external_inventories(vec![declared("python")]).unwrap();

        // When
        let indexed = process_index(
            &[],
            &analyzer::IndexSettings::new("index"),
            &EntitySchema::empty(),
            SiteInputs {
                external_inventories: inventories,
                ..SiteInputs::default()
            },
        )
        .unwrap();

        // Then
        let index: rinx_index::ProjectIndex = serde_json::from_str(&indexed.json).unwrap();
        assert_eq!(index.external_inventories.len(), 1);
    }

    /// The inputs of a site that lists `unprefixed` and links into Python.
    fn listing(unprefixed: &[&str]) -> SiteInputs {
        let (external_inventories, _) =
            read_external_inventories(vec![declared("python")]).unwrap();
        let entry = |raw: &&str| UnprefixedEntry::try_from((*raw).to_string()).unwrap();
        SiteInputs {
            external_inventories,
            unprefixed_types: unprefixed.iter().map(entry).collect(),
            ..SiteInputs::default()
        }
    }

    #[test]
    fn test_process_index_keeps_what_a_reference_lacking_its_prefix_named() {
        // Given
        let doc = linking_json(&[r#"{"name":"dict"}"#]);

        // When
        let [unlisted, listed] =
            [&[][..], &["py"]].map(|types| index_with(std::slice::from_ref(&doc), listing(types)));

        // Then — a render says that `dict` is there, as the type to list
        let inventory = &unlisted.external_inventories[0];
        assert!(inventory.lookup("py:class", "dict").is_some());
        assert_eq!(listed.external_inventories, unlisted.external_inventories);
        assert!(listed.unprefixed_types.allows("py:class"));
        assert!(!unlisted.unprefixed_types.allows("py:class"));
    }

    #[test]
    fn test_process_index_refuses_a_type_that_there_is_not() {
        // When
        let settings = analyzer::IndexSettings::new("index");
        let schema = EntitySchema::empty();
        let refused = process_index(&[], &settings, &schema, listing(&["py", "entity:req"]));

        // Then
        let error = refused.err().expect("an error").to_string();
        assert!(error.contains("unprefixed_types: 'entity:req'"), "{error}");
    }

    #[test]
    fn test_process_index_stores_the_domain_indices() {
        // Given / When
        let indexed = process_index(
            &[],
            &analyzer::IndexSettings::new("index"),
            &EntitySchema::empty(),
            SiteInputs {
                domain_indices: [DomainIndex::PyModindex].into(),
                ..SiteInputs::default()
            },
        )
        .unwrap();

        // Then — every later phase reads the setting from here
        let index: rinx_index::ProjectIndex = serde_json::from_str(&indexed.json).unwrap();
        assert_eq!(
            index.domain_indices,
            BTreeSet::from([DomainIndex::PyModindex])
        );
    }

    /// The document `a.md` linking to `targets`, each as JSON.
    fn linking_json(targets: &[&str]) -> String {
        let links: Vec<String> = targets
            .iter()
            .map(|target| format!(r#"{{"MarkdownLink":{{"text":[],"target":{target}}}}}"#))
            .collect();
        ast_json(
            "a.md",
            &format!(r#"{{"Paragraph":{{"content":[{}]}}}}"#, links.join(",")),
        )
    }

    /// The index of `docs` in a site with `site`.
    fn index_with(docs: &[String], site: SiteInputs) -> rinx_index::ProjectIndex {
        let settings = analyzer::IndexSettings::new("index");
        let indexed = process_index(docs, &settings, &EntitySchema::empty(), site).unwrap();
        serde_json::from_str(&indexed.json).unwrap()
    }

    #[test]
    fn test_process_index_stores_the_downloads_a_markdown_link_names() {
        // Given
        let doc = linking_json(&[
            r#"{"path":{"path":"linked.txt"}}"#,
            r#"{"path":{"path":"undeclared.txt"}}"#,
        ]);
        let downloads = ["linked.txt", "other.txt"].map(String::from).into();

        // When
        let index = index_with(
            &[doc],
            SiteInputs {
                downloads,
                ..SiteInputs::default()
            },
        );

        // Then
        assert_eq!(index.linked_files, ["linked.txt".to_string()].into());
    }

    #[test]
    fn test_process_index_keeps_what_a_markdown_link_may_find_in_an_inventory() {
        // Given
        let targets = [
            r#"{"name":"dict"}"#,
            r#"{"path":{"path":"dict"}}"#,
            r#"{"inventory":{"inventory":"python","name":"di*"}}"#,
        ];

        for target in targets {
            let (inventories, _) = read_external_inventories(vec![declared("python")]).unwrap();

            // When
            let index = index_with(
                &[linking_json(&[target])],
                SiteInputs {
                    external_inventories: inventories,
                    ..SiteInputs::default()
                },
            );

            // Then
            let kept = index.external_inventories[0].lookup("py:class", "dict");
            assert!(kept.is_some(), "{target}");
        }
    }

    #[test]
    fn test_process_index_stores_whether_the_site_has_search() {
        // Given / When
        let indexed = process_index(
            &[],
            &analyzer::IndexSettings::new("index"),
            &EntitySchema::empty(),
            SiteInputs {
                search: true,
                ..SiteInputs::default()
            },
        )
        .unwrap();

        // Then
        let index: rinx_index::ProjectIndex = serde_json::from_str(&indexed.json).unwrap();
        assert!(index.search);
    }

    #[test]
    fn test_process_index_keeps_only_the_external_targets_a_document_names() {
        // Given — an inventory listing `dict`, and a document naming nothing
        let (inventories, _) = read_external_inventories(vec![declared("python")]).unwrap();
        let docs = vec![ast_json("a.rst", "")];

        // When
        let indexed = process_index(
            &docs,
            &analyzer::IndexSettings::new("index"),
            &EntitySchema::empty(),
            SiteInputs {
                external_inventories: inventories,
                ..SiteInputs::default()
            },
        )
        .unwrap();

        // Then
        let index: rinx_index::ProjectIndex = serde_json::from_str(&indexed.json).unwrap();
        assert!(
            index.external_inventories[0]
                .lookup("py:class", "dict")
                .is_none()
        );
    }
}
