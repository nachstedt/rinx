//! The syntax tree of the markup within a block's text.

use std::borrow::Cow;
use std::rc::Rc;

use crate::attributes::Attribute;
use crate::definitions::{LinkDefinition, LinkTitle};
use crate::text::ZeroBasedSpan;
use crate::url::normalize_link_text;

/// What [`crate::parse_inline`] reads from a text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inlines<'a> {
    /// The text and markup, in the order written.
    pub nodes: Vec<Inline<'a>>,
    /// The first emphasis or link that nests deeper than
    /// [`Options::nesting_left`](crate::Options::nesting_left) allows, if there
    /// is any. What such markup holds stands in its place, without its effect.
    pub too_deep: Option<ZeroBasedSpan>,
    /// Each destination that no link may lead to, such as `javascript:x`, with
    /// its angle brackets if it has any, in the order written. What would have
    /// been a link is text. [`Document::refused_destinations`] has those of
    /// link definitions.
    ///
    /// [`Document::refused_destinations`]: crate::Document::refused_destinations
    pub refused_destinations: Vec<ZeroBasedSpan>,
}

/// One piece of text or markup and where it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inline<'a> {
    /// All of it, its markers included.
    pub span: ZeroBasedSpan,
    /// What it is.
    pub kind: InlineKind<'a>,
}

/// The kinds of text and markup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineKind<'a> {
    /// Text on one line that stands for itself.
    Text(&'a str),
    /// A punctuation character behind a backslash.
    Escaped(char),
    /// An entity such as `&amp;` or `&#38;`, and what it stands for.
    Entity(String),
    /// What [`Feature::Replacements`](crate::Feature::Replacements) or
    /// [`Feature::SmartQuotes`](crate::Feature::SmartQuotes) puts in place of the
    /// characters written: text like any other.
    Typeset(&'static str),
    /// Text between backticks.
    Code(Code),
    /// `$x$` or `$$x$$`.
    Math(InlineMath),
    /// `{{ name }}`, and what stands between its delimiters without the
    /// whitespace on either side. A line ending in it is a `\n`.
    Substitution(String),
    /// `*text*` or `_text_`, whose markers are one character each.
    Emphasis(Vec<Inline<'a>>),
    /// `**text**` or `__text__`, whose markers are two characters each.
    Strong(Vec<Inline<'a>>),
    /// `~~text~~`, or `~text~` where that is allowed.
    Strikethrough(Vec<Inline<'a>>),
    /// `[text](destination)` or `[text][label]`.
    Link(Box<Link<'a>>),
    /// `![description](destination)` or `![description][label]`.
    Image(Box<Link<'a>>),
    /// `[text]{.class}`.
    Span(SpanOfText<'a>),
    /// `<https://example.org>` or `<someone@example.org>`.
    Autolink(Autolink),
    /// `` {name}`content` ``.
    Role(Role),
    /// `[^label]`: the label, without spaces or line endings. No link stands
    /// around one.
    FootnoteReference(String),
    /// A tag, comment or other piece of raw HTML, which may hold line endings.
    Html(String),
    /// A line ending, with the spaces around it.
    SoftBreak,
    /// A line ending behind a backslash or two spaces, with the spaces around
    /// it.
    HardBreak,
}

/// Text between backticks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    /// How many backticks stand on either side.
    pub marker: usize,
    /// The text, with a space for each line ending, and without one space on
    /// either side if there is one on both.
    pub content: String,
    /// What stands behind it in braces.
    pub attributes: Vec<Attribute>,
}

/// A text that only attributes say something about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanOfText<'a> {
    /// What stands between its brackets.
    pub content: Vec<Inline<'a>>,
    /// What stands behind them in braces, which may be nothing.
    pub attributes: Vec<Attribute>,
}

/// Math within a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineMath {
    /// Whether two `$` stand on either side instead of one: it is shown on
    /// lines of its own.
    pub is_display: bool,
    /// The math as written, its line endings included. It is not empty.
    pub content: String,
    /// Where it stands.
    pub content_span: ZeroBasedSpan,
}

/// Text between backticks with a name before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Role {
    /// The name as written: ASCII letters, digits, `_`, `-`, `+` and `:`.
    pub name: String,
    /// Where it stands between its braces.
    pub name_span: ZeroBasedSpan,
    /// How many backticks stand on either side of the content. It has fewer in
    /// a row, but one more may follow the last.
    pub marker: usize,
    /// The content, with a space for each line ending, and otherwise as
    /// written: neither trimmed nor unescaped. It is not empty.
    pub content: String,
    /// Where it stands.
    pub content_span: ZeroBasedSpan,
}

/// A link or an image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link<'a> {
    /// What stands between the first pair of brackets: the text of a link, or
    /// the description of an image.
    pub content: Vec<Inline<'a>>,
    /// Where that stands. Its end is the place of the closing bracket.
    pub content_span: ZeroBasedSpan,
    /// Where it leads.
    pub target: LinkTarget,
    /// What stands behind it in braces.
    pub attributes: Vec<Attribute>,
}

/// Where a [`Link`] leads, and how that is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// In parentheses.
    Inline {
        /// `None` for `()`.
        destination: Option<LinkDestination>,
        /// The title, unless it is empty.
        title: Option<LinkTitle>,
    },
    /// Through a link definition.
    Reference {
        /// The definition. It is shared, not copied: a short document can refer
        /// to a long one very often.
        definition: Rc<LinkDefinition>,
        /// How the definition is named.
        form: ReferenceForm,
        /// The label between its brackets. That of a collapsed or shortcut
        /// reference is what the link holds.
        label_span: ZeroBasedSpan,
    },
}

/// The destination of a [`LinkTarget::Inline`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkDestination {
    /// The destination, unescaped, but not percent-encoded.
    pub text: String,
    /// The destination as written, its angle brackets included.
    pub span: ZeroBasedSpan,
}

