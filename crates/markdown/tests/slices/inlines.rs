//! The same for the markup within a text.

use rinx_markdown::{
    Inline, InlineKind, Link, LinkTarget, Options, ReferenceForm, Text, ZeroBasedPosition,
    ZeroBasedSpan, parse_inline,
};

use super::Source;

impl Source<'_> {
    /// Checks what is read from `text`, with little and with much nesting
    /// allowed.
    pub(super) fn check_inlines(&self, text: &Text) {
        let positions = text.positions();
        let (Some(start), Some(end)) = (positions.at(0), positions.at(usize::MAX)) else {
            assert_eq!(text.lines(), []);
            return;
        };
        for nesting_left in [1, 20] {
            let inlines = parse_inline(text, &self.definitions, &Options { nesting_left });
            // Markers that lost their effect are in no node.
            let is_whole = inlines.too_deep.is_none();
            if let Some(span) = inlines.too_deep {
                assert!(["*", "_", "["].contains(&self.first(span)), "{span:?}");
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
            assert!(!is_whole || at == node.span.start, "a gap before {node:?}");
            self.check_inline(node, is_whole);
            at = node.span.end;
        }
        assert!(!is_whole || at == content.end, "a gap after {nodes:?}");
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
            InlineKind::Escaped(character) => {
                assert!(self.from(span.start).starts_with(&format!("\\{character}")));
                assert_eq!(span.end, after(span.start, 2));
            }
            InlineKind::Entity(_) => self.check_ends(span, "&", ";"),
            InlineKind::Code(code) => {
                let marker = "`".repeat(code.marker);
                self.check_ends(span, &marker, &marker);
            }
            InlineKind::Emphasis(content) => self.check_emphasis(span, 1, content, is_whole),
            InlineKind::Strong(content) => self.check_emphasis(span, 2, content, is_whole),
            InlineKind::Link(link) => self.check_link(span, "[", link, is_whole),
            // What is too deep in a description is not reported.
            InlineKind::Image(link) => self.check_link(span, "![", link, false),
            InlineKind::Autolink(found) => {
                self.check_ends(span, &format!("<{}>", found.address), ">");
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
                assert_eq!(is_hard, rest.len() >= 2 || rest == "\\");
                assert_eq!(span.end.line, span.start.line + 1);
            }
        }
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
            ["*", "_", "**", "__"].contains(&marker.as_str()),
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
        assert_eq!(link.content_span.start, after(span.start, open.len()));
        self.check_content(link.content_span, &link.content, is_whole);
        let target = self.from(link.content_span.end);
        match &link.target {
            LinkTarget::Inline { destination, title } => {
                self.check_ends(span, open, ")");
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
                self.check_ends(span, open, "]");
                assert_eq!(self.definitions.get(&definition.label), Some(definition));
                let (start, target_start) = match form {
                    ReferenceForm::Full => (after(link.content_span.end, 2), "]["),
                    ReferenceForm::Collapsed => (link.content_span.start, "][]"),
                    ReferenceForm::Shortcut => (link.content_span.start, "]"),
                };
                assert!(target.starts_with(target_start), "{link:?}");
                assert_eq!(label_span.start, start);
                assert!(self.from(label_span.end).starts_with(']'), "{link:?}");
            }
        }
    }

    /// The first character of `span`.
    fn first(&self, span: ZeroBasedSpan) -> &str {
        let rest = self.from(span.start);
        let length = rest.chars().next().map_or(0, char::len_utf8);
        &rest[..length]
    }

    /// Checks that `start` stands at the start of `span` and `end` at its end.
    fn check_ends(&self, span: ZeroBasedSpan, start: &str, end: &str) {
        assert!(
            self.from(span.start).starts_with(start),
            "{start} at {span:?}"
        );
        let rest = self.from(span.end);
        let line = self.lines[span.end.line];
        let before = &line[..line.len() - rest.len()];
        assert!(before.ends_with(end), "{end} before the end of {span:?}");
    }
}

/// The place `columns` characters after `position`.
const fn after(position: ZeroBasedPosition, columns: usize) -> ZeroBasedPosition {
    ZeroBasedPosition {
        line: position.line,
        column: position.column + columns,
    }
}
