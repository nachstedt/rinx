//! What a caller decides about how a text is read.

/// How [`parse`](crate::parse) and [`parse_inline`](crate::parse_inline) read
/// a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// How many quotes, list items and footnotes may stand inside each other.
    /// What nests deeper is kept unread as
    /// [`BlockKind::TooDeep`](crate::BlockKind::TooDeep). 0 allows none. For
    /// [`parse_inline`](crate::parse_inline), how many emphases and links may;
    /// see [`Inlines::too_deep`](crate::Inlines::too_deep).
    ///
    /// Reading and everything done with the tree recurses this deep, so the
    /// caller, who may be reading the content of a block itself, decides. For
    /// that reason there is no default: a caller that forgot about the blocks
    /// around the text would allow too many. Nor is there an upper limit: with
    /// hundreds of thousands, a text that nests as deep overflows the stack.
    pub nesting_left: usize,
    /// What is read.
    pub syntax: Syntax,
    /// What stands twice on either side of a substitution, if those are read.
    pub substitution: SubstitutionDelimiters,
}

impl Options {
    /// Options for `CommonMark` alone.
    #[must_use]
    pub const fn commonmark(nesting_left: usize) -> Self {
        Self {
            nesting_left,
            syntax: Syntax::COMMONMARK,
            substitution: SubstitutionDelimiters::BRACES,
        }
    }

    /// Options for a whole `MyST` document without optional syntax.
    #[must_use]
    pub const fn myst(nesting_left: usize) -> Self {
        Self {
            nesting_left,
            syntax: Syntax::MYST,
            substitution: SubstitutionDelimiters::BRACES,
        }
    }
}

/// The characters of which two stand on either side of a substitution: `{` and
/// `}` for `{{ name }}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubstitutionDelimiters {
    /// The one before it.
    pub open: char,
    /// The one behind it, which may be the same.
    pub close: char,
}

impl SubstitutionDelimiters {
    /// Those of MyST-Parser unless it is told otherwise.
    pub const BRACES: Self = Self {
        open: '{',
        close: '}',
    };

    /// Each of them twice, as they are written.
    pub(crate) fn doubled(self) -> [String; 2] {
        [self.open, self.close].map(|delimiter| [delimiter; 2].iter().collect())
    }
}

impl Default for SubstitutionDelimiters {
    fn default() -> Self {
        Self::BRACES
    }
}

/// A piece of syntax that can be turned on or off by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    /// Code by its indentation. Without it, any other block may be indented as
    /// far.
    IndentedCode,
    /// Code between ```` ``` ```` or `~~~`.
    Fence,
    /// `> quote`.
    BlockQuote,
    /// `***`.
    ThematicBreak,
    /// `- item` and `1. item`.
    List,
    /// `[label]: destination`.
    LinkDefinition,
    /// Raw HTML as a block.
    HtmlBlock,
    /// `# Heading`.
    Heading,
    /// A heading by the line below it.
    UnderlinedHeading,
    /// A hard line break by two spaces at the end of a line.
    LineEnding,
    /// `\*`.
    Escape,
    /// Code between backticks.
    Code,
    /// `*emphasis*` and `**strong emphasis**`.
    Emphasis,
    /// `[text](destination)` and `[text][label]`.
    Link,
    /// `![description](destination)`.
    Image,
    /// `<https://example.org>`.
    Autolink,
    /// Raw HTML within a text.
    InlineHtml,
    /// `&amp;`.
    Entity,
    /// Metadata between `---` lines at the start of the text. The content of a
    /// directive may start with `---` as well, so it is read without this.
    FrontMatter,
    /// Tables written with `|`.
    Table,
    /// `% comment`.
    LineComment,
    /// `+++`.
    BlockBreak,
    /// `(label)=`.
    Target,
    /// `` {name}`content` ``.
    Role,
    /// `[^label]: text`.
    Footnote,
    /// `[^label]`.
    FootnoteReference,
    /// A fence of `:::`, whose content is not only code.
    ColonFence,
    /// That one closes only with as many colons as it opened with.
    ExactColonFence,
    /// `> [!NOTE]`.
    Alert,
    /// A term with `: definition` below.
    DefinitionList,
    /// `- [ ] item`.
    TaskList,
    /// `~~text~~`.
    Strikethrough,
    /// That one may have one `~` on either side too, and three or more in a
    /// row are text.
    SingleTilde,
    /// `$$x$$` as a block.
    MathBlock,
    /// `$x$`.
    InlineMath,
    /// That a block of math may have a label: `$$x$$ (label)`.
    MathLabels,
    /// That whitespace may stand next to a `$` within math: `$ x $`.
    MathSpaces,
    /// That a digit may stand next to a `$` outside of math: `1$x$2`.
    MathDigits,
    /// `$$x$$` within a text.
    DoubleInlineMath,
    /// `\begin{align}`.
    AmsMath,
    /// Signs for what is written with several characters: `(c)`, `...`, `--`.
    Replacements,
    /// Curly quotes for straight ones.
    SmartQuotes,
    /// Addresses without brackets, as linkify-it finds them.
    Linkify,
    /// That these may be written without a scheme: `example.org`.
    FuzzyLinks,
    /// `www.example.org`, as GitHub reads it.
    GfmWww,
    /// `https://example.org`, as GitHub reads it.
    GfmProtocol,
    /// `me@example.org`, as GitHub reads it.
    GfmEmail,
    /// `{{ name }}` alone on a line.
    SubstitutionBlock,
    /// `{{ name }}` within a text.
    SubstitutionInline,
    /// `[text]{.class}`.
    Span,
    /// `{.class}` behind code, a link, an image or a [`Span`](Self::Span).
    InlineAttributes,
    /// `{.class}` behind an image alone.
    ImageAttributes,
    /// `{.class}` alone on a line, about the block below.
    BlockAttributes,
    /// An `<img>` is an image like any other. The grammar gives it as HTML, of
    /// which [`html_tokens`](crate::html_tokens) makes tags.
    HtmlImage,
    /// A `<div class="admonition">` is an admonition. So is this one.
    HtmlAdmonition,
}

