//! What the documents of a site name that an inventory may list, by which the
//! index action drops the rest of every inventory.

use anyhow::Result;
use rinx_ast as ast;
use std::collections::BTreeSet;

use super::artifact_json::read_artifact;

/// Every target a cross-reference role in any document names, as an external
/// lookup would search for it: as written, and — for a `name:`-prefixed one —
/// without the prefix too.
///
/// Read off each AST's JSON rather than its typed tree on purpose. Inline
/// content lives in paragraphs, headings, table cells, captions, list terms
/// and more, and no walker over all of them exists; a generic walk over the
/// serialized form reaches every one by construction, so a container added
/// later cannot silently hide its references from the inventory pruning.
pub(super) fn written_reference_targets(ast_jsons: &[String]) -> Result<BTreeSet<String>> {
    fn collect(value: &serde_json::Value, written: &mut BTreeSet<String>) {
        match value {
            serde_json::Value::Object(fields) => {
                for (key, inner) in fields {
                    let target_field = match key.as_str() {
                        "Reference" | "OptionReference" | "AnyReference" | "DocReference" => {
                            Some("target")
                        }
                        "TermReference" => Some("term"),
                        "DomainObjectReference" => Some("name"),
                        _ => None,
                    };
                    if key == "MarkdownLink"
                        && let Some(target) = inner.get("target")
                    {
                        collect_link_target(target, written);
                    }
                    if let Some(target) = target_field
                        .and_then(|field| inner.get(field))
                        .and_then(serde_json::Value::as_str)
                    {
                        written.insert(target.to_string());
                        if let Some((_, rest)) = target.split_once(':') {
                            written.insert(rest.to_string());
                        }
                    }
                    collect(inner, written);
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    collect(item, written);
                }
            }
            _ => {}
        }
    }
    let mut written = BTreeSet::new();
    for json in ast_jsons {
        let value: serde_json::Value = read_artifact(json, "AST")?;
        collect(&value, &mut written);
    }
    Ok(written)
}

/// What the `inv:` links of `docs` ask of the inventories. Only Markdown writes
/// them, always in a text, so the typed tree has them all.
pub(super) fn written_inventory_filters(docs: &[ast::Document]) -> BTreeSet<ast::InventoryFilter> {
    let mut filters = BTreeSet::new();
    for doc in docs {
        ast::for_each_inline_list(&doc.nodes, &mut |inlines| {
            for inline in ast::inline_nodes(inlines) {
                if let ast::InlineNode::MarkdownLink(link) = inline
                    && let ast::MarkdownTarget::Inventory(filter) = &link.target
                {
                    filters.insert(filter.clone());
                }
            }
        });
    }
    filters
}

/// Adds to `written` what an inventory may list for a link's `target`, given as
/// its JSON: the whole of a path or a name, as `:any:` looks it up, and what is left of it
/// without the name of an inventory.
fn collect_link_target(target: &serde_json::Value, written: &mut BTreeSet<String>) {
    let Ok(target) = serde_json::from_value::<ast::MarkdownTarget>(target.clone()) else {
        return;
    };
    let name = match target {
        ast::MarkdownTarget::Name(name) => name,
        ast::MarkdownTarget::Path(path) => path.to_string(),
        // These are looked up in the project alone, or by a filter.
        ast::MarkdownTarget::Document(_)
        | ast::MarkdownTarget::File(_)
        | ast::MarkdownTarget::Inventory(_) => return,
    };
    if let Some((_, rest)) = name.split_once(':') {
        written.insert(rest.to_string());
    }
    written.insert(name);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_written_reference_targets_finds_every_role_however_deeply_nested() {
        // Given — a `:ref:` inside a bullet list, a `:term:`, an `:option:`,
        // a domain role, an `:any:` and a `:doc:`, each as the parser
        // serializes it
        let doc = r#"{"path":"a.rst","nodes":[
            {"BulletList":{"bullet":"*","items":[{"nodes":[
                {"Paragraph":{"content":[{"Reference":{"target":"python:tut-intro"}}]}}]}]}},
            {"Paragraph":{"content":[
                {"TermReference":{"display":"b","term":"bytecode"}},
                {"OptionReference":{"display":"-O","target":"-O"}},
                {"DomainObjectReference":{"object_type":"py:class","name":"dict","display":"dict","link":true}},
                {"AnyReference":{"target":"list","link":true}},
                {"DocReference":{"target":"tutorial/index","link":true}}
            ]}}]}"#;

        // When
        let written = written_reference_targets(&[doc.to_string()]).unwrap();

        // Then — the prefixed target also yields its unprefixed part
        let expected: BTreeSet<String> = [
            "python:tut-intro",
            "tut-intro",
            "bytecode",
            "-O",
            "dict",
            "list",
            "tutorial/index",
        ]
        .iter()
        .map(|name| (*name).to_string())
        .collect();
        assert_eq!(written, expected);
    }

    /// The document linking to `targets`, in emphasis.
    fn linking(targets: &[ast::MarkdownTarget]) -> ast::Document {
        let links = targets
            .iter()
            .map(|target| {
                ast::InlineNode::MarkdownLink(Box::new(ast::MarkdownLink {
                    text: Vec::new(),
                    target: target.clone(),
                    title: None,
                    span: None,
                    classes: Vec::new(),
                }))
            })
            .collect();
        let text = vec![ast::InlineNode::Emphasis(links)];
        ast::Document::new("a.md".to_string(), vec![ast::Node::paragraph(text)])
    }

    #[test]
    fn test_written_reference_targets_reads_the_names_of_markdown_links() {
        // Given
        let doc = linking(&[
            ast::MarkdownTarget::Name("label".to_string()),
            ast::MarkdownTarget::Path(ast::FragmentedPath::new("python:tut#a")),
            ast::MarkdownTarget::Document(ast::FragmentedPath::new("page.md")),
            ast::MarkdownTarget::File("notes.txt".to_string()),
            ast::MarkdownTarget::Inventory(ast::InventoryFilter::new("python", "open")),
        ]);
        let json = serde_json::to_string(&doc).unwrap();

        // When
        let written = written_reference_targets(&[json]).unwrap();

        // Then
        assert_eq!(
            written,
            ["label", "python:tut#a", "tut#a"].map(String::from).into()
        );
    }

    #[test]
    fn test_written_inventory_filters_reads_those_of_markdown_links() {
        // Given
        let filter = ast::InventoryFilter::new("python:py", "open*");
        let doc = linking(&[
            ast::MarkdownTarget::Name("label".to_string()),
            ast::MarkdownTarget::Inventory(filter.clone()),
            ast::MarkdownTarget::Inventory(filter.clone()),
        ]);

        // When
        let filters = written_inventory_filters(&[doc]);

        // Then
        assert_eq!(filters, [filter].into());
    }
}
