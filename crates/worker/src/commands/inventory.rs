//! The `inventory` subcommand: writes the site's `objects.inv`, so other
//! documentation sites — Sphinx or rinx — can link into it.
//!
//! The inventory is a projection of the [`ProjectIndex`] and nothing more:
//! what it lists and where each is comes from [`super::site_targets`], so an
//! entry cannot point somewhere a page's own link would not.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use anyhow::{Context, Result};
use rinx_ast::{Namespace, ObjectType, PyObjectType, TargetName};
use rinx_index::{LABEL_TYPE, ProjectIndex};
use rinx_inventory::{EntryType, Inventory, InventoryEntry, write_inventory};
use rinx_renderer::config;

use super::artifact_json::read_artifact;
use super::cli_args::flag_value;
use super::site_targets::{document_paths, objects, page_uri, terms};

/// Sphinx's priority for an entry search should not list (every `std`
/// entry but an option).
const HIDDEN_FROM_SEARCH: i32 = -1;
/// Sphinx's priority for an important entry — it gives a module this.
const IMPORTANT: i32 = 0;
/// Sphinx's default priority.
const DEFAULT: i32 = 1;

pub(super) fn process_inventory(index_json: &str, config: &config::SiteConfig) -> Result<Vec<u8>> {
    let index: ProjectIndex = read_artifact(index_json, "Project Index")?;
    Ok(write_inventory(&build_inventory(
        &index,
        &config.project,
        &config.version,
    )))
}

pub(crate) fn cmd_inventory(args: &[String]) -> Result<()> {
    let index_path = flag_value(args, "--index")?;
    let output = flag_value(args, "--output")?;
    let config_path = flag_value(args, "--config")?;

    let index_json =
        fs::read_to_string(&index_path).with_context(|| format!("Error reading '{index_path}'"))?;
    let config_str = fs::read_to_string(&config_path)
        .with_context(|| format!("Error reading config '{config_path}'"))?;
    let site_config: config::SiteConfig = toml::from_str(&config_str)
        .with_context(|| format!("Error parsing config '{config_path}'"))?;

    let bytes = process_inventory(&index_json, &site_config)?;
    fs::write(&output, bytes).with_context(|| format!("Error writing '{output}'"))?;
    Ok(())
}

/// Every target the site defines, as Sphinx would list it, the pages it writes
/// besides its documents' among them.
fn build_inventory(index: &ProjectIndex, project: &str, version: &str) -> Inventory {
    let mut entries = document_entries(index);
    entries.extend(label_entries(index));
    entries.extend(term_entries(index));
    entries.extend(domain_object_entries(index));
    entries.extend(special_page_entries(index));
    Inventory {
        project: project.to_string(),
        version: version.to_string(),
        entries,
    }
}

/// One `std:doc` per page, named by its extensionless path and showing its
/// title — the entry an external `` :doc: `` resolves against. A page with no
/// title is listed too, since a `:doc:` reaches one.
fn document_entries(index: &ProjectIndex) -> Vec<InventoryEntry> {
    document_paths(index)
        .into_iter()
        .map(|doc_path| InventoryEntry {
            name: docname(doc_path),
            entry_type: entry_type("std:doc"),
            priority: HIDDEN_FROM_SEARCH,
            uri: page_uri(doc_path),
            display_name: index.document_titles.get(doc_path).cloned(),
        })
        .collect()
}

/// One `std:label` per internal target, showing the title a bare `:ref:`
/// shows. Unlike Sphinx, a label with no title is listed too (showing its
/// name): a `:name:`d directive is still worth linking to from another site,
/// and the author of that link can always give it a title. An external
/// target names someone else's page, and the index never holds one, so there
/// is nothing of it to list.
///
/// A label is listed under its own name. If several namespaces have it, that is
/// the site's own one ([`ProjectIndex::site_namespace`]), and the others' are
/// listed with their prefix, as `extdocs:installation`: what the same project
/// writes for it, so that another one finds it by `site:extdocs:installation`. A
/// contested label is none to link to, but is still there to tell others apart.
fn label_entries(index: &ProjectIndex) -> Vec<InventoryEntry> {
    let site = index.site_namespace();
    let definers = namespaces_of_labels(index, &site);
    let mut listed = BTreeMap::new();
    let mut prefixed = Vec::new();
    for (namespace, _) in index.names_by_namespace() {
        for label in index.names_seen_from(namespace).own_labels() {
            let name = label.name().as_str();
            let others = &definers[label.name()];
            let entry = |name: &str| InventoryEntry {
                name: name.to_string(),
                entry_type: entry_type(LABEL_TYPE),
                priority: HIDDEN_FROM_SEARCH,
                uri: format!("{}#{}", page_uri(label.doc_path()), label.anchor()),
                display_name: label.title().map(str::to_string),
            };
            if *namespace == site || others.len() == 1 {
                listed.insert(name.to_string(), entry(name));
            } else if let Some(prefix) = namespace.name() {
                prefixed.push(entry(&format!("{prefix}:{name}")));
            } else if !others.contains(&site) {
                listed.insert(name.to_string(), entry(name));
            }
            // What is left has neither a prefix nor the name for itself.
        }
    }
    // A label that is written like a name with a prefix is found before it here,
    // too.
    for entry in prefixed {
        listed.entry(entry.name.clone()).or_insert(entry);
    }
    listed.into_values().collect()
}