impl Feature {
    /// Every feature.
    pub const ALL: [Self; 55] = [
        Self::IndentedCode,
        Self::Fence,
        Self::BlockQuote,
        Self::ThematicBreak,
        Self::List,
        Self::LinkDefinition,
        Self::HtmlBlock,
        Self::Heading,
        Self::UnderlinedHeading,
        Self::LineEnding,
        Self::Escape,
        Self::Code,
        Self::Emphasis,
        Self::Link,
        Self::Image,
        Self::Autolink,
        Self::InlineHtml,
        Self::Entity,
        Self::FrontMatter,
        Self::Table,
        Self::LineComment,
        Self::BlockBreak,
        Self::Target,
        Self::Role,
        Self::Footnote,
        Self::FootnoteReference,
        Self::ColonFence,
        Self::ExactColonFence,
        Self::Alert,
        Self::DefinitionList,
        Self::TaskList,
        Self::Strikethrough,
        Self::SingleTilde,
        Self::MathBlock,
        Self::InlineMath,
        Self::MathLabels,
        Self::MathSpaces,
        Self::MathDigits,
        Self::DoubleInlineMath,
        Self::AmsMath,
        Self::Replacements,
        Self::SmartQuotes,
        Self::Linkify,
        Self::FuzzyLinks,
        Self::GfmWww,
        Self::GfmProtocol,
        Self::GfmEmail,
        Self::SubstitutionBlock,
        Self::SubstitutionInline,
        Self::Span,
        Self::InlineAttributes,
        Self::ImageAttributes,
        Self::BlockAttributes,
        Self::HtmlImage,
        Self::HtmlAdmonition,
    ];

