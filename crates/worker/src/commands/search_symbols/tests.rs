use super::*;
use crate::test_support::names_mut;
use rinx_ast::{CObjectType, EntityId, ObjectName, PyObjectType, SectionId, StdObjectType};
use rinx_ast::{TargetName, TermName};
use rinx_index::{
    DocumentOutline, EntityRecord, GenIndexRedirect, GenIndexRedirectKind, TermLocation,
};
use serde_json::{Value, json};

const FUNCTION: ObjectType = ObjectType::Py(PyObjectType::Function);
const CLASS: ObjectType = ObjectType::Py(PyObjectType::Class);
const C_FUNCTION: ObjectType = ObjectType::C(CObjectType::Function);
const OPTION: ObjectType = ObjectType::Std(StdObjectType::Cmdoption);

/// An index of `documents`, each with its title, if any.
fn index_of(documents: &[(&str, Option<&str>)]) -> ProjectIndex {
    let mut index = ProjectIndex::default();
    for (doc_path, title) in documents {
        index.documents.insert((*doc_path).to_string());
        if let Some(title) = title {
            index
                .document_titles
                .insert((*doc_path).to_string(), (*title).to_string());
        }
    }
    index
}

fn section(title: &str, id: &str, children: Vec<OutlineSection>) -> OutlineSection {
    OutlineSection {
        title: title.to_string(),
        id: serde_json::from_value::<SectionId>(json!(id)).unwrap(),
        children,
    }
}

fn outline(index: &mut ProjectIndex, doc_path: &str, sections: Vec<OutlineSection>) {
    index.document_outlines.insert(
        doc_path.to_string(),
        DocumentOutline {
            sections,
            title_section: None,
            object_sections: Vec::new(),
        },
    );
}

fn index_entry(primary: &str, subentry: Option<&str>, anchor: &str) -> GenIndexEntry {
    GenIndexEntry {
        primary: primary.to_string(),
        subentry: subentry.map(str::to_string),
        index_key: None,
        main: false,
        doc_path: "a.rst".to_string(),
        anchor: anchor.to_string(),
    }
}

fn entity(index: &mut ProjectIndex, id: &str, type_name: &str, title: Option<&str>) {
    let record: EntityRecord = serde_json::from_value(json!({
        "type_name": type_name, "doc_path": "a.rst", "title": title,
    }))
    .unwrap();
    index.entities.insert(EntityId::new(id).unwrap(), record);
}

fn schema() -> EntitySchema {
    super::super::entity_schema::parse_entity_schema(
        "[[entity_type]]\nname = \"req\"\nlabel = \"Requirement\"\n",
        "entities.toml",
    )
    .unwrap()
}

/// What the file holds for `index`, as a reader of it sees it.
fn symbols(index: &ProjectIndex) -> Value {
    serde_json::to_value(build_search_symbols(index, &schema())).unwrap()
}

/// Each entry with its kind's label in place of the kind's position.
fn labelled(index: &ProjectIndex) -> Vec<(String, String, String)> {
    let symbols = symbols(index);
    let text = |value: &Value| value.as_str().unwrap().to_string();
    symbols["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let kind = usize::try_from(entry[1].as_u64().unwrap()).unwrap();
            (
                text(&symbols["kinds"][kind][0]),
                text(&entry[0]),
                text(&entry[3]),
            )
        })
        .collect()
}

fn row(kind: &str, name: &str, anchor: &str) -> (String, String, String) {
    (kind.to_string(), name.to_string(), anchor.to_string())
}

