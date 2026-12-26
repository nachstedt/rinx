//! What an editor shows of a Markdown page: its folds, its outline and its
//! coloured names, beside those of the same page in reStructuredText.

use super::test_support::*;
use crate::document_symbol::OutlineShape;
use lsp_types::FoldingRangeKind;

const PAGE: &str = "\
---
orphan: true
---

# \u{1f600} Title

% a comment
% goes on

`````{note}
---
name: a
class: b
---
````{py:class} C

{py:meth}`~C.f` {ref}`t <a>`

```{py:method} f()
:async:

Text.
```
````
`````

+++

## Section

- item
  goes on

  - nested
    text
- last

> quote
> goes on

| a |
|---|
| b |

<div>
html
</div>

```python
code
```

:::{tip}
a
:::

::::
plain
::::

{#x}
### Deeper

[t](#a) <project:#a> [r]

[r]: #a
";

/// A server with `page` as `index.md`, open.
fn server(name: &str, page: &str) -> (Workspace, ServerState) {
    let conf = "extensions = ['myst_parser']\n\
                myst_enable_extensions = ['colon_fence', 'attrs_block']\n";
    let (workspace, mut state) = scanned(name, &[("conf.py", conf), ("index.md", page)]);
    handle_notification(&mut state, workspace.open("index.md", page));
    (workspace, state)
}

/// The lines of `text`, from 0, that start with `prefix`.
fn line(text: &str, prefix: &str) -> u32 {
    let found = text.lines().position(|line| line.starts_with(prefix));
    u32::try_from(found.expect("a line")).expect("few")
}

#[test]
fn test_every_block_of_a_markdown_page_folds() {
    // Given
    let (workspace, state) = server("md_view_folds", PAGE);

    // When
    let ranges = state.folding_ranges(&workspace.uri("index.md"));

    // Then
    let found: Vec<_> = ranges
        .expect("ranges")
        .into_iter()
        .map(|range| (range.start_line, range.end_line, range.kind))
        .collect();
    let last = u32::try_from(PAGE.lines().count()).expect("few") - 1;
    let from = |prefix, length| {
        let start = line(PAGE, prefix);
        (start, start + length, None)
    };
    let comment = line(PAGE, "% a");
    assert_eq!(
        found,
        [
            (0, 2, None),
            (line(PAGE, "# "), last, None),
            (comment, comment + 1, Some(FoldingRangeKind::Comment)),
            from("`````{note}", 15),
            from("````{py:class}", 9),
            from("```{py:method}", 4),
            (line(PAGE, "## "), last, None),
            from("- item", 4),
            from("  - nested", 1),
            from("> quote", 1),
            from("| a", 2),
            from("<div>", 2),
            from("```python", 2),
            from(":::{tip}", 2),
            from("::::", 2),
            (line(PAGE, "### "), last, None),
        ]
    );
}

#[test]
fn test_the_outline_of_a_markdown_page_has_its_sections_and_objects() {
    // Given
    let (workspace, state) = server("md_view_outline", PAGE);
    let state = state.with_outline_shape(OutlineShape::Nested);

    // When
    let symbols = state.document_symbols(&workspace.uri("index.md"));

    // Then
    let outline = serde_json::to_value(symbols.expect("symbols")).expect("JSON");
    let mut found = Vec::new();
    let mut waiting = vec![(0, outline)];
    while let Some((depth, symbols)) = waiting.pop() {
        for symbol in symbols.as_array().into_iter().flatten() {
            let start = symbol["range"]["start"]["line"].as_u64();
            let end = symbol["range"]["end"]["line"].as_u64();
            let name = symbol["name"].as_str().expect("a name").to_string();
            found.push((depth, name, start, end));
            waiting.push((depth + 1, symbol["children"].clone()));
        }
    }
    let at = |prefix| Some(u64::from(line(PAGE, prefix)));
    let last = Some(PAGE.lines().count() as u64 - 1);
    let expected = [
        (0, "\u{1f600} Title", at("# "), last),
        (
            1,
            "C",
            at("````{py:class}"),
            at("````{py:class}").map(|it| it + 9),
        ),
        (1, "Section", at("## "), last),
        (2, "Deeper", at("### "), last),
        (
            2,
            "C.f",
            at("```{py:method}"),
            at("```{py:method}").map(|it| it + 4),
        ),
    ];
    found.sort_by_key(|(depth, _, start, _)| (*depth, *start));
    let mut expected =
        expected.map(|(depth, name, start, end)| (depth, name.to_string(), start, end));
    expected.sort_by_key(|(depth, _, start, _)| (*depth, *start));
    assert_eq!(found, expected);
}

#[test]
fn test_the_names_of_a_markdown_page_are_coloured() {
    // Given
    let (workspace, state) = server("md_view_tokens", PAGE);

    // When
    let tokens = state.semantic_tokens(&workspace.uri("index.md"), None);

    // Then — each by its text, UTF-16 columns read back
    let lines: Vec<Vec<u16>> = PAGE
        .lines()
        .map(|line| line.encode_utf16().collect())
        .collect();
    let (mut line, mut column) = (0, 0);
    let mut found = Vec::new();
    for token in tokens.expect("tokens").data {
        column = if token.delta_line == 0 { column } else { 0 } + token.delta_start as usize;
        line += token.delta_line as usize;
        let text = &lines[line][column..column + token.length as usize];
        let text = String::from_utf16(text).expect("whole characters");
        found.push((token.token_type, text, token.token_modifiers_bitset));
    }
    let (directive, option, role, reference) = (0, 1, 2, 3);
    let expected = [
        (directive, "{note}", 0),
        (option, "name:", 0),
        (option, "class:", 0),
        (directive, "{py:class}", 0),
        (role, "{py:meth}", 0),
        (reference, "~C.f", 0),
        (role, "{ref}", 0),
        (reference, "a", 0),
        (directive, "{py:method}", 0),
        (option, ":async:", 0),
        (directive, "{tip}", 0),
        (reference, "x", 1),
        (reference, "#a", 0),
        (reference, "project:#a", 0),
        (reference, "r", 0),
        (reference, "r", 1),
    ];
    assert_eq!(
        found,
        expected.map(|(kind, text, bits)| (kind, text.to_string(), bits))
    );
}
