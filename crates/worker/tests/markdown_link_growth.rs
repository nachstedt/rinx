//! Resolving the links of a Markdown page, in the index and in the renderer,
//! takes time in proportion to how much is written.
//!
//! `crates/parser/tests/markdown_growth.rs` asks the same of the parser.

use std::time::{Duration, Instant};

use rinx_analyzer::{IndexSettings, build_project_index_reporting};
use rinx_ast::Document;
use rinx_entity::EntitySchema;
use rinx_index::ExternalInventory;
use rinx_inventory::{EntryType, Inventory, InventoryEntry, InventoryName};
use rinx_parser::{ParseCtx, load_parser_config, parse};

/// The longer project is this many times as long as the shorter one.
const FACTOR: u32 = 8;

/// The longer project may take this many times as long as the shorter one: far
/// from `FACTOR` and from its square.
const LIMIT: u32 = FACTOR * 3;

/// Documents, and an inventory that they link into.
struct Project {
    documents: Vec<Document>,
    inventory: ExternalInventory,
}

/// An inventory that lists the labels `c0`, `c1` and so on, `count` of them.
fn inventory(count: usize) -> ExternalInventory {
    let entries = (0..count)
        .map(|number| InventoryEntry {
            entry_type: EntryType::new("std:label").expect("a type"),
            name: format!("c{number}"),
            priority: -1,
            uri: format!("c.html#c{number}"),
            display_name: None,
        })
        .collect();
    ExternalInventory::new(
        InventoryName::new("other").expect("a name"),
        "https://e.org/".to_string(),
        Inventory {
            project: "Other".to_string(),
            version: String::new(),
            entries,
        },
    )
}

/// How long indexing `project` and rendering its first document take.
fn time_of(project: &Project) -> Duration {
    let Project {
        documents,
        inventory,
    } = project;
    let external_inventories = vec![inventory.clone()];
    let start = Instant::now();
    let settings = IndexSettings::new("a");
    let mut built = build_project_index_reporting(documents, &settings, &EntitySchema::default());
    built.link_files(|path| path.contains("file"));
    built.index.external_inventories = external_inventories;
    let output = rinx_renderer::render(&documents[0], &built.index, &documents[0].path);
    assert!(!output.html.is_empty());
    start.elapsed()
}

/// The shortest time each of `projects` took in a few rounds, which take them
/// in turn, so that a load on the machine meets both. While the second takes too
/// long there are more: a load passes, slow code stays slow.
fn shortest_times(projects: &[Project; 2]) -> [Duration; 2] {
    let mut shortest = [Duration::MAX; 2];
    for round in 0..50 {
        if round >= 3 && shortest[1] < shortest[0] * LIMIT {
            break;
        }
        for (project, shortest) in projects.iter().zip(&mut shortest) {
            *shortest = time_of(project).min(*shortest);
        }
    }
    shortest
}

/// `text` written `count` times, with the number of the copy for each `#n`.
fn numbered(text: &str, count: usize) -> String {
    (0..count)
        .map(|number| text.replace("#n", &number.to_string()))
        .collect()
}

#[test]
fn test_time_grows_with_what_is_written() {
    // Given — what is repeated in `a.md`, and in `b.md`
    let cases = [
        ("links to one label", "[](#b) ", "(b)=\n# B\n\n"),
        ("links to labels", "[](#b#n) ", "(b#n)=\n# B\n\n"),
        ("links to own labels", "(a#n)=\n\nA [](#a#n)\n\n", ""),
        ("links to own ids", "> # A#n\n\n[](#a#n)\n\n", ""),
        ("links to slugs of one text", "# A\n\n[](#a-#n)\n\n", ""),
        ("links to slugs of a page", "[](b.md#b-#n) ", "# B\n\n"),
        ("links to ids of a page", "[](b.md#c#n) ", "(c#n)=\n\nC\n\n"),
        (
            "links to labels both define",
            "(b#n)=\nA [](#b#n)\n\n",
            "(b#n)=\nB\n\n",
        ),
        (
            "links to nothing",
            "[](#c#n) [](c#n.md) [](b.md#c#n) ",
            "b\n\n",
        ),
        ("links to files", "[](file#n) [](path:file#n) ", ""),
        ("links to listings", "[](inv:#c#n) ", ""),
        ("links to many listings", "[](inv:*:*:*#c*) ", ""),
        ("links to a listing by its end", "[](inv:*:*:*#*c7) ", ""),
    ];
    let config = load_parser_config("[myst]\nheading_anchors = 7\n").expect("valid");
    let ctx = ParseCtx::default().with_parser_config(&config);

    for (name, own, other) in cases {
        // A wildcard is compared with every listing, so there are as many of
        // them for either text.
        let is_wildcard = own.contains('*');
        let project = |count: usize| Project {
            documents: [("a.md", own), ("b.md", other)]
                .map(|(path, text)| parse(path, &numbered(text, count), &ctx).document)
                .into(),
            inventory: inventory(if is_wildcard { 250 } else { count }),
        };

        // When
        let [short, long] = shortest_times(&[project(250), project(250 * FACTOR as usize)]);

        // Then
        assert!(
            long < short * LIMIT,
            "{name}: {short:?}, and {FACTOR} times the text {long:?}"
        );
    }
}