    /// The one with this [`name`](Self::name).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|it| it.name() == name)
    }

    /// What the rule of markdown-it called `name` reads. There is nothing for a
    /// rule that reads nothing by itself, such as `text`.
    #[must_use]
    pub fn of_rule(name: &str) -> Option<Syntax> {
        if name == "attr" {
            // One rule within texts, set up for different markup, and one for blocks.
            let all = [
                Self::InlineAttributes,
                Self::ImageAttributes,
                Self::BlockAttributes,
            ];
            return Some(all.into_iter().collect());
        }
        let feature = Self::from_name(name).filter(|it| it.is_rule())?;
        Some(Syntax::NONE.with(feature))
    }

    /// Whether a rule of markdown-it reads it, and not just reads otherwise
    /// with it.
    const fn is_rule(self) -> bool {
        !matches!(
            self,
            Self::ExactColonFence
                | Self::Alert
                | Self::TaskList
                | Self::SingleTilde
                | Self::MathLabels
                | Self::MathSpaces
                | Self::MathDigits
                | Self::DoubleInlineMath
                | Self::FuzzyLinks
                | Self::InlineAttributes
                | Self::ImageAttributes
                | Self::BlockAttributes
                | Self::HtmlImage
                | Self::HtmlAdmonition
        )
    }

    /// The name of the rule of markdown-it that reads it, or MyST-Parser's for
    /// what changes how one reads.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::IndentedCode => "code",
            Self::Fence => "fence",
            Self::BlockQuote => "blockquote",
            Self::ThematicBreak => "hr",
            Self::List => "list",
            Self::LinkDefinition => "reference",
            Self::HtmlBlock => "html_block",
            Self::Heading => "heading",
            Self::UnderlinedHeading => "lheading",
            Self::LineEnding => "newline",
            Self::Escape => "escape",
            Self::Code => "backticks",
            Self::Emphasis => "emphasis",
            Self::Link => "link",
            Self::Image => "image",
            Self::Autolink => "autolink",
            Self::InlineHtml => "html_inline",
            Self::Entity => "entity",
            Self::FrontMatter => "front_matter",
            Self::Table => "table",
            Self::LineComment => "myst_line_comment",
            Self::BlockBreak => "myst_block_break",
            Self::Target => "myst_target",
            Self::Role => "myst_role",
            Self::Footnote => "footnote_def",
            Self::FootnoteReference => "footnote_ref",
            Self::ColonFence => "colon_fence",
            Self::ExactColonFence => "colon_fence_exact_match",
            Self::Alert => "alert",
            Self::DefinitionList => "deflist",
            Self::TaskList => "tasklist",
            Self::Strikethrough => "strikethrough",
            Self::SingleTilde => "strikethrough_single_tilde",
            Self::MathBlock => "math_block",
            Self::InlineMath => "math_inline",
            Self::MathLabels => "dmath_allow_labels",
            Self::MathSpaces => "dmath_allow_space",
            Self::MathDigits => "dmath_allow_digits",
            Self::DoubleInlineMath => "dmath_double_inline",
            Self::AmsMath => "amsmath",
            Self::Replacements => "replacements",
            Self::SmartQuotes => "smartquotes",
            Self::Linkify => "linkify",
            Self::FuzzyLinks => "linkify_fuzzy_links",
            Self::GfmWww => "gfm_autolink_www",
            Self::GfmProtocol => "gfm_autolink_protocol",
            Self::GfmEmail => "gfm_autolink_email",
            Self::SubstitutionBlock => "substitution_block",
            Self::SubstitutionInline => "substitution_inline",
            Self::Span => "span",
            Self::InlineAttributes => "attrs_inline",
            Self::ImageAttributes => "attrs_image",
            Self::BlockAttributes => "attrs_block",
            Self::HtmlImage => "html_image",
            Self::HtmlAdmonition => "html_admonition",
        }
    }

    /// Its place in a [`Syntax`].
    const fn bit(self) -> u64 {
        1 << self as u32
    }
}

/// The [`Feature`]s that are read. By default, those of `CommonMark`.
///
/// None that `CommonMark` lacks changes how its own rules read a text, other
/// than by taking what is theirs first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Syntax(u64);

impl Syntax {
    /// Nothing but paragraphs of text.
    pub const NONE: Self = Self(0);

    /// `CommonMark` alone.
    pub const COMMONMARK: Self = Self::NONE
        .with(Feature::IndentedCode)
        .with(Feature::Fence)
        .with(Feature::BlockQuote)
        .with(Feature::ThematicBreak)
        .with(Feature::List)
        .with(Feature::LinkDefinition)
        .with(Feature::HtmlBlock)
        .with(Feature::Heading)
        .with(Feature::UnderlinedHeading)
        .with(Feature::LineEnding)
        .with(Feature::Escape)
        .with(Feature::Code)
        .with(Feature::Emphasis)
        .with(Feature::Link)
        .with(Feature::Image)
        .with(Feature::Autolink)
        .with(Feature::InlineHtml)
        .with(Feature::Entity);

    /// What MyST-Parser reads unless it is told otherwise.
    pub const MYST: Self = Self::COMMONMARK
        .with(Feature::FrontMatter)
        .with(Feature::Table)
        .with(Feature::LineComment)
        .with(Feature::BlockBreak)
        .with(Feature::Target)
        .with(Feature::Role)
        .with(Feature::Footnote)
        .with(Feature::FootnoteReference);

    /// This syntax and `feature`.
    #[must_use]
    pub const fn with(self, feature: Feature) -> Self {
        Self(self.0 | feature.bit())
    }

    /// This syntax without `feature`.
    #[must_use]
    pub const fn without(self, feature: Feature) -> Self {
        Self(self.0 & !feature.bit())
    }