/// How a link names its definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceForm {
    /// `[text][label]`.
    Full,
    /// `[label][]`.
    Collapsed,
    /// `[label]`.
    Shortcut,
}

impl LinkTarget {
    /// The destination, unescaped, but not percent-encoded. Empty for `()`.
    #[must_use]
    pub fn destination(&self) -> &str {
        match self {
            Self::Inline { destination, .. } => {
                destination.as_ref().map_or("", |found| &found.text)
            }
            Self::Reference { definition, .. } => &definition.destination,
        }
    }

    /// The title, unless there is none or an empty one.
    #[must_use]
    pub fn title(&self) -> Option<&LinkTitle> {
        match self {
            Self::Inline { title, .. } => title.as_ref(),
            Self::Reference { definition, .. } => definition.title.as_ref(),
        }
    }
}

/// An address between angle brackets, or on its own where the syntax has that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Autolink {
    /// Whether it is a URL or an email address.
    pub kind: AutolinkKind,
    /// The address as written, without the brackets.
    pub address: String,
    /// What stands behind it in braces.
    pub attributes: Vec<Attribute>,
}

/// What an [`Autolink`] leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutolinkKind {
    /// A URL with its scheme.
    Url,
    /// An email address, without `mailto:`.
    Email,
    /// A page on the web, without `http://`. Never between brackets.
    Host,
}

impl InlineKind<'_> {
    /// The attributes of what may have some.
    pub(crate) const fn attributes_mut(&mut self) -> Option<&mut Vec<Attribute>> {
        match self {
            Self::Code(code) => Some(&mut code.attributes),
            Self::Link(link) | Self::Image(link) => Some(&mut link.attributes),
            Self::Span(span) => Some(&mut span.attributes),
            Self::Autolink(autolink) => Some(&mut autolink.attributes),
            _ => None,
        }
    }
}

impl Autolink {
    /// Where it leads, not percent-encoded.
    #[must_use]
    pub fn destination(&self) -> Cow<'_, str> {
        match self.kind {
            AutolinkKind::Url => Cow::Borrowed(&self.address),
            AutolinkKind::Email => Cow::Owned(format!("mailto:{}", self.address)),
            AutolinkKind::Host => Cow::Owned(format!("http://{}", self.address)),
        }
    }

    /// What it shows: the address, readable.
    #[must_use]
    pub fn text(&self) -> Cow<'_, str> {
        match self.kind {
            AutolinkKind::Url => Cow::Owned(normalize_link_text(&self.address)),
            AutolinkKind::Email => Cow::Borrowed(&self.address),
            AutolinkKind::Host => {
                let text = normalize_link_text(&self.destination());
                let host = text.strip_prefix("http://").map(str::to_string);
                Cow::Owned(host.unwrap_or(text))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::LinkLabel;
    use crate::text::ZeroBasedPosition;

    const NOWHERE: ZeroBasedSpan = {
        let start = ZeroBasedPosition { line: 0, column: 0 };
        ZeroBasedSpan { start, end: start }
    };

    fn title(text: &str) -> LinkTitle {
        LinkTitle {
            text: text.to_string(),
            span: NOWHERE,
        }
    }

    #[test]
    fn test_destination_and_title_of_an_inline_target() {
        // Given
        let destination = LinkDestination {
            text: "/u".to_string(),
            span: NOWHERE,
        };
        let target = LinkTarget::Inline {
            destination: Some(destination),
            title: Some(title("t")),
        };
        let empty = LinkTarget::Inline {
            destination: None,
            title: None,
        };

        // When / Then
        assert_eq!(target.destination(), "/u");
        assert_eq!(target.title(), Some(&title("t")));
        assert_eq!((empty.destination(), empty.title()), ("", None));
    }

    #[test]
    fn test_destination_and_title_of_a_reference_are_the_definition_s() {
        // Given
        let definition = LinkDefinition {
            lines: 0..1,
            label: LinkLabel::new("a").expect("a label"),
            label_span: NOWHERE,
            destination: "/u".to_string(),
            destination_span: NOWHERE,
            title: Some(title("t")),
        };

        // When
        let target = LinkTarget::Reference {
            definition: Rc::new(definition),
            form: ReferenceForm::Shortcut,
            label_span: NOWHERE,
        };

        // Then
        assert_eq!(target.destination(), "/u");
        assert_eq!(target.title(), Some(&title("t")));
    }

    #[test]
    fn test_attributes_mut_knows_what_may_have_some() {
        // Given
        let mut span = InlineKind::Span(SpanOfText {
            content: Vec::new(),
            attributes: Vec::new(),
        });

        // When / Then
        assert_eq!(span.attributes_mut(), Some(&mut Vec::new()));
        assert_eq!(InlineKind::SoftBreak.attributes_mut(), None);
    }

    #[test]
    fn test_destination_of_an_autolink_has_a_scheme() {
        // Given
        let autolink = |kind, address: &str| Autolink {
            kind,
            address: address.to_string(),
            attributes: Vec::new(),
        };

        // When / Then
        let url = autolink(AutolinkKind::Url, "x:y");
        let email = autolink(AutolinkKind::Email, "a@b");
        assert_eq!(url.destination(), "x:y");
        let host = autolink(AutolinkKind::Host, "xn--p1ai.de/%20");
        assert_eq!(email.destination(), "mailto:a@b");
        assert_eq!(host.destination(), "http://xn--p1ai.de/%20");
        assert_eq!((url.text(), email.text()), ("x:y".into(), "a@b".into()));
        assert_eq!(host.text(), "рф.de/ ");
    }
}
