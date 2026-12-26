//! The blocks of every example in the `CommonMark` specification, compared
//! with those markdown-it-py reads. `tests/spec/README.md` says where the
//! files come from.

mod merged;
mod outline;
mod slices;

use rinx_markdown::{Options, Syntax, parse};

/// The specification's examples, each with the outline of its blocks.
fn examples() -> Vec<(String, Vec<&'static str>)> {
    let examples: serde_json::Value =
        serde_json::from_str(include_str!("spec/commonmark-0.31.2.json")).expect("valid JSON");
    let outlines = include_str!("spec/blocks.txt").split("=== ").skip(1);
    let examples = examples.as_array().expect("a list of examples");
    assert_eq!(examples.len(), outlines.clone().count());
    examples
        .iter()
        .zip(outlines)
        .map(|(example, outline)| {
            let mut outline = outline.lines();
            let number = outline.next().expect("the example's number");
            assert_eq!(example["example"].to_string(), number);
            let markdown = example["markdown"].as_str().expect("the example's text");
            (markdown.to_string(), outline.collect())
        })
        .collect()
}

#[test]
fn test_the_blocks_of_the_specification_are_those_of_markdown_it() {
    // Given
    let examples = examples();
    let options = Options::commonmark(32);

    for (index, (markdown, expected)) in examples.iter().enumerate() {
        // When
        let document = parse(markdown, &options);

        // Then
        let number = index + 1;
        assert_eq!(
            &outline::outline(&document, None),
            expected,
            "example {number}"
        );
        slices::assert_stands_in(markdown, &document, Syntax::COMMONMARK);
    }
}
