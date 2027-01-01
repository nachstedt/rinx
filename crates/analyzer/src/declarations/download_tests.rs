//! Tests for the files a document links for download.

use super::*;
use rinx_ast::{AssetUri, FragmentedPath, ListItem, MarkdownLink, SubstitutionDefinition};
use test_support::{Bundled, codes, document, download, lines, placed, span_on};

/// A Markdown link to `target`, written on `line`.
fn markdown_link(target: MarkdownTarget, line: u32) -> InlineNode {
    InlineNode::MarkdownLink(Box::new(MarkdownLink {
        text: Vec::new(),
        target,
        title: None,
        span: Some(span_on(line)),
        classes: Vec::new(),
    }))
}

#[test]
fn test_a_link_to_a_path_scheme_needs_a_declared_download() {
    // Given
    let file = |path: &str| MarkdownTarget::File(path.to_string());
    let doc = document(
        "guide/a.md",
        vec![Node::paragraph(vec![
            markdown_link(file("data.csv"), 1),
            markdown_link(file("/data.csv"), 2),
            markdown_link(MarkdownTarget::Path(FragmentedPath::new("no.csv")), 3),
            markdown_link(MarkdownTarget::Name("no".to_string()), 4),
        ])],
    );
    let declared = Bundled {
        images: Vec::new(),
        downloads: vec!["data.csv"],
    };

    // When
    let found = undeclared_assets(&doc, &declared);
    let required = required_declarations(&doc);

    // Then — which file a plain path means, the index decides
    assert_eq!(codes(&found), [DiagnosticCode::DownloadUndeclared]);
    assert_eq!(lines(&found), [1]);
    let paths = ["data.csv", "guide/data.csv"].map(PathBuf::from);
    assert_eq!(required.downloads, BTreeSet::from(paths));
}

#[test]
fn test_plain_links_are_those_without_a_scheme() {
    // Given
    let plain = |path: &str| MarkdownTarget::Path(FragmentedPath::new(path));
    let doc = document(
        "guide/a.md",
        vec![Node::paragraph(vec![
            markdown_link(plain("../../LICENSE.txt"), 1),
            markdown_link(plain("../notes.txt"), 2),
            markdown_link(MarkdownTarget::File("../../data.csv".to_string()), 3),
        ])],
    );

    // When
    let found = plain_links(&doc);

    // Then
    assert_eq!(
        found,
        BTreeSet::from(["../LICENSE.txt", "notes.txt"].map(PathBuf::from))
    );
}

#[test]
fn test_required_files_above_the_root_keep_their_climb() {
    // Given
    let doc = document(
        "guide/a.md",
        vec![Node::paragraph(vec![
            markdown_link(MarkdownTarget::File("../../data.csv".to_string()), 1),
            markdown_link(MarkdownTarget::File("../b.csv".to_string()), 2),
            markdown_link(MarkdownTarget::Path(FragmentedPath::new("../../c.txt")), 3),
        ])],
    );

    // When
    let required = required_declarations(&doc);

    // Then
    let paths = ["../data.csv", "b.csv"].map(PathBuf::from);
    assert_eq!(required.downloads, BTreeSet::from(paths));
    assert_eq!(required.links, BTreeSet::from([PathBuf::from("../c.txt")]));
}

#[test]
fn test_shown_path_names_a_path_on_one_line() {
    // Given / When / Then
    for (path, shown) in [("a/b c", "a/b c"), ("a\nb", "a\\nb"), ("", ".")] {
        assert_eq!(shown_path(Path::new(path)), shown);
    }
}

#[test]
fn test_named_download_reads_only_what_is_linked_for_download() {
    // Given
    let mut unlinked = download("a.txt", 1);
    if let InlineNode::DownloadReference { link, .. } = &mut unlinked {
        *link = false;
    }

    // When / Then
    assert_eq!(
        named_download(&download("a.txt", 1)),
        Some(("a.txt", Some(span_on(1))))
    );
    assert_eq!(named_download(&unlinked), None);
    assert_eq!(named_download(&InlineNode::Text("a.txt".to_string())), None);
}

#[test]
fn test_written_files_keep_their_order_and_each_place_once() {
    // Given
    let mut files = WrittenFiles::default();

    // When
    for (path, line) in [("b", 1), ("a", 2), ("b", 1), ("b", 3)] {
        files.add(path, Ok(PathBuf::from(path)), Some(span_on(line)));
    }

    // Then
    let written: Vec<_> = files
        .paths
        .iter()
        .map(|file| {
            let path = file.path.as_ref().ok().and_then(|path| path.to_str());
            (path, file.span.map(|span| span.start.line))
        })
        .collect();
    assert_eq!(
        written,
        [
            (Some("b"), Some(1)),
            (Some("a"), Some(2)),
            (Some("b"), Some(3))
        ]
    );
}

#[test]
fn test_download_paths_find_a_role_nested_in_a_container() {
    // Given — a role inside a list item, which no block walk reaches
    let doc = document(
        "guide/intro.rst",
        vec![Node::BulletList {
            bullet: '-',
            items: vec![ListItem {
                checkbox: None,
                nodes: vec![Node::paragraph(vec![download("../data/a.csv", 3)])],
                block: None,
            }],
            classes: Vec::new(),
        }],
    );

    // When
    let paths = placed(download_paths(&doc));

    // Then
    assert_eq!(paths, [(Ok(PathBuf::from("data/a.csv")), Some(span_on(3)))]);
}

#[test]
fn test_download_paths_skip_external_urls_and_the_bang_form() {
    // Given — neither names a file the site bundles
    let unlinked = InlineNode::DownloadReference {
        display: None,
        target: AssetUri::new("tool.py"),
        link: false,
        span: None,
    };
    let doc = document(
        "index.rst",
        vec![Node::paragraph(vec![
            download("https://example.com/tool.zip", 1),
            unlinked,
        ])],
    );

    // When / Then
    assert!(download_paths(&doc).is_empty());
}

#[test]
fn test_download_paths_report_a_substituted_role_once_where_it_was_written() {
    // Given — a `replace::` holding a role, copied into a paragraph by the
    // parser's substitution pass with the definition's span
    let doc = document(
        "index.rst",
        vec![
            Node::directive(Directive::SubstitutionDefinition(SubstitutionDefinition {
                name: "data".to_string(),
                kind: SubstitutionKind::Replace(vec![download("a.csv", 1)]),
                span: Some(span_on(1)),
            })),
            Node::paragraph(vec![download("a.csv", 1)]),
            Node::paragraph(vec![download("a.csv", 1)]),
        ],
    );

    // When
    let paths = placed(download_paths(&doc));

    // Then
    assert_eq!(paths, [(Ok(PathBuf::from("a.csv")), Some(span_on(1)))]);
}