/// The namespaces that define each label, `site` among them for the pages that
/// have one and no document.
fn namespaces_of_labels<'a>(
    index: &'a ProjectIndex,
    site: &'a Namespace,
) -> BTreeMap<TargetName, BTreeSet<&'a Namespace>> {
    let mut definers: BTreeMap<TargetName, BTreeSet<&Namespace>> = BTreeMap::new();
    for (namespace, _) in index.names_by_namespace() {
        let names = index.names_seen_from(namespace);
        let defined = names.own_labels().map(|label| label.name().clone());
        let contested = names.own_contested_labels().map(|(name, _)| name.clone());
        for name in defined.chain(contested) {
            definers.entry(name).or_default().insert(namespace);
        }
    }
    for (label, _) in index.names_seen_from(site).special_pages() {
        let name = TargetName::new(label);
        definers.entry(name).or_default().insert(site);
    }
    definers
}

/// One `std:term` per glossary term.
fn term_entries(index: &ProjectIndex) -> Vec<InventoryEntry> {
    terms(index)
        .map(|term| InventoryEntry {
            name: term.name.to_string(),
            entry_type: entry_type("std:term"),
            priority: HIDDEN_FROM_SEARCH,
            uri: term.uri(),
            display_name: None,
        })
        .collect()
}

/// One entry per domain object and `.. option::`.
fn domain_object_entries(index: &ProjectIndex) -> Vec<InventoryEntry> {
    objects(index)
        .map(|(object_type, object)| InventoryEntry {
            name: object.name.to_string(),
            entry_type: entry_type(&object_type.domain_qualified_str()),
            priority: domain_object_priority(object_type),
            uri: object.uri(),
            display_name: None,
        })
        .collect()
}

/// Sphinx ranks a module above everything else a domain defines.
fn domain_object_priority(object_type: ObjectType) -> i32 {
    match object_type {
        ObjectType::Py(PyObjectType::Module) => IMPORTANT,
        _ => DEFAULT,
    }
}

/// One `std:label` per page the site writes that no document is, as Sphinx
/// lists its own — unless a document defines the label, which is then listed
/// in its place: `special_page` is what this site's `:ref:` asks too.
fn special_page_entries(index: &ProjectIndex) -> Vec<InventoryEntry> {
    index
        .names_seen_from(&index.site_namespace())
        .special_pages()
        .map(|(label, page)| InventoryEntry {
            name: label.to_string(),
            entry_type: entry_type("std:label"),
            priority: HIDDEN_FROM_SEARCH,
            uri: page.path.to_string(),
            display_name: Some(page.title.to_string()),
        })
        .collect()
}

/// A document path without its source extension, which is what Sphinx calls
/// a docname.
fn docname(doc_path: &str) -> String {
    rinx_ast::SourceFormat::docname(doc_path).to_string()
}