#[test]
fn test_process_search_symbols_writes_the_example_of_the_contract() {
    // Given — ADR-053 §3's example, one entry of each kind it shows
    let doc_path = "library/json.rst";
    let mut index = index_of(&[(doc_path, Some("json — JSON encoder and decoder"))]);
    names_mut(&mut index).glossary_terms.insert(
        TermName::new("JSON object"),
        TermLocation::new(doc_path, "term-JSON-object"),
    );
    names_mut(&mut index).insert_domain_object(FUNCTION, "json.dumps", doc_path);
    names_mut(&mut index).insert_domain_object(C_FUNCTION, "PyJSON_Dumps", doc_path);
    entity(&mut index, "REQ_001", "req", Some("Stop within 40 m"));
    for record in index.entities.values_mut() {
        record.doc_path = doc_path.to_string();
    }
    outline(
        &mut index,
        doc_path,
        vec![section("Basic Usage", "basic-usage", Vec::new())],
    );
    let index_json = serde_json::to_string(&index).unwrap();

    // When
    let script = process_search_symbols(&index_json, &schema()).unwrap();

    // Then
    assert_eq!(
        script,
        concat!(
            r#"rinxSearchSymbols({"version":1,"#,
            r#""kinds":[["term","title"],["function","name"],["C function","name"],"#,
            r#"["Requirement","name"],["section","title"]],"#,
            r#""pages":[["library/json.html","json — JSON encoder and decoder"]],"#,
            r#""entries":[["JSON object",0,0,"term-JSON-object"],"#,
            r#"["json.dumps",1,0,"py:function:json.dumps"],"#,
            r#"["PyJSON_Dumps",2,0,"c:function:PyJSON_Dumps"],"#,
            r#"["REQ_001",3,0,"entity-REQ_001","Stop within 40 m"],"#,
            r#"["Basic Usage",4,0,"basic-usage"]]});"#,
            "\n"
        )
    );
}

#[test]
fn test_process_search_symbols_writes_an_empty_project() {
    // Given / When
    let script = process_search_symbols(r#"{"names":{},"document_titles":{}}"#, &schema()).unwrap();

    // Then
    assert_eq!(
        script,
        "rinxSearchSymbols({\"version\":1,\"kinds\":[],\"pages\":[],\"entries\":[]});\n"
    );
}

#[test]
fn test_process_search_symbols_refuses_a_malformed_index() {
    // Given / When / Then
    assert!(process_search_symbols("not json", &schema()).is_err());
}

#[test]
fn test_script_safe_keeps_the_text_and_ends_no_script() {
    // Given
    let title = "</script><!-- \u{2028}\u{2029} ünï";
    let json = serde_json::to_string(title).unwrap();

    // When
    let safe = script_safe(&json);

    // Then
    assert!(!safe.contains(['<', '\u{2028}', '\u{2029}']), "{safe}");
    assert_eq!(serde_json::from_str::<String>(&safe).unwrap(), title);
}

#[test]
fn test_object_label_names_the_language_of_a_c_object_and_an_option() {
    // Given / When / Then
    assert_eq!(object_label(FUNCTION), "function");
    assert_eq!(object_label(C_FUNCTION), "C function");
    assert_eq!(object_label(OPTION), "option");
}

#[test]
fn test_label_of_an_entity_falls_back_to_the_name_of_its_type() {
    // Given
    let schema = schema();

    // When / Then — a type with a label, and one the schema does not have
    assert_eq!(EntryKind::Entity("req").label(&schema), "Requirement");
    assert_eq!(EntryKind::Entity("spec").label(&schema), "spec");
}

#[test]
fn test_style_matches_objects_and_entities_as_names() {
    // Given / When / Then
    for kind in [EntryKind::Object(CLASS), EntryKind::Entity("req")] {
        assert_eq!(kind.style(), MatchStyle::Name, "{kind:?}");
    }
    for kind in [EntryKind::Term, EntryKind::Section, EntryKind::IndexEntry] {
        assert_eq!(kind.style(), MatchStyle::Title, "{kind:?}");
    }
}

#[test]
fn test_kinds_are_listed_in_order_and_only_with_entries() {
    // Given
    let mut index = index_of(&[("a.rst", Some("A"))]);
    names_mut(&mut index).insert_domain_object(OPTION, "tool.--file", "a.rst");
    names_mut(&mut index).insert_domain_object(C_FUNCTION, "f", "a.rst");
    names_mut(&mut index).insert_domain_object(CLASS, "K", "a.rst");
    entity(&mut index, "S_1", "spec", None);
    entity(&mut index, "R_1", "req", None);
    index
        .genindex_entries
        .push(index_entry("garbage", Some("collection"), "index-0"));

    // When
    let kinds = symbols(&index)["kinds"].clone();

    // Then
    assert_eq!(
        kinds,
        json!([
            ["class", "name"],
            ["C function", "name"],
            ["option", "name"],
            ["Requirement", "name"],
            ["spec", "name"],
            ["index entry", "title"]
        ])
    );
}

#[test]
fn test_pages_are_sorted_by_path_with_a_title_for_each() {
    // Given — without a title, with an empty one, and one that is not ASCII
    let index = index_of(&[
        ("guide/setup.rst", None),
        ("b.rst", Some("")),
        ("a b.rst", Some("Übersicht")),
    ]);

    // When
    let pages = symbols(&index)["pages"].clone();

    // Then — neither path is percent-encoded
    assert_eq!(
        pages,
        json!([
            ["a b.html", "Übersicht"],
            ["b.html", "b"],
            ["guide/setup.html", "guide/setup"]
        ])
    );
}

#[test]
fn test_page_title_is_the_path_without_its_extension_for_an_untitled_document() {
    // Given / When / Then
    assert_eq!(page_title(Some("Setup"), "guide/setup.html"), "Setup");
    assert_eq!(page_title(None, "guide/setup.html"), "guide/setup");
    assert_eq!(page_title(Some(""), "guide/setup.html"), "guide/setup");
}

#[test]
fn test_entries_are_sorted_by_kind_name_page_and_anchor() {
    // Given — names that a comparison ignoring case would order otherwise
    let mut index = index_of(&[("b.rst", None), ("a.rst", None)]);
    for name in ["é", "z", "Z", "a"] {
        names_mut(&mut index).insert_domain_object(FUNCTION, name, "b.rst");
    }
    names_mut(&mut index).insert_domain_object(CLASS, "z", "a.rst");

    // When
    let entries = symbols(&index)["entries"].clone();

    // Then
    let kinds = symbols(&index)["kinds"].clone();
    let function = usize::from(kinds[0][0] != "function");
    let of_functions: Vec<&Value> = entries
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry[1] == function)
        .map(|entry| &entry[0])
        .collect();
    assert_eq!(of_functions, ["Z", "a", "z", "é"]);
}

