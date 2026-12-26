//! The markup of a text in one form for both parsers.

use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use rinx_markdown::{
    Block, BlockKind, Inline, InlineKind, Link, LinkDefinitions, Options, parse, parse_inline,
};

/// What rinx reads in the paragraphs of `text`, each piece but text in braces.
pub fn of_rinx(text: &str) -> String {
    let options = Options::commonmark(1000);
    let document = parse(text, &options);
    let mut definitions = LinkDefinitions::default();
    for definition in document.definitions {
        definitions.enter(definition);
    }
    let paragraph = |block: &Block| {
        let BlockKind::Paragraph(text) = &block.kind else {
            panic!("a paragraph: {block:?}");
        };
        outline(&parse_inline(text, &definitions, &options).nodes)
    };
    document.blocks.iter().map(paragraph).collect()
}

fn outline(inlines: &[Inline]) -> String {
    let piece = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => (*text).to_string(),
        InlineKind::Escaped(character) => character.to_string(),
        InlineKind::Entity(text) => text.clone(),
        InlineKind::Code(code) => format!("{{code {}}}", code.content),
        InlineKind::Math(_)
        | InlineKind::Substitution(_)
        | InlineKind::Role(_)
        | InlineKind::FootnoteReference(_)
        | InlineKind::Typeset(_)
        | InlineKind::Span(_)
        | InlineKind::Strikethrough(_) => {
            panic!("only `CommonMark` is read: {inline:?}")
        }
        InlineKind::Emphasis(content) => format!("{{em {}}}", outline(content)),
        InlineKind::Strong(content) => format!("{{strong {}}}", outline(content)),
        InlineKind::Link(link) => outline_of_link("link", link),
        InlineKind::Image(link) => outline_of_link("image", link),
        InlineKind::Autolink(found) => {
            let start = start_of_link("link", &found.destination(), "");
            format!("{start}{}}}", found.address)
        }
        InlineKind::Html(html) => format!("{{html {html}}}"),
        InlineKind::SoftBreak => "{soft}".to_string(),
        InlineKind::HardBreak => "{hard}".to_string(),
    };
    inlines.iter().map(piece).collect()
}

fn outline_of_link(name: &str, link: &Link) -> String {
    let title = link.target.title().map_or("", |title| &title.text);
    let start = start_of_link(name, link.target.destination(), title);
    format!("{start}{}}}", outline(&link.content))
}

fn start_of_link(name: &str, destination: &str, title: &str) -> String {
    format!("{{{name} {destination:?} {title:?} ")
}

/// The same for what `pulldown-cmark` reads.
pub fn of_pulldown(text: &str) -> String {
    Parser::new(text)
        .map(|event| match event {
            Event::Text(text) => text.to_string(),
            Event::Code(code) => format!("{{code {code}}}"),
            Event::InlineHtml(html) => format!("{{html {html}}}"),
            Event::SoftBreak => "{soft}".to_string(),
            Event::HardBreak => "{hard}".to_string(),
            Event::Start(Tag::Paragraph) | Event::End(TagEnd::Paragraph) => String::new(),
            Event::Start(Tag::Emphasis) => "{em ".to_string(),
            Event::Start(Tag::Strong) => "{strong ".to_string(),
            Event::Start(Tag::Link {
                dest_url, title, ..
            }) => start_of_link("link", &dest_url, &title),
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => start_of_link("image", &dest_url, &title),
            Event::End(TagEnd::Emphasis | TagEnd::Strong | TagEnd::Link | TagEnd::Image) => {
                "}".to_string()
            }
            other => panic!("only paragraphs are generated: {other:?}"),
        })
        .collect()
}
