//! The HTML of a document, as the specification's examples have it
//! (markdown-it's `renderer`), and as the plugins write theirs. Only footnotes
//! have none.

#[path = "../plain_text/mod.rs"]
mod plain_text;

use crate::merged::merged;

use rinx_markdown::{
    Alert, Alignment, Attribute, Block, BlockKind, DefinitionList, Document, FenceCharacter,
    Inline, InlineKind, Link, LinkDefinitions, List, ListKind, MathBlock, Options, Table, TableRow,
    Text, normalize, normalize_link, parse, parse_inline,
};

/// The HTML of `source`, read with `options`.
pub fn html(source: &str, options: Options) -> String {
    let source = normalize(source);
    let Document {
        blocks,
        definitions: found,
        ..
    } = parse(&source, &options);
    let mut definitions = LinkDefinitions::default();
    for definition in found {
        definitions.enter(definition);
    }
    let mut writer = Writer {
        definitions: &definitions,
        options,
        html: String::new(),
        checkbox: None,
    };
    writer.blocks(&blocks, false);
    writer.html
}

struct Writer<'d> {
    definitions: &'d LinkDefinitions,
    options: Options,
    html: String,
    /// The box to check off before the next text, and whether it is.
    checkbox: Option<bool>,
}

impl Writer<'_> {
    /// Writes `parts` one after the other.
    fn write(&mut self, parts: &[&str]) {
        self.html.extend(parts.iter().copied());
    }

    /// Writes `blocks`, those of an item of a tight list if `in_tight_list`.
    fn blocks(&mut self, blocks: &[Block], in_tight_list: bool) {
        let mut given: Vec<Attribute> = Vec::new();
        for (index, block) in blocks.iter().enumerate() {
            if let BlockKind::Attributes(found) = &block.kind {
                given.extend(found.iter().cloned());
                continue;
            }
            let given = std::mem::take(&mut given);
            let own = attributes(&given, "");
            let is_last = index + 1 == blocks.len();
            match &block.kind {
                BlockKind::Attributes(_) => unreachable!("handled above"),
                BlockKind::Paragraph(text) if in_tight_list => {
                    self.text(text);
                    self.write(&[if is_last { "" } else { "\n" }]);
                }
                BlockKind::Paragraph(text) => {
                    self.write(&["<p", &own, ">"]);
                    self.text(text);
                    self.write(&["</p>\n"]);
                }
                BlockKind::Heading { level, text } => {
                    let level = level.number().to_string();
                    self.write(&["<h", &level, &own, ">"]);
                    self.text(text);
                    self.write(&["</h", &level, ">\n"]);
                }
                BlockKind::ThematicBreak => self.write(&["<hr />\n"]),
                BlockKind::IndentedCode(text) => self.code(&own, text),
                BlockKind::Fence(fence) => {
                    let info = unescaped(fence.info.text);
                    let prefix = match fence.character {
                        FenceCharacter::Colon => "block",
                        FenceCharacter::Backtick | FenceCharacter::Tilde => "language",
                    };
                    let name = info.split_whitespace().next();
                    let class = name.map(|name| format!("{prefix}-{name}"));
                    let own = attributes(&given, class.as_deref().unwrap_or_default());
                    self.code(&own, &fence.content);
                }
                BlockKind::Substitution(content) => {
                    let content = escaped(content.text);
                    self.write(&["<div class=\"substitution\" text=\"", &content, "\" />\n"]);
                }
                BlockKind::Math(math) => self.math(math),
                BlockKind::Environment(math) => {
                    let content = escaped(&math.content.joined());
                    self.write(&["<div class=\"math amsmath\">\n", &content, "\n</div>\n"]);
                }
                BlockKind::BlockQuote(blocks) => {
                    // The specification has a line ending in one without content.
                    let is_bare = !blocks.is_empty() && shows_nothing(blocks);
                    let end = if is_bare { ">" } else { ">\n" };
                    self.write(&["<blockquote", &own, end]);
                    self.blocks(blocks, false);
                    self.write(&["</blockquote>\n"]);
                }
                BlockKind::Alert(found) => self.alert(found),
                BlockKind::List(list) => self.list(list, &own),
                BlockKind::DefinitionList(list) => self.definitions(list),
                BlockKind::Html(text) => self.write(&[&text.joined(), "\n"]),
                BlockKind::FrontMatter(_) => {}
                BlockKind::Table(table) => self.table(table),
                BlockKind::Comment(text) => {
                    let text = text.joined();
                    let lines: Vec<&str> = text.split('\n').map(str::trim_start).collect();
                    self.write(&["<!-- ", &escaped(&lines.join("\n")), " -->"]);
                }
                BlockKind::BlockBreak(_) => self.write(&["<hr class=\"myst-block\" />\n"]),
                BlockKind::Target(label) => {
                    let label = escaped(label.text);
                    self.write(&["<div class=\"myst-target\"><a href=\"#", &label, "\">"]);
                    self.write(&["(", &label, ")=</a></div>"]);
                }
                BlockKind::Footnote(found) => panic!("a footnote has no HTML: {found:?}"),
                BlockKind::TooDeep(text) => panic!("too deep: {text:?}"),
            }
        }
    }

    fn math(&mut self, math: &MathBlock) {
        let (mut id, mut link) = (String::new(), String::new());
        if let Some(label) = math.label {
            let words: Vec<&str> = label.text.split_whitespace().collect();
            let label = escaped(&words.join("-"));
            id = format!("id=\"{label}\" ");
            let title = "Permalink to this equation";
            link = format!("<a href=\"#{label}\" class=\"mathlabel\" title=\"{title}\">¶</a>\n");
        }
        let content = escaped(math.content.joined().trim());
        let start = format!("<div {id}class=\"math block\">\n{link}");
        self.write(&[&start, &content, "\n</div>\n"]);
    }

    fn alert(&mut self, alert: &Alert) {
        let name = format!("{:?}", alert.kind);
        let class = name.to_lowercase();
        self.write(&[
            "<div class=\"markdown-alert markdown-alert-",
            &class,
            "\">\n",
        ]);
        self.write(&["<p class=\"markdown-alert-title\">", &name, "</p>\n"]);
        self.blocks(&alert.blocks, false);
        self.write(&["</div>\n"]);
    }

    fn list(&mut self, list: &List, own: &str) {
        let (start, end) = match list.kind {
            ListKind::Bullet(_) => ("<ul>\n".to_string(), "</ul>\n"),
            ListKind::Ordered { start: 1, .. } => ("<ol>\n".to_string(), "</ol>\n"),
            ListKind::Ordered { start, .. } => (format!("<ol start=\"{start}\">\n"), "</ol>\n"),
        };
        let has_tasks = list.items.iter().any(|item| item.task.is_some());
        let class = " class=\"contains-task-list\"";
        let start = start.trim_end_matches(">\n");
        self.write(&[start, own, if has_tasks { class } else { "" }, ">\n"]);
        for item in &list.items {
            let starts_with_text = matches!(
                item.blocks.first(),
                Some(Block {
                    kind: BlockKind::Paragraph(_),
                    ..
                }) if list.tight
            );
            let is_bare = starts_with_text || shows_nothing(&item.blocks);
            let class = item.task.map(|_| " class=\"task-list-item\"");
            self.write(&["<li", class.unwrap_or_default(), ">"]);
            self.write(&[if is_bare { "" } else { "\n" }]);
            // It stands in the paragraph the item starts with.
            self.checkbox = item.task.map(|task| task.is_done);
            self.blocks(&item.blocks, list.tight);
            self.write(&["</li>\n"]);
        }
        self.write(&[end]);
    }

    fn definitions(&mut self, list: &DefinitionList) {
        self.write(&["<dl>\n"]);
        for item in &list.items {
            self.write(&["<dt>"]);
            self.text(&item.term);
            self.write(&["</dt>\n"]);
            for definition in &item.definitions {
                let starts_with_text = matches!(
                    definition.blocks.first(),
                    Some(Block {
                        kind: BlockKind::Paragraph(_),
                        ..
                    }) if list.tight
                );
                let is_bare = starts_with_text || shows_nothing(&definition.blocks);
                self.write(&["<dd>", if is_bare { "" } else { "\n" }]);
                self.blocks(&definition.blocks, list.tight);
                self.write(&["</dd>\n"]);
            }
        }
        self.write(&["</dl>\n"]);
    }

    fn table(&mut self, table: &Table) {
        self.write(&["<table>\n<thead>\n"]);
        self.row("th", &table.head, &table.alignments);
        self.write(&["</thead>\n"]);
        if !table.rows.is_empty() {
            self.write(&["<tbody>\n"]);
            for row in &table.rows {
                self.row("td", row, &table.alignments);
            }
            self.write(&["</tbody>\n"]);
        }
        self.write(&["</table>\n"]);
    }

    fn row(&mut self, name: &str, row: &TableRow, alignments: &[Option<Alignment>]) {
        self.write(&["<tr>\n"]);
        for (index, alignment) in alignments.iter().enumerate() {
            let style = match alignment {
                None => "",
                Some(Alignment::Left) => " style=\"text-align:left\"",
                Some(Alignment::Center) => " style=\"text-align:center\"",
                Some(Alignment::Right) => " style=\"text-align:right\"",
            };
            self.write(&["<", name, style, ">"]);
            if let Some(cell) = row.cells.get(index) {
                self.text(cell);
            }
            self.write(&["</", name, ">\n"]);
        }
        self.write(&["</tr>\n"]);
    }

    fn code(&mut self, own: &str, text: &Text) {
        self.write(&["<pre><code", own]);
        let end = if text.lines().is_empty() { "" } else { "\n" };
        self.write(&[">", &escaped(&text.joined()), end, "</code></pre>\n"]);
    }

    fn text(&mut self, text: &Text) {
        if let Some(is_done) = self.checkbox.take() {
            self.write(&[
                "<input class=\"task-list-item-checkbox\" disabled=\"\" type=\"checkbox\"",
            ]);
            self.write(&[if is_done { " checked=\"\"" } else { "" }, " /> "]);
        }
        let inlines = parse_inline(text, self.definitions, &self.options);
        self.inlines(&inlines.nodes);
    }

    fn inlines(&mut self, inlines: &[Inline]) {
        for inline in inlines {
            match &inline.kind {
                InlineKind::Text(text) => self.write(&[&escaped(text)]),
                InlineKind::Typeset(text) => self.write(&[text]),
                InlineKind::Escaped(character) => self.write(&[&escaped(&character.to_string())]),
                InlineKind::Entity(text) => self.write(&[&escaped(text)]),
                InlineKind::Code(code) => {
                    let own = attributes(&code.attributes, "");
                    self.write(&["<code", &own, ">", &escaped(&code.content), "</code>"]);
                }
                InlineKind::Role(role) => {
                    self.write(&["<code class=\"myst role\">{", &role.name, "}["]);
                    self.write(&[&escaped(&role.content), "]</code>"]);
                }
                InlineKind::FootnoteReference(label) => {
                    panic!("a footnote has no HTML: {label}")
                }
                InlineKind::Span(span) => {
                    self.write(&["<span", &attributes(&span.attributes, ""), ">"]);
                    self.inlines(&span.content);
                    self.write(&["</span>"]);
                }
                InlineKind::Emphasis(content) => self.element("em", content),
                InlineKind::Strong(content) => self.element("strong", content),
                InlineKind::Substitution(content) => {
                    let content = escaped(content);
                    self.write(&["<span class=\"substitution\" text=\"", &content, "\" />"]);
                }
                InlineKind::Math(math) => {
                    let tag = if math.is_display { "div" } else { "span" };
                    let content = escaped(math.content.trim());
                    self.write(&["<", tag, " class=\"math inline\">", &content]);
                    self.write(&["</", tag, ">"]);
                }
                InlineKind::Strikethrough(content) => self.element("s", content),
                InlineKind::Link(link) => {
                    let own = title(link) + &attributes(&link.attributes, "");
                    self.write(&["<a href=\"", &destination(link), "\"", &own, ">"]);
                    self.inlines(&link.content);
                    self.write(&["</a>"]);
                }
                InlineKind::Image(link) => {
                    let description = escaped(&plain_text::of(&link.content));
                    let source = destination(link);
                    self.write(&["<img src=\"", &source, "\" alt=\"", &description, "\""]);
                    self.write(&[&title(link), &attributes(&link.attributes, ""), " />"]);
                }
                InlineKind::Autolink(autolink) => {
                    let destination = escaped(&normalize_link(&autolink.destination()));
                    let text = escaped(&autolink.text());
                    self.write(&["<a href=\"", &destination, "\">", &text, "</a>"]);
                }
                InlineKind::Html(html) => self.write(&[html]),
                InlineKind::SoftBreak => self.write(&["\n"]),
                InlineKind::HardBreak => self.write(&["<br />\n"]),
            }
        }
    }

    fn element(&mut self, name: &str, content: &[Inline]) {
        self.write(&["<", name, ">"]);
        self.inlines(content);
        self.write(&["</", name, ">"]);
    }
}