#[test]
fn test_an_object_two_documents_define_has_an_entry_in_each() {
    // Given — which leaves neither in `domain_objects`
    let mut index = index_of(&[("a.rst", None), ("b.rst", None)]);
    names_mut(&mut index)
        .ambiguous_definitions
        .domain_objects
        .insert(
            ObjectName::new("run"),
            BTreeMap::from([(
                FUNCTION,
                BTreeSet::from(["a.rst".to_string(), "b.rst".to_string()]),
            )]),
        );
    index
        .genindex_entries
        .push(index_entry("run (function)", None, "py:function:run"));

    // When
    let entries = symbols(&index)["entries"].clone();

    // Then — and its index entry adds nothing to them
    assert_eq!(
        entries,
        json!([
            ["run", 0, 0, "py:function:run"],
            ["run", 0, 1, "py:function:run"]
        ])
    );
}

#[test]
fn test_a_term_two_documents_define_has_an_entry_in_each() {
    // Given — which leaves neither in `glossary_terms`
    let mut index = index_of(&[("a.rst", None), ("b.rst", None)]);
    names_mut(&mut index)
        .ambiguous_definitions
        .glossary_terms
        .insert(
            TermName::new("C++"),
            BTreeMap::from([
                ("a.rst".to_string(), "term-C".to_string()),
                ("b.rst".to_string(), "term-0".to_string()),
            ]),
        );
    index
        .genindex_entries
        .push(index_entry("C++", None, "term-C"));

    // When
    let symbols = symbols(&index);

    // Then — and its index entry adds nothing to them
    assert_eq!(symbols["kinds"], json!([["term", "title"]]));
    assert_eq!(
        symbols["entries"],
        json!([["C++", 0, 0, "term-C"], ["C++", 0, 1, "term-0"]])
    );
}

#[test]
fn test_an_entity_is_at_its_own_anchor_beside_a_label_differing_in_case() {
    // Given — `REQ_001` and `.. _req_001:` share a target name
    let mut index = index_of(&[("a.rst", None)]);
    entity(&mut index, "REQ_001", "req", Some("Stop"));
    entity(&mut index, "REQ_002", "req", None);
    names_mut(&mut index)
        .target_anchors
        .insert(TargetName::new("req_001"), "req-001".to_string());

    // When
    let entries = symbols(&index)["entries"].clone();

    // Then — the title only where there is one
    assert_eq!(
        entries,
        json!([
            ["REQ_001", 0, 0, "entity-REQ_001", "Stop"],
            ["REQ_002", 0, 0, "entity-REQ_002"]
        ])
    );
}

