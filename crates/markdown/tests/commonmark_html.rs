//! The HTML of every example in the `CommonMark` specification.

mod html;
mod merged;

use rinx_markdown::Options;

#[test]
fn test_every_example_gives_the_html_of_the_specification() {
    // Given
    let examples: serde_json::Value =
        serde_json::from_str(include_str!("spec/commonmark-0.31.2.json")).expect("valid JSON");
    let examples = examples.as_array().expect("a list of examples");
    assert_eq!(examples.len(), 652);

    for example in examples {
        let part = |name: &str| example[name].as_str().expect("a text");

        // When
        let html = html::html(part("markdown"), Options::commonmark(1000));

        // Then
        assert_eq!(html, part("html"), "example {}", example["example"]);
    }
}