/// One of the fixed `domain:role` types this module writes.
fn entry_type(raw: &str) -> EntryType {
    EntryType::new(raw).expect("every entry type written here is a `domain:role` pair")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::names_mut;
    use rinx_ast::{CObjectType, StdObjectType, TermName};
    use rinx_index::{DomainIndex, TermLocation};
    use rinx_inventory::read_inventory;

    fn find<'a>(inventory: &'a Inventory, entry_type: &str, name: &str) -> &'a InventoryEntry {
        inventory
            .entries
            .iter()
            .find(|entry| entry.entry_type.as_str() == entry_type && entry.name == name)
            .unwrap_or_else(|| panic!("no {entry_type} {name} in {inventory:#?}"))
    }

    #[test]
    fn test_build_inventory_lists_a_document_with_its_title() {
        // Given
        let mut index = ProjectIndex::default();
        index
            .document_titles
            .insert("guide/install.rst".to_string(), "Installing".to_string());

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then
        let entry = find(&inventory, "std:doc", "guide/install");
        assert_eq!(entry.uri, "guide/install.html");
        assert_eq!(entry.display_name.as_deref(), Some("Installing"));
        assert_eq!(entry.priority, -1);
    }

    #[test]
    fn test_build_inventory_lists_an_untitled_document_once() {
        // Given — in page order but without a title
        let index = ProjectIndex {
            page_order: vec!["notes.rst".to_string()],
            ..ProjectIndex::default()
        };

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then
        let docs: Vec<_> = inventory
            .entries
            .iter()
            .filter(|entry| entry.entry_type.as_str() == "std:doc")
            .collect();
        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].display_name, None);
    }

    #[test]
    fn test_build_inventory_lists_an_orphan_without_a_title() {
        // Given — a document no toctree reaches and no heading names
        let mut index = ProjectIndex::default();
        index.documents.insert("scratch.rst".to_string());

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then
        let entry = find(&inventory, "std:doc", "scratch");
        assert_eq!(entry.uri, "scratch.html");
        assert_eq!(entry.display_name, None);
    }

    #[test]
    fn test_build_inventory_lists_a_label_with_its_section_title() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("install"), "guide.rst".to_string());
        names_mut(&mut index)
            .target_titles
            .insert(TargetName::new("install"), "Installing".to_string());

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then
        let entry = find(&inventory, "std:label", "install");
        assert_eq!(entry.uri, "guide.html#install");
        assert_eq!(entry.display_name.as_deref(), Some("Installing"));
    }

    /// The index of `labels`, each a namespace, a document and a label in it.
    fn labels_in(labels: &[(&str, &str, &str)]) -> ProjectIndex {
        let mut index = ProjectIndex::default();
        for (of, doc_path, label) in labels {
            let namespace = Namespace::try_from((*of).to_string()).unwrap();
            let mut names = rinx_index::DefinedNames::default();
            let name = TargetName::new(label);
            names.targets.insert(name, (*doc_path).to_string());
            let mut part = ProjectIndex::default();
            part.documents.insert((*doc_path).to_string());
            part.define_names(doc_path, &namespace, names);
            index.merge(part);
        }
        index
    }

    #[test]
    fn test_label_entries_keeps_the_name_of_the_site_where_several_have_it() {
        // Given — `contested` twice in `ext`, and a label written like a prefix
        let mut index = labels_in(&[
            ("main", "index.rst", "both"),
            ("main", "index.rst", "contested"),
            ("main", "index.rst", "ext:literal"),
            ("main", "index.rst", "literal"),
            ("ext", "_external/ext/a.rst", "both"),
            ("ext", "_external/ext/a.rst", "contested"),
            ("ext", "_external/ext/b.rst", "contested"),
            ("ext", "_external/ext/a.rst", "only-ext"),
            ("ext", "_external/ext/a.rst", "literal"),
            ("ext", "_external/ext/a.rst", "genindex"),
            ("", "_external/bare/c.rst", "both"),
            ("", "_external/bare/c.rst", "only-bare"),
            ("", "_external/bare/c.rst", "only-ext-2"),
            ("ext", "_external/ext/a.rst", "only-ext-2"),
        ]);
        index.site_module = rinx_ast::ModuleName::new("main").ok().into();

        // When
        let mut entries = label_entries(&index);
        entries.extend(special_page_entries(&index));

        // Then
        let listed: Vec<_> = entries
            .iter()
            .map(|entry| (entry.name.as_str(), entry.uri.as_str()))
            .collect();
        assert_eq!(
            listed,
            [
                ("both", "index.html#both"),
                ("contested", "index.html#contested"),
                ("ext:both", "_external/ext/a.html#both"),
                ("ext:genindex", "_external/ext/a.html#genindex"),
                ("ext:literal", "index.html#ext:literal"),
                ("ext:only-ext-2", "_external/ext/a.html#only-ext-2"),
                ("literal", "index.html#literal"),
                ("only-bare", "_external/bare/c.html#only-bare"),
                ("only-ext", "_external/ext/a.html#only-ext"),
                ("only-ext-2", "_external/bare/c.html#only-ext-2"),
                ("genindex", "genindex.html"),
            ]
        );
    }

    #[test]
    fn test_label_entries_of_a_project_with_one_namespace_have_no_prefix() {
        // Given — another namespace than the name of the module
        let mut index = labels_in(&[("docs", "index.rst", "x"), ("docs", "a.rst", "y")]);
        index.site_module = rinx_ast::ModuleName::new("main").ok().into();

        // When
        let entries = label_entries(&index);

        // Then
        let listed: Vec<_> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(listed, ["x", "y"]);
    }

    #[test]
    fn test_build_inventory_lists_a_label_at_its_recorded_anchor() {
        // Given — an entity, whose anchor is not its name
        let mut index = ProjectIndex::default();
        names_mut(&mut index)
            .targets
            .insert(TargetName::new("REQ_001"), "reqs.rst".to_string());
        names_mut(&mut index)
            .target_anchors
            .insert(TargetName::new("REQ_001"), "entity-REQ_001".to_string());

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then
        let entry = find(&inventory, "std:label", "req_001");
        assert_eq!(entry.uri, "reqs.html#entity-REQ_001");
    }

    #[test]
    fn test_build_inventory_lists_an_entity_with_what_a_role_shows() {
        // Given
        let schema = rinx_entity::load_schema(
            "[[entity_type]]\nname = \"req\"\nargument = { fields = [\"title\"] }\n\
             [[entity_type.attribute]]\nname = \"title\"\ntype = \"string\"\n",
            &rinx_entity::NoReservedNames,
        )
        .expect("a schema");
        let ctx = rinx_parser::ParseCtx::default().with_schema(&schema);
        let text = ".. req:: The lid\n   :id: REQ_A\n\n.. req::\n   :id: REQ_B\n";
        let document = rinx_parser::parse("reqs.rst", text, &ctx).document;
        let index = rinx_analyzer::build_project_index(&[document], "reqs", &schema);

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then
        for (name, expected) in [("req_a", "The lid"), ("req_b", "REQ_B")] {
            let entry = find(&inventory, "std:label", name);
            assert_eq!(entry.display_name.as_deref(), Some(expected));
        }
    }

    #[test]
    fn test_build_inventory_lists_a_term_at_its_glossary_anchor() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).glossary_terms.insert(
            TermName::new("GIL"),
            TermLocation::new("glossary.rst", "term-GIL"),
        );

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then
        let entry = find(&inventory, "std:term", "GIL");
        assert_eq!(entry.uri, "glossary.html#term-GIL");
    }

    #[test]
    fn test_build_inventory_lists_a_domain_object_under_its_written_spelling() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            ObjectType::Py(PyObjectType::Class),
            "pkg.Greeter",
            "api.rst",
        );

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then
        let entry = find(&inventory, "py:class", "pkg.Greeter");
        assert_eq!(entry.uri, "api.html#py:class:pkg.Greeter");
        assert_eq!(entry.priority, 1);
    }

    #[test]
    fn test_build_inventory_lists_names_differing_only_in_case_apart() {
        // Given — CPython's `PyObject_MALLOC` macro and `PyObject_Malloc` function
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            ObjectType::C(CObjectType::Macro),
            "PyObject_MALLOC",
            "c-api/allocation.rst",
        );
        names_mut(&mut index).insert_domain_object(
            ObjectType::C(CObjectType::Function),
            "PyObject_Malloc",
            "c-api/memory.rst",
        );

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then — each under its own spelling and anchor
        assert_eq!(
            find(&inventory, "c:macro", "PyObject_MALLOC").uri,
            "c-api/allocation.html#c:macro:PyObject_MALLOC"
        );
        assert_eq!(
            find(&inventory, "c:function", "PyObject_Malloc").uri,
            "c-api/memory.html#c:function:PyObject_Malloc"
        );
    }

    #[test]
    fn test_build_inventory_lists_one_entry_per_object_type_of_a_name() {
        // Given — a C function and macro sharing a name
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            ObjectType::C(CObjectType::Function),
            "add",
            "c.rst",
        );
        names_mut(&mut index).insert_domain_object(
            ObjectType::C(CObjectType::Macro),
            "add",
            "c.rst",
        );

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then
        find(&inventory, "c:function", "add");
        find(&inventory, "c:macro", "add");
    }

    #[test]
    fn test_build_inventory_lists_an_option_as_a_cmdoption() {
        // Given
        let mut index = ProjectIndex::default();
        names_mut(&mut index).insert_domain_object(
            ObjectType::Std(StdObjectType::Cmdoption),
            "--verbose",
            "cli.rst",
        );

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then
        let entry = find(&inventory, "std:cmdoption", "--verbose");
        assert_eq!(entry.uri, "cli.html#std:cmdoption:--verbose");
    }

    #[test]
    fn test_build_inventory_always_lists_the_general_index() {
        // Given
        let index = ProjectIndex::default();

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then
        let entry = find(&inventory, "std:label", "genindex");
        assert_eq!(entry.uri, "genindex.html");
    }

    #[test]
    fn test_build_inventory_lists_both_module_index_labels_when_enabled() {
        // Given
        let index = ProjectIndex {
            domain_indices: [DomainIndex::PyModindex].into(),
            ..ProjectIndex::default()
        };

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then — as Sphinx 9.1's own `objects.inv` lists them
        let short = find(&inventory, "std:label", "modindex");
        assert_eq!(short.uri, "py-modindex.html");
        assert_eq!(short.display_name.as_deref(), Some("Module Index"));
        let long = find(&inventory, "std:label", "py-modindex");
        assert_eq!(long.uri, "py-modindex.html");
        assert_eq!(long.display_name.as_deref(), Some("Python Module Index"));
    }

    #[test]
    fn test_build_inventory_lists_no_module_index_when_the_site_writes_none() {
        // Given
        let index = ProjectIndex::default();

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then
        assert!(
            inventory
                .entries
                .iter()
                .all(|entry| !entry.name.contains("modindex"))
        );
    }

    #[test]
    fn test_build_inventory_lists_a_label_of_its_own_instead_of_a_special_page() {
        for name in ["genindex", "modindex", "py-modindex", "search"] {
            // Given — a site writing every special page, and a document
            // defining the label of one
            let mut index = ProjectIndex {
                search: true,
                domain_indices: [DomainIndex::PyModindex].into(),
                ..ProjectIndex::default()
            };
            names_mut(&mut index)
                .targets
                .insert(TargetName::new(name), "guide.rst".to_string());

            // When
            let inventory = build_inventory(&index, "Demo", "1.0");

            // Then — once, where a `:ref:` of this site leads
            let uris: Vec<&str> = inventory
                .entries
                .iter()
                .filter(|entry| entry.name == name)
                .map(|entry| entry.uri.as_str())
                .collect();
            assert_eq!(uris, [format!("guide.html#{name}")], "{name}");
        }
    }

    #[test]
    fn test_build_inventory_lists_a_special_page_whose_label_documents_contest() {
        // Given
        let mut index = ProjectIndex {
            search: true,
            ..ProjectIndex::default()
        };
        names_mut(&mut index).ambiguous_definitions.targets.insert(
            TargetName::new("search"),
            ["a.rst".to_string(), "b.rst".to_string()].into(),
        );

        // When
        let inventory = build_inventory(&index, "Demo", "1.0");

        // Then
        assert_eq!(find(&inventory, "std:label", "search").uri, "search.html");
    }

    #[test]
    fn test_domain_object_priority_ranks_a_module_first() {
        // Given / When / Then
        assert_eq!(
            domain_object_priority(ObjectType::Py(PyObjectType::Module)),
            0
        );
        assert_eq!(
            domain_object_priority(ObjectType::Py(PyObjectType::Function)),
            1
        );
    }

    #[test]
    fn test_docname_strips_the_source_extension() {
        // Given / When / Then
        assert_eq!(docname("guide/install.rst"), "guide/install");
        assert_eq!(docname("guide/usage.md"), "guide/usage");
    }

    #[test]
    fn test_build_inventory_lists_the_search_page_only_with_search() {
        // Given
        let with = ProjectIndex {
            search: true,
            ..ProjectIndex::default()
        };
        let without = ProjectIndex::default();

        // When
        let listed = build_inventory(&with, "Demo", "1.0");
        let unlisted = build_inventory(&without, "Demo", "1.0");

        // Then — as Sphinx's own `objects.inv` lists it
        let entry = find(&listed, "std:label", "search");
        assert_eq!(entry.uri, "search.html");
        assert_eq!(entry.display_name.as_deref(), Some("Search Page"));
        assert!(unlisted.entries.iter().all(|entry| entry.name != "search"));
    }

    #[test]
    fn test_process_inventory_writes_a_readable_file_with_the_config_metadata() {
        // Given
        let index_json = r#"{"names":{},"document_titles":{"index.rst":"Home"}}"#;
        let config: config::SiteConfig =
            toml::from_str("project = \"Demo\"\nversion = \"2.0\"\n").unwrap();

        // When
        let bytes = process_inventory(index_json, &config).unwrap();

        // Then
        let read = read_inventory(&bytes).unwrap();
        assert_eq!(read.inventory.project, "Demo");
        assert_eq!(read.inventory.version, "2.0");
        assert!(
            read.inventory
                .entries
                .iter()
                .any(|entry| entry.name == "index")
        );
    }

    #[test]
    fn test_process_inventory_refuses_a_malformed_index() {
        // Given
        let config: config::SiteConfig = toml::from_str("project = \"Demo\"\n").unwrap();

        // When
        let result = process_inventory("not json", &config);

        // Then
        assert!(result.is_err());
    }
}