#[test]
fn test_sections_of_one_title_are_each_listed_at_their_own_id() {
    // Given
    let mut index = index_of(&[("a.rst", Some("Guide"))]);
    outline(
        &mut index,
        "a.rst",
        vec![
            section("Linux", "linux", vec![section("Notes", "notes", vec![])]),
            section("Mac", "mac", vec![section("Notes", "notes-1", vec![])]),
        ],
    );

    // When
    let entries = labelled(&index);

    // Then
    assert_eq!(
        entries,
        [
            row("section", "Linux", "linux"),
            row("section", "Mac", "mac"),
            row("section", "Notes", "notes"),
            row("section", "Notes", "notes-1"),
        ]
    );
}

#[test]
fn test_a_title_heading_is_left_out_but_not_the_sections_below_it() {
    // Given — several level-1 headings, the first of them the page's title,
    // and a section below it repeating it
    let mut index = index_of(&[("a.rst", Some("Guide"))]);
    let sections = vec![
        section("Guide", "guide", vec![section("Guide", "guide-1", vec![])]),
        section("Appendix", "appendix", vec![]),
    ];
    let title_section = Some(sections[0].id.clone());
    index.document_outlines.insert(
        "a.rst".to_string(),
        DocumentOutline {
            sections,
            title_section,
            object_sections: Vec::new(),
        },
    );

    // When / Then
    assert_eq!(
        labelled(&index),
        [
            row("section", "Appendix", "appendix"),
            row("section", "Guide", "guide-1"),
        ]
    );
}

#[test]
fn test_a_section_in_the_content_of_an_object_is_found() {
    // Given
    let mut index = index_of(&[("a.rst", Some("Guide"))]);
    let sections = vec![section(
        "Usage",
        "usage",
        vec![section("Deep", "deep", vec![])],
    )];
    index.document_outlines.insert(
        "a.rst".to_string(),
        DocumentOutline {
            object_sections: sections,
            ..DocumentOutline::default()
        },
    );

    // When / Then
    assert_eq!(
        labelled(&index),
        [
            row("section", "Deep", "deep"),
            row("section", "Usage", "usage"),
        ]
    );
}

#[test]
fn test_index_entries_others_cover_are_left_out() {
    // Given
    let mut index = index_of(&[("a.rst", Some("Garbage Collection"))]);
    names_mut(&mut index).insert_domain_object(FUNCTION, "gc.run", "a.rst");
    names_mut(&mut index).glossary_terms.insert(
        TermName::new("arena; pool"),
        TermLocation::new("a.rst", "term-arena-pool"),
    );
    outline(
        &mut index,
        "a.rst",
        vec![section("Threads", "threads", vec![])],
    );
    index.genindex_entries.extend([
        // An object's own, and a term's.
        index_entry("gc.run (function)", None, "py:function:gc.run"),
        index_entry("arena", Some("pool"), "term-arena-pool"),
        // Titles of the page, a section and a term, whatever their case.
        index_entry("garbage collection", None, "index-0"),
        index_entry("threads", None, "index-1"),
        index_entry("Arena", Some("Pool"), "index-2"),
        // A `:pep:` role's.
        index_entry("Python Enhancement Proposals", Some("PEP 8"), "index-3"),
        // What remains.
        index_entry("memory", None, "index-4"),
        index_entry("memory", Some("leaks"), "index-4"),
        index_entry("memory", None, "index-4"),
    ]);
    index.genindex_redirects.push(GenIndexRedirect {
        primary: "gc".to_string(),
        kind: GenIndexRedirectKind::See,
        target: "memory".to_string(),
    });

    // When
    let listed: Vec<_> = labelled(&index)
        .into_iter()
        .filter(|(kind, ..)| kind == "index entry")
        .collect();

    // Then — and the repeated one is listed once
    assert_eq!(
        listed,
        [
            row("index entry", "memory", "index-4"),
            row("index entry", "memory; leaks", "index-4"),
        ]
    );
}

