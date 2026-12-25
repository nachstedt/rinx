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
    /// What is read beside the syntax of `CommonMark`.
    pub syntax: Syntax,
}

impl Options {
    /// Options for `CommonMark` alone.
    #[must_use]
    pub const fn commonmark(nesting_left: usize) -> Self {
        Self {
            nesting_left,
            syntax: Syntax::COMMONMARK,
        }
    }

    /// Options for a whole `MyST` document without optional syntax.
    #[must_use]
    pub const fn myst(nesting_left: usize) -> Self {
        Self {
            nesting_left,
            syntax: Syntax::MYST,
        }
    }
}

/// A piece of syntax that `CommonMark` lacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extension {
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
    /// `[^label]` and `[^label]: text`.
    Footnote,
}

/// The [`Extension`]s that are read.
///
/// None of them changes how the rules of `CommonMark` read a text, other than
/// by taking what is theirs first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Syntax(u64);

impl Syntax {
    /// `CommonMark` alone.
    pub const COMMONMARK: Self = Self(0);

    /// What MyST-Parser always reads.
    pub const MYST: Self = Self::COMMONMARK
        .with(Extension::FrontMatter)
        .with(Extension::Table)
        .with(Extension::LineComment)
        .with(Extension::BlockBreak)
        .with(Extension::Target)
        .with(Extension::Role)
        .with(Extension::Footnote);

    /// This syntax and `extension`.
    #[must_use]
    pub const fn with(self, extension: Extension) -> Self {
        Self(self.0 | extension.bit())
    }

    /// This syntax without `extension`.
    #[must_use]
    pub const fn without(self, extension: Extension) -> Self {
        Self(self.0 & !extension.bit())
    }

    /// Whether `extension` is read.
    #[must_use]
    pub const fn has(self, extension: Extension) -> bool {
        self.0 & extension.bit() != 0
    }
}

impl Extension {
    /// Its place in a [`Syntax`].
    const fn bit(self) -> u64 {
        1 << self as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Extension; 7] = [
        Extension::FrontMatter,
        Extension::Table,
        Extension::LineComment,
        Extension::BlockBreak,
        Extension::Target,
        Extension::Role,
        Extension::Footnote,
    ];

    #[test]
    fn test_commonmark_has_no_extension_and_myst_has_these() {
        // Given
        let commonmark = Options::commonmark(3);
        let myst = Options::myst(4);

        // When / Then
        assert_eq!((commonmark.nesting_left, myst.nesting_left), (3, 4));
        assert_eq!(commonmark.syntax, Syntax::default());
        assert!(!ALL.into_iter().any(|it| commonmark.syntax.has(it)));
        assert!(ALL.into_iter().all(|it| myst.syntax.has(it)));
    }

    #[test]
    fn test_with_and_without_change_one_extension() {
        // Given
        for extension in ALL {
            // When
            let alone = Syntax::COMMONMARK.with(extension);
            let others = Syntax::MYST.without(extension);

            // Then
            for other in ALL {
                assert_eq!(alone.has(other), other == extension);
                assert_eq!(others.has(other), other != extension);
            }
        }
    }

    #[test]
    fn test_each_extension_has_a_bit_of_its_own() {
        // Given / When
        let bits = ALL.map(Extension::bit);

        // Then
        assert_eq!(bits.into_iter().sum::<u64>().count_ones(), 7);
    }
}
