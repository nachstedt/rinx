//! A page whose source another page shows or reads, without including it,
//! shows its own problems.

use lsp_types::FileChangeType;

use super::test_support::*;

const BROKEN: &str = "Page\n====\n\n.. nosuch::\n";
const UNKNOWN: &str = "directive.unknown";

/// Every way to read `page.rst` without parsing it as part of the page that
/// does, by the file it is written in.
const READERS: [(&str, &str); 8] = [
    ("a.rst", ".. literalinclude:: page.rst\n"),
    ("a.rst", ".. include:: page.rst\n   :literal:\n"),
    ("a.rst", ".. include:: page.rst\n   :code: rst\n"),
    ("a.rst", ".. csv-table::\n   :file: page.rst\n"),
    ("a.rst", ".. uml:: page.rst\n"),
    ("a.md", "```{literalinclude} page.rst\n```\n"),
    ("a.md", "```{include} page.rst\n:literal:\n```\n"),
    ("a.md", "```{eval-rst}\n.. literalinclude:: page.rst\n```\n"),
];

/// A scanned project of a broken `page.rst` and `reader`, which reads it.
fn read_by(name: &str, reader: (&str, &str)) -> (Workspace, ServerState) {
    let conf = ("conf.py", "extensions = ['myst_parser']\n");
    scanned(name, &[conf, ("page.rst", BROKEN), reader])
}

#[test]
fn test_a_page_another_only_reads_shows_its_own_problems() {
    for (number, reader) in READERS.into_iter().enumerate() {
        // Given — a page that reads the other, open or not
        for is_open in [false, true] {
            let name = format!("shown_page_{number}_{is_open}");
            let (workspace, mut state) = read_by(&name, reader);
            if is_open {
                handle_notification(&mut state, workspace.open(reader.0, reader.1));
            }

            // When
            let opened = handle_notification(&mut state, workspace.open("page.rst", BROKEN));

            // Then
            assert_eq!(
                workspace.codes_for(&opened, "page.rst"),
                Some(vec![UNKNOWN.to_string()]),
                "{reader:?}, open: {is_open}"
            );
        }
    }
}

#[test]
fn test_a_page_showing_itself_shows_its_own_problems() {
    // Given
    let page = format!("{BROKEN}\n.. literalinclude:: page.rst\n");
    let (workspace, mut state) = scanned("shown_itself", &[("page.rst", &page)]);

    // When
    let opened = handle_notification(&mut state, workspace.open("page.rst", &page));

    // Then
    let codes = workspace.codes_for(&opened, "page.rst");
    assert_eq!(codes, Some(vec![UNKNOWN.to_string()]));
}

#[test]
fn test_showing_a_page_instead_of_including_it_gives_it_its_own_problems_back() {
    // Given — an includer that defines what the page lacks on its own
    let page = "|name|\n";
    let including = ".. |name| replace:: Name\n\n.. include:: page.rst\n";
    let files = [("index.rst", including), ("page.rst", page)];
    let (workspace, mut state) = scanned("shown_after_included", &files);
    let opened = handle_notification(&mut state, workspace.open("page.rst", page));
    assert_eq!(workspace.codes_for(&opened, "page.rst"), Some(Vec::new()));

    // When
    let showing = ".. literalinclude:: page.rst\n";
    let replies = handle_notification(&mut state, workspace.open("index.rst", showing));

    // Then
    let codes = workspace.codes_for(&replies, "page.rst");
    assert_eq!(codes, Some(vec!["substitution.undefined".to_string()]));
}

#[test]
fn test_a_page_showing_another_is_read_again_when_that_changes() {
    // Given — a page showing the lines from a marker that is there
    let showing = ".. literalinclude:: page.rst\n   :start-after: Marker\n";
    let page = "Marker\n\nText.\n";
    let files = [("index.rst", showing), ("page.rst", page)];
    let (workspace, mut state) = scanned("shown_reread", &files);
    let opened = handle_notification(&mut state, workspace.open("index.rst", showing));
    assert_eq!(workspace.codes_for(&opened, "index.rst"), Some(Vec::new()));

    // When the marker goes, on the disk
    workspace.write("page.rst", "Text.\n");
    let changed = workspace.watched(&[("page.rst", FileChangeType::CHANGED)]);
    let replies = handle_notification(&mut state, changed);

    // Then
    let codes = workspace.codes_for(&replies, "index.rst");
    assert!(codes.is_some_and(|codes| !codes.is_empty()));

    // When it is back, in the editor
    let replies = handle_notification(&mut state, workspace.open("page.rst", page));

    // Then
    assert_eq!(workspace.codes_for(&replies, "index.rst"), Some(Vec::new()));
}

#[test]
fn test_a_fragment_stays_quiet_while_its_include_fails() {
    // Given — a fragment using what its includer defines, both open
    let part = "BEGIN\n\n|name|\n";
    let page = |include: &str| format!(".. |name| replace:: Name\n\n{include}");
    let good = page(".. include:: _part.rst\n");
    let files = [
        ("conf.py", "exclude_patterns = ['_*']\n"),
        ("index.rst", &good),
        ("_part.rst", part),
    ];
    let (workspace, mut state) = scanned("quiet_fragment", &files);
    handle_notification(&mut state, workspace.open("index.rst", &good));
    let mut messages = handle_notification(&mut state, workspace.open("_part.rst", part));

    for (version, broken) in (2..).zip([
        ".. include:: _part.rst\n   :start-after: BEGINN\n",
        ".. include:: _part.rst\n   :end-before: ENDD\n",
        ".. include:: _part.rst\n   :encoding: ut\n",
    ]) {
        // When
        let change = workspace.change("index.rst", version, &page(broken));
        messages.extend(handle_notification(&mut state, change));

        // Then
        let codes = |file| workspace.codes_for(&messages, file);
        assert_eq!(codes("_part.rst"), Some(Vec::new()), "{broken}");
        assert!(codes("index.rst").is_some_and(|codes| !codes.is_empty()));
    }
}

#[test]
fn test_a_fragment_nested_too_deeply_or_in_itself_is_no_page_of_its_own() {
    // Given — a chain of includes one longer than is followed, and a cycle
    let name = |level: usize| format!("_{level}.rst");
    let texts: Vec<(String, String)> = (0..=16)
        .map(|level| (name(level), format!(".. include:: {}\n", name(level + 1))))
        .chain([
            (name(17), "|name|\n".to_string()),
            (
                "_a.rst".to_string(),
                "|name|\n\n.. include:: _b.rst\n".to_string(),
            ),
            ("_b.rst".to_string(), ".. include:: _a.rst\n".to_string()),
        ])
        .collect();
    let index = ".. |name| replace:: Name\n\n.. include:: _1.rst\n\n.. include:: _a.rst\n";
    let mut files: Vec<(&str, &str)> = texts
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    files.extend([
        ("conf.py", "exclude_patterns = ['_*']\n"),
        ("index.rst", index),
    ]);
    let (workspace, mut state) = scanned("quiet_depth", &files);
    handle_notification(&mut state, workspace.open("index.rst", index));

    for (file, codes) in [
        ("_17.rst", vec![]),
        ("_a.rst", vec![]),
        ("_b.rst", vec!["include.cycle"]),
    ] {
        // When
        let text = std::fs::read_to_string(workspace.root.join(file)).expect("the file");
        let opened = handle_notification(&mut state, workspace.open(file, &text));

        // Then
        let codes: Vec<String> = codes.into_iter().map(String::from).collect();
        assert_eq!(workspace.codes_for(&opened, file), Some(codes), "{file}");
    }
}