    /// This syntax and all that `other` has.
    #[must_use]
    pub const fn with_all(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// This syntax without all that `other` has.
    #[must_use]
    pub const fn without_all(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// Whether `feature` is read.
    #[must_use]
    pub const fn has(self, feature: Feature) -> bool {
        self.0 & feature.bit() != 0
    }

    /// Whether any feature of `other` is read.
    pub(crate) const fn has_any(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

impl FromIterator<Feature> for Syntax {
    fn from_iter<I: IntoIterator<Item = Feature>>(features: I) -> Self {
        features.into_iter().fold(Self::NONE, Self::with)
    }
}

impl FromIterator<Self> for Syntax {
    fn from_iter<I: IntoIterator<Item = Self>>(syntaxes: I) -> Self {
        syntaxes.into_iter().fold(Self::NONE, Self::with_all)
    }
}

impl Default for Syntax {
    fn default() -> Self {
        Self::COMMONMARK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many of [`Feature::ALL`] `syntax` has.
    fn count(syntax: Syntax) -> usize {
        Feature::ALL
            .into_iter()
            .filter(|&it| syntax.has(it))
            .count()
    }

    #[test]
    fn test_options_have_the_syntax_they_are_named_after() {
        // Given
        let commonmark = Options::commonmark(3);
        let myst = Options::myst(4);

        // When / Then
        assert_eq!((commonmark.nesting_left, myst.nesting_left), (3, 4));
        assert_eq!(commonmark.syntax, Syntax::default());
        assert_eq!(
            [Syntax::NONE, commonmark.syntax, myst.syntax].map(count),
            [0, 18, 26]
        );
        assert!(!commonmark.syntax.has(Feature::Table) && myst.syntax.has(Feature::Emphasis));
    }

    #[test]
    fn test_with_and_without_change_one_feature() {
        // Given
        for feature in Feature::ALL {
            // When
            let alone = Syntax::NONE.with(feature);
            let others = Syntax::from_iter(Feature::ALL).without(feature);

            // Then
            assert_eq!(Syntax::from_iter([feature]), alone);
            assert_eq!(others, Syntax::from_iter(Feature::ALL).without_all(alone));
            assert_eq!(others.with_all(alone), Syntax::from_iter(Feature::ALL));
            for other in Feature::ALL {
                assert_eq!(alone.has(other), other == feature);
                assert_eq!(others.has(other), other != feature);
            }
        }
    }

    #[test]
    fn test_from_iter_joins_syntaxes() {
        // Given
        let one = Syntax::NONE.with(Feature::Table);
        let two = Syntax::NONE.with(Feature::MathBlock).with(Feature::List);

        // When
        let joined = Syntax::from_iter([one, two]);

        // Then
        assert_eq!(joined, one.with_all(two));
    }

    #[test]
    fn test_each_feature_has_a_bit_and_a_name_of_its_own() {
        for feature in Feature::ALL {
            // Given
            let is_its_bit = |other: &Feature| other.bit() == feature.bit();

            // When / Then
            assert_eq!(Feature::ALL.iter().filter(|it| is_its_bit(it)).count(), 1);
            assert_eq!(Feature::from_name(feature.name()), Some(feature));
        }
        assert_eq!(Feature::from_name("text"), None);
    }

    #[test]
    fn test_of_rule_knows_nothing_that_only_changes_a_rule() {
        // Given
        let rule = Feature::of_rule;
        let only = |feature| Some(Syntax::NONE.with(feature));

        // When / Then
        assert_eq!(rule("blockquote"), only(Feature::BlockQuote));
        assert_eq!(rule("colon_fence"), only(Feature::ColonFence));
        assert_eq!(rule("span"), only(Feature::Span));
        let attributes = [
            Feature::InlineAttributes,
            Feature::ImageAttributes,
            Feature::BlockAttributes,
        ];
        assert_eq!(rule("attr"), Some(attributes.into_iter().collect()));
        let others = [
            Feature::Alert,
            Feature::ExactColonFence,
            Feature::TaskList,
            Feature::SingleTilde,
            Feature::MathLabels,
            Feature::MathSpaces,
            Feature::MathDigits,
            Feature::DoubleInlineMath,
            Feature::InlineAttributes,
            Feature::ImageAttributes,
            Feature::BlockAttributes,
        ];
        for other in others {
            assert_eq!(rule(other.name()), None, "{other:?}");
            assert_eq!(Feature::from_name(other.name()), Some(other));
        }
    }
}