#[test]
fn test_an_index_entry_titled_like_another_page_is_kept() {
    // Given
    let mut index = index_of(&[("a.rst", Some("A")), ("b.rst", Some("Memory"))]);
    index
        .genindex_entries
        .push(index_entry("memory", None, "index-0"));

    // When / Then
    assert_eq!(labelled(&index), [row("index entry", "memory", "index-0")]);
}

#[test]
fn test_nothing_without_a_name_or_an_anchor_is_listed() {
    // Given — a term without a name, one without an anchor, and one of a
    // document the index does not list
    let mut index = index_of(&[("a.rst", None)]);
    for (name, doc_path, anchor) in [
        ("", "a.rst", "term-0"),
        ("nowhere", "a.rst", ""),
        ("elsewhere", "gone.rst", "term-elsewhere"),
    ] {
        names_mut(&mut index)
            .glossary_terms
            .insert(TermName::new(name), TermLocation::new(doc_path, anchor));
    }

    // When / Then
    assert!(labelled(&index).is_empty());
}

#[test]
fn test_index_entry_text_joins_the_subentry() {
    // Given / When / Then
    assert_eq!(index_entry_text(&index_entry("a", None, "x")), "a");
    assert_eq!(index_entry_text(&index_entry("a", Some("b"), "x")), "a; b");
}

#[test]
fn test_is_citation_needs_a_registrys_group_and_a_subentry() {
    // Given / When / Then
    assert!(is_citation(&index_entry("RFC", Some("RFC 1234"), "x")));
    assert!(!is_citation(&index_entry("RFC", None, "x")));
    assert!(!is_citation(&index_entry("protocol", Some("RFC"), "x")));
}

/// An index of one document with an entry of every kind, titled `Title`.
fn index_of_every_kind() -> ProjectIndex {
    let mut index = index_of(&[("a.rst", Some("Title")), ("b.rst", Some("Other"))]);
    names_mut(&mut index).glossary_terms.insert(
        TermName::new("Term"),
        TermLocation::new("a.rst", "term-Term"),
    );
    names_mut(&mut index).insert_domain_object(FUNCTION, "load", "a.rst");
    names_mut(&mut index).insert_domain_object(OPTION, "tool.-v", "a.rst");
    entity(&mut index, "REQ_001", "req", Some("Stop"));
    outline(
        &mut index,
        "a.rst",
        vec![section("Part", "part", vec![section("Sub", "sub", vec![])])],
    );
    index
        .genindex_entries
        .push(index_entry("garbage", None, "index-0"));
    index
}

#[test]
fn test_a_no_search_document_is_listed_with_its_objects_and_entities_only() {
    // Given
    let mut index = index_of_every_kind();
    assert_eq!(labelled(&index).len(), 7);
    index.no_search_documents.insert("a.rst".to_string());

    // When / Then
    assert_eq!(
        labelled(&index),
        [
            row("function", "load", "py:function:load"),
            row("option", "tool.-v", "std:cmdoption:tool.-v"),
            row("Requirement", "REQ_001", "entity-REQ_001"),
        ]
    );
    assert_eq!(
        symbols(&index)["pages"],
        json!([["a.html", ""], ["b.html", "Other"]])
    );
}

#[test]
fn test_a_no_search_document_without_entries_is_no_page() {
    // Given — one listed before the page an entry is on
    let mut index = index_of(&[("0.rst", Some("Hidden")), ("a.rst", Some("Shown"))]);
    index.no_search_documents.insert("0.rst".to_string());
    names_mut(&mut index).insert_domain_object(FUNCTION, "load", "a.rst");

    // When
    let symbols = symbols(&index);

    // Then
    assert_eq!(symbols["pages"], json!([["a.html", "Shown"]]));
    assert_eq!(
        symbols["entries"],
        json!([["load", 0, 0, "py:function:load"]])
    );
}

#[test]
fn test_pages_are_listed_by_their_paths_which_the_script_encodes() {
    // Given
    let index = index_of(&[("a#b/50% c.rst", None)]);

    // When / Then
    assert_eq!(
        symbols(&index)["pages"],
        json!([["a#b/50% c.html", "a#b/50% c"]])
    );
}
