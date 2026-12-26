//! The images and admonitions that a piece of raw HTML is made of.

use std::collections::HashMap;

use rinx_markdown::{Feature, HtmlTag, HtmlToken, Syntax, html_tokens};

/// An element that Markdown can say as well.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum HtmlElement<'h> {
    Image(HtmlTag<'h>),
    Admonition(HtmlAdmonition<'h>),
}

/// A `<div class="admonition">`.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct HtmlAdmonition<'h> {
    pub(super) tag: HtmlTag<'h>,
    /// The Markdown in the element that comes first, if that is the title.
    pub(super) title: Option<String>,
    /// The Markdown of the rest.
    pub(super) content: String,
}

/// The elements that `html` consists of, or `None` if there is anything else in
/// it, or one that `syntax` does not read.
///
/// So is an element without its end, which the HTML goes on with below a blank
/// line. MyST-Parser ends it there, and leaves the closing tag to end
/// something else of the page.
pub(super) fn html_elements(html: &str, syntax: Syntax) -> Option<Vec<HtmlElement<'_>>> {
    let start = html.trim_start().get(..4)?;
    let may_be = |tag: &str, feature| syntax.has(feature) && start.eq_ignore_ascii_case(tag);
    if !may_be("<img", Feature::HtmlImage) && !may_be("<div", Feature::HtmlAdmonition) {
        return None;
    }
    let mut elements = Vec::new();
    let mut pieces = balanced(html_tokens(html)?)?.into_iter();
    while let Some(piece) = pieces.next() {
        elements.push(match piece {
            Piece::Text(text) if text.trim().is_empty() => continue,
            Piece::Single(tag) if tag.name == "img" && syntax.has(Feature::HtmlImage) => {
                HtmlElement::Image(tag)
            }
            Piece::Opening(tag)
                if tag.name == "div"
                    && has_class(&tag, &["admonition"])
                    && syntax.has(Feature::HtmlAdmonition) =>
            {
                let content = inner(&mut pieces);
                HtmlElement::Admonition(admonition(tag, content))
            }
            _ => return None,
        });
    }
    (!elements.is_empty()).then_some(elements)
}