/// Whether `blocks` are attributes at most, which are about nothing then.
fn shows_nothing(blocks: &[Block]) -> bool {
    let is_attributes = |block: &Block| matches!(block.kind, BlockKind::Attributes(_));
    blocks.iter().all(is_attributes)
}

/// `found` as they stand in a tag, with `class` behind the classes among them.
fn attributes(found: &[Attribute], class: &str) -> String {
    let mut merged = merged(found);
    if !class.is_empty() {
        let own = merged.remove("class").map(|own| own + " ");
        merged.insert("class".to_string(), own.unwrap_or_default() + class);
    }
    let written: Vec<_> = merged
        .iter()
        .map(|(key, value)| format!(" {key}=\"{}\"", escaped(value)))
        .collect();
    written.concat()
}

/// The `href` or `src` of `link`.
fn destination(link: &Link) -> String {
    escaped(&normalize_link(link.target.destination()))
}

/// The `title` attribute of `link`, if it has one.
fn title(link: &Link) -> String {
    let title = link.target.title();
    title.map_or(String::new(), |title| {
        format!(" title=\"{}\"", escaped(&title.text))
    })
}

/// `text` with its escapes and entities replaced. The tree leaves them in a
/// fence's info string, as `MyST` does not replace them there.
fn unescaped(text: &str) -> String {
    // A link's title follows the same rules. The space keeps a backslash at the
    // end from escaping the quote.
    let line = format!("[a](b \"{} \")", text.replace('"', "&quot;"));
    let document = parse(&line, &Options::commonmark(0));
    let [block] = &document.blocks[..] else {
        panic!("a paragraph: {document:?}");
    };
    let BlockKind::Paragraph(text) = &block.kind else {
        panic!("a paragraph: {block:?}");
    };
    let definitions = LinkDefinitions::default();
    let inlines = parse_inline(text, &definitions, &Options::commonmark(1));
    let InlineKind::Link(found) = &inlines.nodes[0].kind else {
        panic!("a link: {inlines:?}");
    };
    let title = found.target.title();
    title.map_or(String::new(), |title| title.text.trim_end().to_string())
}

/// `text` with the characters replaced that HTML reads as markup.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
