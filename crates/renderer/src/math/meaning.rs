//! What the commands of LaTeX mean for how deeply a formula nests.
//!
//! Those that have no place here stand for themselves, as `\alpha` does. One that
//! `math-core` does not know needs none: it stops there.

/// What a command means for the nesting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Meaning {
    /// It takes so many arguments.
    Arguments(usize),
    /// The same, and an optional one in square brackets first.
    OptionalArgument,
    /// All that follows in its group belongs to it.
    Switch,
    /// A length in no braces follows.
    Length,
    /// `\left`, `\right`, or another before a delimiter.
    Left,
    Right,
    BeforeDelimiter,
    /// The same, for one that opens or closes something without `\left`.
    BeforeOpening,
    BeforeClosing,
    Opening,
    Closing,
    NewLine,
    Plain,
}

impl Meaning {
    /// What the command `name` means, one that no macro replaces.
    pub(super) fn of(name: &str) -> Self {
        match name.strip_suffix('*').unwrap_or(name) {
            "genfrac" => Self::Arguments(6),
            "prescript" | "sideset" => Self::Arguments(3),
            "frac" | "dfrac" | "tfrac" | "cfrac" | "binom" | "dbinom" | "tbinom" | "overset"
            | "underset" | "stackrel" | "raisebox" | "href" => Self::Arguments(2),
            name if ONE_ARGUMENT.contains(&name) => Self::Arguments(1),
            "sqrt" | "cramped" => Self::OptionalArgument,
            "displaystyle" | "textstyle" | "scriptstyle" | "scriptscriptstyle" | "color" => {
                Self::Switch
            }
            "kern" | "mkern" | "hskip" | "mskip" => Self::Length,
            "left" => Self::Left,
            "right" => Self::Right,
            "middle" | "big" | "Big" | "bigg" | "Bigg" | "bigm" | "Bigm" | "biggm" | "Biggm" => {
                Self::BeforeDelimiter
            }
            "bigl" | "Bigl" | "biggl" | "Biggl" => Self::BeforeOpening,
            "bigr" | "Bigr" | "biggr" | "Biggr" => Self::BeforeClosing,
            "{" | "lbrace" | "lbrack" | "lparen" | "langle" | "lang" | "lceil" | "lfloor"
            | "lvert" | "lVert" | "lgroup" | "lmoustache" | "llangle" | "llbracket"
            | "llparenthesis" | "llcorner" | "ulcorner" | "lAngle" | "lBrace" => Self::Opening,
            "}" | "rbrace" | "rbrack" | "rparen" | "rangle" | "rang" | "rceil" | "rfloor"
            | "rvert" | "rVert" | "rgroup" | "rmoustache" | "rrangle" | "rrbracket"
            | "rrparenthesis" | "lrcorner" | "urcorner" | "rAngle" | "rBrace" => Self::Closing,
            "\\" | "newline" => Self::NewLine,
            // `\xrightarrow` and its like
            name if name.starts_with('x') && name.len() > 2 => Self::OptionalArgument,
            _ => Self::Plain,
        }
    }
}

/// The commands that take one argument, and none in square brackets.
const ONE_ARGUMENT: [&str; 90] = [
    "Bbb",
    "Overrightarrow",
    "acute",
    "angl",
    "angln",
    "bar",
    "bcancel",
    "bm",
    "bold",
    "boldsymbol",
    "boxed",
    "breve",
    "cancel",
    "check",
    "ddddot",
    "dddot",
    "ddot",
    "dot",
    "emph",
    "eqref",
    "frak",
    "grave",
    "hat",
    "hphantom",
    "hspace",
    "label",
    "mathbb",
    "mathbf",
    "mathbin",
    "mathcal",
    "mathclose",
    "mathfrak",
    "mathinner",
    "mathit",
    "mathop",
    "mathopen",
    "mathord",
    "mathpunct",
    "mathrel",
    "mathring",
    "mathrm",
    "mathscr",
    "mathsf",
    "mathtt",
    "mspace",
    "not",
    "operatorname",
    "operatornamewithlimits",
    "overbrace",
    "overbracket",
    "overgroup",
    "overleftarrow",
    "overleftharpoon",
    "overleftrightarrow",
    "overline",
    "overparen",
    "overrightarrow",
    "overrightharpoon",
    "phantom",
    "phase",
    "shoveleft",
    "shoveright",
    "slashed",
    "symbf",
    "tag",
    "text",
    "textbf",
    "textit",
    "textrm",
    "textsc",
    "textsf",
    "texttt",
    "tilde",
    "underbar",
    "underbrace",
    "underbracket",
    "undergroup",
    "underleftarrow",
    "underleftrightarrow",
    "underline",
    "underparen",
    "underrightarrow",
    "utilde",
    "vec",
    "vertoverlay",
    "vphantom",
    "widecheck",
    "widehat",
    "widetilde",
    "xcancel",
];

/// Signs that open a bracket, as the commands of [`Meaning::Opening`] do.
pub(super) const OPENING: &str = "([⌈⌊⌜⌞⎰❲⟅⟦⟨⟪⟬⟮⦃⦅⦇⦉⦋⦍⦏⦑⦓⦕⦗⧘⧚⧼";

/// Those that close one. `math-core` takes a `!` for one too.
pub(super) const CLOSING: &str = ")]!⌉⌋⌝⌟⎱❳⟆⟧⟩⟫⟭⟯⦄⦆⦈⦊⦌⦎⦐⦒⦔⦖⦘⧙⧛⧽";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_the_meaning_of_a_command_is_that_of_math_core() {
        // Given
        let commands = [
            ("alpha", Meaning::Plain),
            ("xi", Meaning::Plain),
            ("hat", Meaning::Arguments(1)),
            ("operatorname*", Meaning::Arguments(1)),
            ("frac", Meaning::Arguments(2)),
            ("sqrt", Meaning::OptionalArgument),
            ("xrightarrow", Meaning::OptionalArgument),
            ("displaystyle", Meaning::Switch),
            ("kern", Meaning::Length),
            ("{", Meaning::Opening),
            ("rangle", Meaning::Closing),
            ("Bigl", Meaning::BeforeOpening),
            ("\\", Meaning::NewLine),
            ("", Meaning::Plain),
        ];

        for (name, meaning) in commands {
            // When / Then
            assert_eq!(Meaning::of(name), meaning, "{name}");
        }
    }

    #[test]
    fn test_no_sign_opens_and_closes() {
        // Given
        let opening = OPENING.chars();

        // When
        let mut both = opening.filter(|sign| CLOSING.contains(*sign));

        // Then
        assert_eq!(both.next(), None);
    }
}