/// A piece of HTML in which each element that is opened is closed.
#[derive(Debug, PartialEq, Eq)]
enum Piece<'h> {
    Opening(HtmlTag<'h>),
    /// The end of the last element opened, whether or not it was written.
    Closing(String),
    /// An element without content.
    Single(HtmlTag<'h>),
    Text(&'h str),
    /// A comment or the like.
    Other(&'h str),
}

/// Elements that have no content, whose tag nothing closes.
const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// `tokens` with the closing tags that were left out within an element, such as
/// that of a `<p>` above another, and without those that close nothing. `None`
/// if an element is open at the end, or the end of one stands outside of all.
fn balanced(tokens: Vec<HtmlToken<'_>>) -> Option<Vec<Piece<'_>>> {
    let mut pieces = Vec::with_capacity(tokens.len());
    let mut open: Vec<String> = Vec::new();
    // How many of each are open, so that none is looked for in vain.
    let mut counts: HashMap<String, usize> = HashMap::new();
    for token in tokens {
        match token {
            HtmlToken::Text(text) => pieces.push(Piece::Text(text)),
            HtmlToken::Other(written) => pieces.push(Piece::Other(written)),
            HtmlToken::Opening(tag) if tag.closes_itself || VOID.contains(&tag.name.as_str()) => {
                pieces.push(Piece::Single(tag));
            }
            HtmlToken::Opening(tag) => {
                if tag.name == "p"
                    && let Some(paragraph) = open.pop_if(|name| name == "p")
                {
                    pieces.push(Piece::Closing(paragraph));
                } else {
                    *counts.entry(tag.name.clone()).or_default() += 1;
                }
                open.push(tag.name.clone());
                pieces.push(Piece::Opening(tag));
            }
            HtmlToken::Closing { name, .. } => {
                if open.is_empty() && !VOID.contains(&name.as_str()) {
                    return None;
                }
                if counts.get(&name).is_none_or(|&count| count == 0) {
                    continue;
                }
                while let Some(closed) = open.pop() {
                    let is_found = closed == name;
                    if let Some(count) = counts.get_mut(&closed) {
                        *count -= 1;
                    }
                    pieces.push(Piece::Closing(closed));
                    if is_found {
                        break;
                    }
                }
            }
        }
    }
    open.is_empty().then_some(pieces)
}

/// Whether `tag` has one of the classes `names`.
fn has_class(tag: &HtmlTag<'_>, names: &[&str]) -> bool {
    let values = tag.attributes.iter().filter(|it| it.name == "class");
    let mut classes = values.flat_map(|it| it.value.iter().flat_map(|it| it.split_whitespace()));
    classes.any(|class| names.contains(&class))
}

/// The content of the element that was opened last, which is taken from
/// `pieces` with its end.
fn inner<'h>(pieces: &mut impl Iterator<Item = Piece<'h>>) -> Vec<Piece<'h>> {
    let mut depth = 0_usize;
    let content = pieces.take_while(|piece| {
        match piece {
            Piece::Opening(_) => depth += 1,
            Piece::Closing(_) if depth == 0 => return false,
            Piece::Closing(_) => depth -= 1,
            _ => {}
        }
        true
    });
    content.collect()
}

/// The admonition of `tag` with `content`.
///
/// Its Markdown is the content as written, but for the `<p>` directly in it:
/// between them it would be no Markdown.
fn admonition<'h>(tag: HtmlTag<'h>, content: Vec<Piece<'h>>) -> HtmlAdmonition<'h> {
    let mut pieces = content.into_iter().peekable();
    while pieces.next_if(is_space).is_some() {}
    let is_title = |piece: &Piece<'_>| {
        matches!(piece, Piece::Opening(tag) if matches!(tag.name.as_str(), "div" | "p")
            && has_class(tag, &["title", "admonition-title"]))
    };
    let title = pieces.next_if(is_title).map(|_| {
        let mut title = String::new();
        for piece in inner(&mut pieces) {
            push_written(&mut title, &piece);
        }
        title.trim().to_string()
    });
    let mut text = String::new();
    while let Some(piece) = pieces.next() {
        match piece {
            Piece::Opening(tag) if tag.name == "p" => {
                text.push_str("\n\n");
                for piece in inner(&mut pieces) {
                    push_written(&mut text, &piece);
                }
                text.push_str("\n\n");
            }
            Piece::Opening(_) => {
                push_written(&mut text, &piece);
                let mut depth = 1_usize;
                while depth > 0
                    && let Some(piece) = pieces.next()
                {
                    match piece {
                        Piece::Opening(_) => depth += 1,
                        Piece::Closing(_) => depth -= 1,
                        _ => {}
                    }
                    push_written(&mut text, &piece);
                }
            }
            // Indentation in front of a tag would make code of it.
            piece if is_space(&piece) => text.push('\n'),
            piece => push_written(&mut text, &piece),
        }
    }
    HtmlAdmonition {
        tag,
        title: title.filter(|title| !title.is_empty()),
        content: text.trim().to_string(),
    }
}

/// Whether `piece` is nothing but space over the end of a line.
fn is_space(piece: &Piece<'_>) -> bool {
    matches!(piece, Piece::Text(text) if text.contains('\n') && text.trim().is_empty())
}

/// Adds `piece` to `text` as it was written.
fn push_written(text: &mut String, piece: &Piece<'_>) {
    match piece {
        Piece::Opening(tag) | Piece::Single(tag) => text.push_str(tag.written),
        Piece::Text(written) | Piece::Other(written) => text.push_str(written),
        Piece::Closing(name) => {
            text.push_str("</");
            text.push_str(name);
            text.push('>');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: Syntax = Syntax::NONE
        .with(Feature::HtmlImage)
        .with(Feature::HtmlAdmonition);

    /// `html` with each element written by itself: an image as its tag, an
    /// admonition as `title|content`.
    fn shown(html: &str, syntax: Syntax) -> Option<Vec<String>> {
        let elements = html_elements(html, syntax)?.into_iter();
        let shown = elements.map(|element| match element {
            HtmlElement::Image(tag) => tag.written.to_string(),
            HtmlElement::Admonition(found) => {
                format!("{}|{}", found.title.unwrap_or_default(), found.content)
            }
        });
        Some(shown.collect())
    }

    #[test]
    fn test_html_elements_finds_images_and_admonitions_alone() {
        // Given
        let image = Syntax::NONE.with(Feature::HtmlImage);
        let admonition = Syntax::NONE.with(Feature::HtmlAdmonition);
        let div = "<div class=\"a admonition\">b</div>";
        for (html, syntax, expected) in [
            ("<img a>\n <IMG/>", BOTH, Some(vec!["<img a>", "<IMG/>"])),
            ("<img>", admonition, None),
            (div, admonition, Some(vec!["|b"])),
            (div, image, None),
            ("<img> a", BOTH, None),
            ("<img><!-- a -->", BOTH, None),
            ("<img></div>", BOTH, None),
            ("<img></img>", BOTH, Some(vec!["<img>"])),
            ("<image>", BOTH, None),
            ("<div class=\"admonition\"/>", BOTH, None),
            ("<div>a</div>", BOTH, None),
            ("<div class=admonition>a", BOTH, None),
            ("<div class=admonition><img", BOTH, None),
            ("", BOTH, None),
            ("é", BOTH, None),
        ] {
            // When
            let found = shown(html, syntax);

            // Then
            let expected = expected.map(|it| it.into_iter().map(str::to_string).collect());
            assert_eq!(found, expected, "{html}");
        }
    }

    #[test]
    fn test_an_admonition_has_the_markdown_in_its_title_and_paragraphs() {
        for (content, expected) in [
            ("\n<p class=title>*a*</p>\nb\n", "*a*|b"),
            (
                "<div class='admonition-title'>a <b>c</b></div>d",
                "a <b>c</b>|d",
            ),
            ("a<p class=title>b</p>", "|a\n\nb"),
            ("<p class=title></p>b", "|b"),
            ("<p>a<p>b\nc</p><p>d", "|a\n\n\n\nb\nc\n\n\n\nd"),
            (
                "a\n    <b>c</b>\n    <i>d</i> <u>e</u>",
                "|a\n    <b>c</b>\n<i>d</i> <u>e</u>",
            ),
            ("<div><p>a</p></div>", "|<div><p>a</p></div>"),
            ("<b><i>a</b></u>c", "|<b><i>a</i></b>c"),
            ("<!-- <p> --><br>&amp;", "|<!-- <p> --><br>&amp;"),
            ("", "|"),
        ] {
            // Given
            let html = format!("<div class=\"admonition\">{content}</div>");

            // When / Then
            assert_eq!(
                shown(&html, BOTH),
                Some(vec![expected.to_string()]),
                "{content}"
            );
        }
    }

    #[test]
    fn test_balanced_closes_what_is_open_within_an_element() {
        // Given
        let names = |html: &str| {
            let pieces = balanced(html_tokens(html).expect("whole"))?;
            let mut text = String::new();
            for piece in &pieces {
                push_written(&mut text, piece);
            }
            Some(text)
        };

        // When / Then
        assert_eq!(names("<a><b></a>").as_deref(), Some("<a><b></b></a>"));
        assert_eq!(names("<a></b></br></a>").as_deref(), Some("<a></a>"));
        assert_eq!(names("<p>a<p>b</p>").as_deref(), Some("<p>a</p><p>b</p>"));
        assert_eq!(names("<a>"), None);
        assert_eq!(names("</a>"), None);
    }

    #[test]
    fn test_inner_takes_the_end_of_the_element() {
        // Given
        let pieces = balanced(html_tokens("a<b>c</b></i>d").unwrap_or_default());
        let pieces = pieces.unwrap_or_else(|| {
            vec![
                Piece::Text("a"),
                Piece::Closing("i".to_string()),
                Piece::Text("d"),
            ]
        });
        let mut pieces = pieces.into_iter();

        // When / Then
        assert_eq!(inner(&mut pieces), [Piece::Text("a")]);
        assert_eq!(pieces.next(), Some(Piece::Text("d")));
    }

    #[test]
    fn test_has_class_and_is_space() {
        // Given
        let tag = |html| match html_tokens(html).expect("whole").remove(0) {
            HtmlToken::Opening(tag) => tag,
            token => panic!("a tag: {token:?}"),
        };

        // When / Then
        assert!(has_class(&tag("<a class='b c'>"), &["c"]));
        assert!(!has_class(&tag("<a class id=c>"), &["c"]));
        assert!(is_space(&Piece::Text(" \n ")));
        assert!(!is_space(&Piece::Text("  ")));
        assert!(!is_space(&Piece::Text("a\n")));
    }
}
