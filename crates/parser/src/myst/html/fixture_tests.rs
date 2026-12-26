//! MyST-Parser's own tests of the HTML it makes nodes of
//! (`tests/myst/README.md` says where they are from).

use rinx_markdown::{Feature, HtmlTag, Syntax};

use super::elements::{HtmlElement, html_elements};

/// The cases whose nodes are others, each with the reason.
const DIFFERENT: [(&str, &str); 5] = [
    (
        "image no src",
        "the lowering reports it, and leaves it to the browser",
    ),
    (
        "image unknown attribute",
        "the lowering reports the attribute, which is left out there",
    ),
    ("admonition no close", UNCLOSED),
    ("admonition div-title", UNCLOSED),
    ("admonition p-title", UNCLOSED),
];

const UNCLOSED: &str = "without its end it stays HTML, which may end below a blank line";

/// The element called `name` with `argument`, the attributes of `tag` and
/// `content`, as the fixtures write it.
fn element(name: &str, argument: &str, tag: &HtmlTag<'_>, content: &str) -> String {
    let mut options: Vec<String> = tag
        .attributes
        .iter()
        .filter(|attribute| attribute.name != "src")
        .map(|it| format!(":{}: {}", it.name, it.value.as_deref().unwrap_or_default()))
        .collect();
    options.sort();
    format!(
        "<Element first=\"{argument}\" name=\"{name}\" position=\"0\"> {} {content}",
        options.join(" ")
    )
}

/// The nodes of `html` as the fixtures write them.
fn nodes(html: &str) -> String {
    let syntax = Syntax::NONE
        .with(Feature::HtmlImage)
        .with(Feature::HtmlAdmonition);
    let Some(elements) = html_elements(html, syntax) else {
        return format!("<raw format=\"html\" xml:space=\"preserve\"> {html}");
    };
    let elements = elements.iter().map(|found| match found {
        HtmlElement::Image(tag) => {
            let source = tag.attributes.iter().find(|it| it.name == "src");
            let source = source.and_then(|it| it.value.as_deref());
            element("image", source.unwrap_or_default(), tag, "")
        }
        HtmlElement::Admonition(found) => {
            let title = found.title.as_deref().unwrap_or("Note");
            element("admonition", title, &found.tag, &found.content)
        }
    });
    elements.collect::<Vec<_>>().join(" ")
}

/// `text` with one space wherever there are several, or a line ends.
fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn test_the_elements_are_those_of_myst_parser() {
    // Given
    let file = include_str!("../../../tests/myst/html_to_nodes.md");
    let mut parts = file.split("\n.\n");
    let mut count = 0;

    while let (Some(title), Some(html), Some(expected)) = (parts.next(), parts.next(), parts.next())
    {
        count += 1;

        // When
        let same = words(&format!("<container> {}", nodes(html))) == words(expected);

        // Then
        let is_different = DIFFERENT.iter().any(|(name, _)| *name == title.trim());
        assert_eq!(same, !is_different, "{title}: {}\n{expected}", nodes(html));
    }
    assert_eq!(count, 17);
}
