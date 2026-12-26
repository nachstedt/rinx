//! The same for the markup within a text.

use rinx_markdown::{
    Attribute, AttributeName, Feature, Inline, InlineKind, Link, LinkTarget, Options,
    ReferenceForm, Text, ZeroBasedPosition, ZeroBasedSpan, parse_inline,
};

use super::Source;

impl Source<'_> {
    /// Checks what is read from `text`, with little and with much nesting
    /// allowed.
    pub(super) fn check_inlines(&self, text: &Text) {
        let positions = text.positions();
        let (Some(start), Some(end)) = (positions.at(0), positions.end_at(usize::MAX)) else {
            assert_eq!(text.lines(), []);
            return;
        };
        for nesting_left in [1, 20] {
            let inlines = parse_inline(
                text,
                &self.definitions,
                &Options {
                    syntax: self.syntax,
                    ..Options::myst(nesting_left)
                },
            );
            // Markers that lost their effect are in no node.
            let is_whole = inlines.too_deep.is_none();
            if let Some(span) = inlines.too_deep {
                assert!(["*", "_", "~", "["].contains(&self.first(span)), "{span:?}");
            }
            let content = ZeroBasedSpan { start, end };
            let mut at = start;
            for refused in &inlines.refused_destinations {
                assert!(at <= refused.start && refused.start < refused.end);
                at = refused.end;
            }
            assert!(at <= end, "{:?}", inlines.refused_destinations);
            self.check_content(content, &inlines.nodes, is_whole);
        }
    }

    /// Checks `nodes`, all that `content` holds. If `is_whole`, nothing may be
    /// missing between them.
    fn check_content(&self, content: ZeroBasedSpan, nodes: &[Inline], is_whole: bool) {
        let mut at = content.start;
        for node in nodes {
            assert!(node.span.start < node.span.end, "{node:?}");
            assert!(
                at <= node.span.start && node.span.end <= content.end,
                "{node:?}"
            );
            let is_next = self.is_next(at, node.span.start);
            assert!(!is_whole || is_next, "a gap before {node:?}");
            self.check_inline(node, is_whole);
            at = node.span.end;
        }
        assert!(!is_whole || at == content.end, "a gap after {nodes:?}");
    }

    /// Whether nothing stands between `end` and `start`, or only the backslash
    /// of a `\|` in a table cell.
    fn is_next(&self, end: ZeroBasedPosition, start: ZeroBasedPosition) -> bool {
        end == start || start == after(end, 1) && self.from(end).starts_with("\\|")
    }

    fn check_inline(&self, node: &Inline, is_whole: bool) {
        let span = node.span;
        match &node.kind {
            InlineKind::Text(text) => {
                let columns = span.end.column - span.start.column;
                assert!(self.from(span.start).starts_with(text), "{node:?}");
                assert_eq!(
                    (columns, span.end.line),
                    (text.chars().count(), span.start.line)
                );
            }
            InlineKind::Typeset(sign) => self.check_sign(span, sign),
            // In a table cell, one backslash escapes the `|` for the table.
            InlineKind::Escaped('|') if self.from(span.start).starts_with(r"\\|") => {
                assert_eq!(span.end, after(span.start, 3));
            }
            InlineKind::Escaped(character) => {
                assert!(self.from(span.start).starts_with(&format!("\\{character}")));
                assert_eq!(span.end, after(span.start, 2));
            }
            InlineKind::Entity(_) => self.check_ends(span, "&", ";"),
            InlineKind::Code(code) => {
                let marker = "`".repeat(code.marker);
                self.check_attributed(span, &marker, &marker, &code.attributes);
            }
            InlineKind::Substitution(_) => self.check_ends(span, "{{", "}}"),
            InlineKind::Math(math) => {
                let marker = if math.is_display { "$$" } else { "$" };
                self.check_ends(span, marker, marker);
                assert!(self.is_next(after(span.start, marker.len()), math.content_span.start));
                let mut lines = math.content.split('\n');
                let first = lines.next().expect("a line");
                // Spaces may stand for a part of a tab.
                let last = lines.next_back().unwrap_or(first).trim_start_matches(' ');
                self.check_ends(math.content_span, first, last);
                assert!(self.from(math.content_span.end).starts_with(marker));
            }
            InlineKind::Emphasis(content) => self.check_emphasis(span, 1, content, is_whole),
            InlineKind::Strong(content) => self.check_emphasis(span, 2, content, is_whole),
            InlineKind::Strikethrough(content) => {
                let is_double = self.from(span.start).starts_with("~~");
                self.check_emphasis(span, 1 + usize::from(is_double), content, is_whole);
            }
            InlineKind::Link(link) => self.check_link(span, "[", link, is_whole),
            // What is too deep in a description is not reported.
            InlineKind::Image(link) => self.check_link(span, "![", link, false),
            InlineKind::Autolink(found) => {
                if self.from(span.start).starts_with('<') {
                    let written = format!("<{}>", found.address);
                    self.check_attributed(span, &written, ">", &found.attributes);
                } else {
                    let address = &found.address;
                    self.check_attributed(span, address, address, &found.attributes);
                }
            }
            InlineKind::Span(found) => {
                self.check_ends(span, "[", "}");
                self.check_attributes(&found.attributes);
                let start = after(span.start, 1);
                let end = found.content.last().map_or(start, |last| last.span.end);
                assert!(!is_whole || self.from(end).starts_with("]{"));
                self.check_content(ZeroBasedSpan { start, end }, &found.content, is_whole);
            }
            InlineKind::Role(role) => {
                let marker = "`".repeat(role.marker);
                self.check_ends(span, &format!("{{{}}}{marker}", role.name), &marker);
                assert_eq!(role.name_span.start, after(span.start, 1));
                self.check_ends(role.name_span, &role.name, &role.name);
                assert!(
                    self.from(role.name_span.end)
                        .starts_with(&format!("}}{marker}"))
                );
                assert!(role.content_span.start < role.content_span.end);
                assert!(self.from(role.content_span.end).starts_with(&marker));
                let last = role.content.split(' ').next_back().expect("a word");
                self.check_ends(role.content_span, "", last);
            }
            InlineKind::FootnoteReference(label) => {
                let written = format!("[^{label}]");
                self.check_ends(span, &written, &written);
                assert_eq!(span.start.line, span.end.line);
            }
            InlineKind::Html(html) => {
                let line = html.lines().next().expect("a line");
                self.check_ends(span, line, ">");
                assert_eq!(html.matches('\n').count(), span.end.line - span.start.line);
            }
            InlineKind::SoftBreak | InlineKind::HardBreak => {
                let is_hard = node.kind == InlineKind::HardBreak;
                let rest = self.from(span.start);
                assert!(
                    rest.trim_matches(' ').is_empty() || rest == "\\",
                    "{node:?}"
                );
                let may_be_hard = rest.len() >= 2 || rest == "\\";
                let reads_spaces = self.syntax.has(Feature::LineEnding);
                assert!(is_hard == may_be_hard || !is_hard && !reads_spaces);
                assert_eq!(span.end.line, span.start.line + 1);
            }
        }
    }

    /// Checks that `sign` may stand for what is written at `span`.
    fn check_sign(&self, span: ZeroBasedSpan, sign: &str) {
        assert_eq!(span.start.line, span.end.line);
        let length = span.end.column - span.start.column;
        let written: String = self.from(span.start).chars().take(length).collect();
        let is_right = match sign {
            "“" | "”" => written == "\"",
            "‘" | "’" => written == "'",
            "©" | "®" | "™" => ["(c)", "(r)", "(tm)"].contains(&&*written.to_lowercase()),
            "±" => written == "+-",
            "–" => written == "--",
            "—" => written == "---",
            "…" => length > 1 && written.trim_matches('.').is_empty(),
            "," => length > 1 && written.trim_matches(',').is_empty(),
            ".." => written == "…" || length > 2 && written.trim_matches('.').is_empty(),
            _ => written.starts_with(['?', '!']) && sign.starts_with(['?', '!']),
        };
        assert!(is_right, "{sign} for {written}");
    }

    fn check_emphasis(
        &self,
        span: ZeroBasedSpan,
        width: usize,
        content: &[Inline],
        is_whole: bool,
    ) {
        let marker = self.first(span).repeat(width);
        assert!(
            ["*", "_", "**", "__", "~", "~~"].contains(&marker.as_str()),
            "{span:?}"
        );
        self.check_ends(span, &marker, &marker);
        let content_span = ZeroBasedSpan {
            start: after(span.start, width),
            end: ZeroBasedPosition {
                column: span.end.column - width,
                ..span.end
            },
        };
        self.check_content(content_span, content, is_whole);
    }

    fn check_link(&self, span: ZeroBasedSpan, open: &str, link: &Link, is_whole: bool) {
        assert!(self.is_next(after(span.start, open.len()), link.content_span.start));
        self.check_content(link.content_span, &link.content, is_whole);
        let target = self.from(link.content_span.end);
        match &link.target {
            LinkTarget::Inline { destination, title } => {
                self.check_attributed(span, open, ")", &link.attributes);
                assert!(target.starts_with("]("), "{link:?}");
                let mut at = after(link.content_span.end, 2);
                if let Some(destination) = destination {
                    assert!(at <= destination.span.start);
                    at = destination.span.end;
                }
                if let Some(title) = title {
                    assert!(at < title.span.start);
                    let quote = self.first(title.span);
                    self.check_ends(title.span, quote, if quote == "(" { ")" } else { quote });
                    at = title.span.end;
                }
                assert!(at < span.end);
            }
            LinkTarget::Reference {
                definition,
                form,
                label_span,
            } => {
                self.check_attributed(span, open, "]", &link.attributes);
                assert_eq!(
                    self.definitions.get(&definition.label).as_ref(),
                    Some(definition)
                );
                let (start, target_start) = match form {
                    ReferenceForm::Full => (after(link.content_span.end, 2), "]["),
                    ReferenceForm::Collapsed => (link.content_span.start, "][]"),
                    ReferenceForm::Shortcut => (link.content_span.start, "]"),
                };
                assert!(target.starts_with(target_start), "{link:?}");
                assert!(self.is_next(start, label_span.start));
                assert!(self.from(label_span.end).starts_with(']'), "{link:?}");
            }
        }
    }

    /// Checks the ends of `span`, which are those of `attributes` if there are any.
    fn check_attributed(
        &self,
        span: ZeroBasedSpan,
        start: &str,
        end: &str,
        attributes: &[Attribute],
    ) {
        self.check_ends(span, start, "");
        // Braces with nothing in them give no attribute.
        assert!(
            self.ends_with(span, end) || self.ends_with(span, "}"),
            "{span:?}"
        );
        self.check_attributes(attributes);
    }

    /// Checks that each of `attributes` stands where it says.
    pub(super) fn check_attributes(&self, attributes: &[Attribute]) {
        for found in attributes {
            let (sign, key) = match &found.name {
                AttributeName::Id => ("#", "id"),
                AttributeName::Class => (".", "class"),
                AttributeName::Key(key) => ("", key.as_str()),
            };
            let has_sign = !sign.is_empty() && self.first(found.span) == sign;
            self.check_ends(found.span, if has_sign { sign } else { key }, "");
            let mut lines = found.value.split('\n');
            let first = lines.next().unwrap_or_default();
            let last = lines.next_back().unwrap_or(first).trim_start();
            self.check_ends(found.value_span, first, last);
        }
    }

    /// The first character of `span`.
    fn first(&self, span: ZeroBasedSpan) -> &str {
        let rest = self.from(span.start);
        let length = rest.chars().next().map_or(0, char::len_utf8);
        &rest[..length]
    }

    /// Checks that `start` stands at the start of `span` and `end` at its end,
    /// either as written or without the backslash of each `\|`, as in a table
    /// cell.
    fn check_ends(&self, span: ZeroBasedSpan, start: &str, end: &str) {
        let written = self.from(span.start);
        assert!(
            written.starts_with(start) || written.replace("\\|", "|").starts_with(start),
            "{start} at {span:?}"
        );
        assert!(
            self.ends_with(span, end),
            "{end} before the end of {span:?}"
        );
    }

    /// Whether `end` stands before the end of `span`, as in [`check_ends`](Self::check_ends).
    fn ends_with(&self, span: ZeroBasedSpan, end: &str) -> bool {
        let rest = self.from(span.end);
        let line = self.lines[span.end.line];
        let before = &line[..line.len() - rest.len()];
        before.ends_with(end) || before.replace("\\|", "|").ends_with(end)
    }
}

/// The place `columns` characters after `position`.
const fn after(position: ZeroBasedPosition, columns: usize) -> ZeroBasedPosition {
    ZeroBasedPosition {
        line: position.line,
        column: position.column + columns,
    }
}
