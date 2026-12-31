//! How deeply the LaTeX of a formula may nest.
//!
//! `math-core` reads a formula recursively and has no limit, so one that nests
//! deeply enough overflows the stack, which aborts the process: the build, or the
//! language server while its author types. This finds out before the conversion,
//! in one pass over the formula, by keeping track of what `math-core` would have
//! open at each token.

use super::meaning::{CLOSING, Meaning, OPENING};
use super::tokens::{Token, Tokens};

/// How many levels a formula may nest. A command that takes arguments, such as
/// `\frac` or `\hat`, is one, and so is a group, `\left`, an environment, a
/// superscript or subscript, and `\displaystyle` until its group ends:
/// `\frac{x^{2}}{y}` nests four.
///
/// A debug build takes up to 28 KB of stack for each, so that a formula takes
/// less than half of the 2 MiB of a language server's worker thread. The deepest
/// one in the documentation of rinx and MyST-Parser nests 3.
const MAX_LEVELS: usize = 32;

/// How many brackets may be open in one group. `math-core` looks for the end of
/// each that is never closed again, in a time that doubles with each.
const MAX_BRACKETS: usize = 8;

/// How many closing brackets, or `!`, may stand in one group. `math-core`
/// recurses at each that it finds no opening one for, and it finds none for that
/// of `(-1)`.
const MAX_CLOSINGS: usize = 400;

/// How many commands may follow each other with no letter, digit or sign
/// between them: `math-core` applies each `\sin` or `\nabla` to what follows,
/// and lines that are comments recurse too.
const MAX_RUN: usize = 100;

/// What there is too much of in a formula, or what is wrong with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TooMuch {
    Levels,
    Brackets,
    Closings,
    Commands,
    Expansion,
    Choice,
}

impl TooMuch {
    /// What to tell the author.
    pub(super) fn message(self) -> String {
        match self {
            Self::Levels => format!("The formula nests more than {MAX_LEVELS} levels deep."),
            Self::Brackets => format!("More than {MAX_BRACKETS} brackets are open at once."),
            Self::Closings => {
                format!("More than {MAX_CLOSINGS} brackets are closed in one group.")
            }
            Self::Commands => {
                format!("More than {MAX_RUN} commands follow each other without anything between.")
            }
            Self::Expansion => "The macros of the formula write too much.".to_string(),
            Self::Choice => "A command in \\mathchoice lacks its argument.".to_string(),
        }
    }
}

/// What nests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A command that still takes so many arguments.
    Arguments(usize),
    /// `^` or `_`
    Script,
    Switch,
    Group,
    /// An argument in square brackets.
    Optional,
    /// `\left`
    Fence,
    /// An environment.
    Rows,
    /// One in which `\\` starts no row.
    Equation,
}

impl Kind {
    /// Whether it lasts until something closes it.
    const fn is_closed(self) -> bool {
        !matches!(self, Self::Arguments(_) | Self::Script | Self::Switch)
    }
}

/// Something open, and what was counted before it.
struct Level {
    kind: Kind,
    outside: Counts,
}

/// What is counted anew in each group.
#[derive(Debug, Clone, Copy, Default)]
struct Counts {
    brackets: usize,
    closings: usize,
    run: usize,
}

impl Counts {
    const fn check(self) -> Result<(), TooMuch> {
        if self.brackets > MAX_BRACKETS {
            Err(TooMuch::Brackets)
        } else if self.closings > MAX_CLOSINGS {
            Err(TooMuch::Closings)
        } else if self.run > MAX_RUN {
            Err(TooMuch::Commands)
        } else {
            Ok(())
        }
    }
}

/// What is open at a token of a formula.
#[derive(Default)]
struct Nesting {
    levels: Vec<Level>,
    counts: Counts,
    deepest: usize,
    /// How many letters of the unit of a length are still to come.
    unit_letters: u8,
    /// Whether a command with its arguments has just been read. It is complete
    /// unless a superscript or subscript follows, which it reads itself, as in
    /// `x_\lim_y`.
    has_read_command: bool,
}

impl Nesting {
    fn open(&mut self, kind: Kind) -> Result<(), TooMuch> {
        let outside = self.counts;
        if kind.is_closed() {
            self.counts = Counts::default();
        }
        self.levels.push(Level { kind, outside });
        self.deepest = self.deepest.max(self.levels.len());
        if self.levels.len() > MAX_LEVELS {
            return Err(TooMuch::Levels);
        }
        Ok(())
    }

    /// Where the innermost level stands that something closes, and its kind.
    fn innermost(&self) -> Option<(usize, Kind)> {
        let mut levels = self.levels.iter().enumerate().rev();
        levels
            .find(|(_, level)| level.kind.is_closed())
            .map(|(place, level)| (place, level.kind))
    }

    /// Closes the innermost level if it is one of `kinds`. Otherwise
    /// `math-core` stops with an error.
    fn close(&mut self, kinds: &[Kind]) -> bool {
        let Some((place, kind)) = self.innermost() else {
            return false;
        };
        if !kinds.contains(&kind) {
            return false;
        }
        self.counts = self.levels[place].outside;
        self.levels.truncate(place);
        true
    }

    /// Closes a group, which is complete then.
    ///
    /// What is left of a bracket or `\sin` in it still acts on what follows:
    /// `{(}` is a bracket. A command that lacks its argument in it is a mistake,
    /// where `math-core` stops, but not in one of `\mathchoice`, which it writes
    /// without the braces.
    fn close_group(&mut self, tokens: &Tokens<'_>) -> Result<(), TooMuch> {
        let Some((place, Kind::Group)) = self.innermost() else {
            return Ok(());
        };
        if self.lacks_argument() && tokens.have_choice() {
            return Err(TooMuch::Choice);
        }
        let outside = self.levels[place].outside;
        self.levels.truncate(place);
        self.counts.brackets += outside.brackets;
        self.counts.closings += outside.closings;
        self.counts.run += outside.run;
        self.complete();
        self.counts.check()
    }

    /// Starts another cell or row: a `\displaystyle` ends, and brackets that
    /// are open are not closed any more.
    fn start_cell(&mut self) {
        if self.lacks_argument() {
            return;
        }
        let kept = self.innermost().map_or(0, |(place, _)| place + 1);
        self.levels.truncate(kept);
        self.counts = Counts::default();
    }

    /// Whether what comes next is an argument, a superscript or a subscript.
    fn lacks_argument(&self) -> bool {
        let level = self.levels.last().map(|level| level.kind);
        matches!(level, Some(Kind::Arguments(_) | Kind::Script))
    }

    /// Enters that something is complete that may be an argument. Gives whether
    /// it was one, or a superscript or subscript.
    fn complete(&mut self) -> bool {
        match self.levels.last_mut().map(|level| &mut level.kind) {
            Some(Kind::Arguments(left)) if *left > 1 => *left -= 1,
            Some(Kind::Arguments(_)) => {
                self.levels.pop();
                self.has_read_command = true;
            }
            Some(Kind::Script) => {
                self.levels.pop();
            }
            _ => return false,
        }
        true
    }

    /// Completes the command read before `token`, and those that it is an
    /// argument of.
    fn complete_command(&mut self, token: Token<'_>) {
        let has_script = matches!(
            token,
            Token::Char('^' | '_' | '\'')
                | Token::Command("limits" | "nolimits" | "displaylimits")
                | Token::BuiltIn("limits" | "nolimits" | "displaylimits")
        );
        while std::mem::take(&mut self.has_read_command) && !has_script {
            self.complete();
        }
    }

    fn open_bracket(&mut self) -> Result<(), TooMuch> {
        self.counts.brackets += 1;
        self.counts.check()
    }

    /// Enters a closing bracket. One that is itself an argument, as in
    /// `(\hat)`, closes nothing.
    fn close_bracket(&mut self) -> Result<(), TooMuch> {
        if !self.lacks_argument() {
            self.counts.brackets = self.counts.brackets.saturating_sub(1);
        }
        self.counts.closings += 1;
        self.counts.check()
    }

    /// Enters a command or comment, which does not end a run of them.
    fn lengthen_run(&mut self) -> Result<(), TooMuch> {
        self.counts.run += 1;
        self.counts.check()
    }

    fn read_character(&mut self, character: char) -> Result<(), TooMuch> {
        if self.unit_letters > 0 {
            self.unit_letters -= u8::from(character.is_ascii_alphabetic());
            return Ok(());
        }
        match character {
            '^' | '_' => return self.open(Kind::Script),
            '&' => {
                self.start_cell();
                return Ok(());
            }
            '\'' => return Ok(()),
            ']' if self.close(&[Kind::Optional]) => return Ok(()),
            _ if OPENING.contains(character) => self.open_bracket()?,
            _ if CLOSING.contains(character) => self.close_bracket()?,
            _ => {}
        }
        if !self.complete() {
            self.counts.run = 0;
        }
        Ok(())
    }

    /// Reads the command `name` and what belongs to it from `tokens`.
    fn read_command(&mut self, name: &str, tokens: &mut Tokens<'_>) -> Result<(), TooMuch> {
        self.lengthen_run()?;
        let meaning = Meaning::of(name);
        match meaning {
            Meaning::Arguments(number) => self.open(Kind::Arguments(number))?,
            Meaning::OptionalArgument => {
                self.open(Kind::Arguments(1))?;
                if tokens.take_bracket() {
                    self.open(Kind::Optional)?;
                }
            }
            Meaning::Switch => self.open(Kind::Switch)?,
            Meaning::Length => self.unit_letters = 2,
            Meaning::Left => {
                tokens.next();
                self.open(Kind::Fence)?;
            }
            Meaning::Right => {
                tokens.next();
                self.close(&[Kind::Fence]);
                self.complete();
            }
            Meaning::BeforeDelimiter | Meaning::BeforeOpening | Meaning::BeforeClosing => {
                tokens.next();
                match meaning {
                    Meaning::BeforeOpening => self.open_bracket()?,
                    Meaning::BeforeClosing => self.close_bracket()?,
                    _ => {}
                }
                self.complete();
            }
            Meaning::Opening => {
                self.open_bracket()?;
                self.complete();
            }
            Meaning::Closing => {
                self.close_bracket()?;
                self.complete();
            }
            Meaning::NewLine => {
                if matches!(self.innermost(), Some((_, Kind::Rows))) {
                    self.start_cell();
                }
            }
            Meaning::Plain => self.has_read_command = true,
        }
        Ok(())
    }

    fn read(&mut self, token: Token<'_>, tokens: &mut Tokens<'_>) -> Result<(), TooMuch> {
        if token == Token::Comment {
            return self.lengthen_run();
        }
        self.complete_command(token);
        if !matches!(token, Token::Char(_)) {
            self.unit_letters = 0;
        }
        match token {
            Token::Char(character) => self.read_character(character)?,
            Token::Command(name) | Token::BuiltIn(name) => self.read_command(name, tokens)?,
            Token::Open => self.open(Kind::Group)?,
            Token::Close => self.close_group(tokens)?,
            Token::Begin("equation" | "equation*") => self.open(Kind::Equation)?,
            Token::Begin(_) => self.open(Kind::Rows)?,
            Token::End(_) => {
                self.close(&[Kind::Rows, Kind::Equation]);
                self.complete();
            }
            Token::Comment | Token::Parameter(_) => {}
        }
        Ok(())
    }
}

/// How many levels `latex` nests.
///
/// # Errors
///
/// What there is too much of for `math-core` to read it.
pub(super) fn levels(latex: &str) -> Result<usize, TooMuch> {
    let mut tokens = Tokens::of(latex);
    let mut nesting = Nesting::default();
    while let Some(token) = tokens.next() {
        nesting.read(token, &mut tokens)?;
    }
    if tokens.wrote_too_much() {
        return Err(TooMuch::Expansion);
    }
    Ok(nesting.deepest)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use math_core::MathDisplay;

    use super::*;
    use crate::math::MathRenderer;

    /// What nests when it is repeated, what stands within, and what closes it.
    const SHAPES: [(&str, &str, &str); 44] = [
        ("{", "x", "}"),
        ("\\begingroup ", "x", "\\endgroup "),
        ("\\frac{", "x", "}{y}"),
        ("\\frac{y}{", "x", "}"),
        ("\\frac x", "yz", ""),
        ("\\sqrt ", "x", ""),
        ("\\sqrt[", "x", "]{y}"),
        ("\\hat ", "x", ""),
        ("\\hat\\, \\hat{", "x", "}"),
        ("\\mathbf{", "x", "}"),
        ("\\mathrel ", "x", ""),
        ("\\not ", "x", ""),
        ("\\cancel{", "x", "}"),
        ("\\overset x", "y", ""),
        ("\\underbrace{y}_{", "x", "}"),
        ("\\xrightarrow[", "x", "]{y}"),
        ("\\cramped{", "x", "}"),
        ("\\genfrac(){0pt}{0}{", "x", "}{y}"),
        ("\\prescript{x}{", "y", "}{z}"),
        ("\\sideset{", "", "}{}\\sum"),
        ("\\mathchoice{a}{b}{c}{", "x", "}"),
        ("x^{", "y", "}"),
        ("x'^{", "y", "}"),
        ("\\sum_{", "x", "}"),
        ("_\\lim", "_y", ""),
        ("^\\operatorname{x}", "^y", ""),
        ("_% x\n\\sum% x\n", "_y", ""),
        ("_\\mathchoice{x}{\\lim}{\\lim}{\\lim}", "_x", ""),
        ("\\left(", "x", "\\right)"),
        ("\\left.\\middle|", "x", "\\right."),
        ("\\begin{matrix}", "x", "\\end{matrix}"),
        ("\\begin{aligned}x&", "y", "\\\\\\end{aligned}"),
        ("\\begin{array}{c}", "x", "\\end{array}"),
        ("{x \\over ", "y", "}"),
        ("\\displaystyle ", "x", ""),
        ("\\color{red}x", "x", ""),
        ("\\Set{", "x", "}"),
        ("\\textcolor{red}{", "x", "}"),
        ("\\frac\\kern1em", "x", ""),
        ("\\sin ", "x", ""),
        ("\\nabla ", "x", ""),
        ("\\sum^n", "x", ""),
        ("% x\n", "x", ""),
        ("\\dots ", "x", ""),
    ];

    fn repeated((before, core, after): (&str, &str, &str), count: usize) -> String {
        before.repeat(count) + core + &after.repeat(count)
    }

    /// Whether `latex` is drawn, on a stack of three quarters of what a thread
    /// of the language server has. Too small a one aborts the tests.
    fn is_drawn(latex: String) -> bool {
        let work = move || {
            let renderer = MathRenderer::new();
            renderer.to_html(&latex, MathDisplay::Block).is_ok()
        };
        let thread = std::thread::Builder::new().stack_size(1536 * 1024);
        let thread = thread.spawn(work).expect("a thread");
        thread.join().expect("no panic")
    }

    #[test]
    fn test_what_nests_without_end_is_refused_before_the_stack_overflows() {
        for shape in SHAPES {
            // Given
            let allowed = |count: &usize| levels(&repeated(shape, *count)).is_ok();
            let most = (1..400).take_while(allowed).last();
            let most = most.expect("one is allowed");

            // When / Then
            assert!(is_drawn(repeated(shape, most)), "{shape:?} {most} times");
            assert!(!is_drawn(repeated(shape, 20_000)), "{shape:?}");
        }
    }

    #[test]
    fn test_a_logo_of_tex_defined_anew_hides_no_nesting_behind_latex() {
        // Given a `\TeX` that takes what follows it, which `\LaTeX` does not use
        let groups = format!("{}x{}", "{".repeat(40), "}".repeat(40));

        for define in ["newcommand", "providecommand"] {
            let latex = format!(r"\{define}{{\TeX}}[2]{{}}\LaTeX{groups}");

            // When
            let found = levels(&latex);

            // Then
            assert_eq!(found, Err(TooMuch::Levels), "{latex}");
        }
    }

    #[test]
    fn test_macros_that_nest_are_refused() {
        for latex in [
            r"\def\a{\hat\a}\a",
            r"\def\a{{\b}}\def\b{\left(\a}\a",
            r"\def\a#1{\hat{#1}}\a{\a{\a{\a{\a{\a{\a{\a{\a{\a{\a{\a{\a{\a{\a{\a{\a x}}}}}}}}}}}}}}}}",
            r"\def\a#1{\a{#1#1}}\a\hat",
            r"\let\a\begingroup\def\b{\a\b}\b",
            r"\def\a{(x\a}\a",
            r"\def\a{\mathchoice\hat\hat\hat\hat\a}\a",
            r"\def\right{}\def\a{\Bra{\uparrow}[\a}\a",
            r"\def\kern{\hat{\LaTeX}}\LaTeX",
        ] {
            // Given
            let latex = latex.to_string();

            // When / Then
            assert!(levels(&latex).is_err(), "{latex}");
            assert!(!is_drawn(latex));
        }
    }

    #[test]
    fn test_levels_counts_what_math_core_has_open_at_once() {
        // Given
        let formulas = [
            ("a + b", 0),
            (r"\frac{x^{2}}{y}", 4),
            (r"\TeX", 3),
            (r"\frac x y \frac{x}{y}", 2),
            (r"\hat\alpha\hat\beta\hat\gamma", 1),
            (r"x_\alpha^2x_\beta^2x_\gamma^2", 2),
            (r"\sum\limits_{i}\sum\limits_{j}\hat\lim", 2),
            (r"\sqrt[3]{x}", 2),
            (r"x_1^2 + y_{1}^{2}", 2),
            (r"{\displaystyle a \displaystyle b}", 3),
            (
                r"\begin{aligned}\displaystyle a & \displaystyle b \\ \displaystyle c\end{aligned}",
                2,
            ),
            (
                r"\begin{equation}\displaystyle a \\ \displaystyle c\end{equation}",
                3,
            ),
            (r"\left(\left.x\right]\right\rangle\left(x\right)", 2),
            (r"\Big( \Bigl\{ \hat\Big| x \Bigr\}", 1),
            (r"\textcolor{red}{x}\kern 1.5em\hat x", 3),
            (r"{x\right)]\end{b}}", 1),
            (r"\mathchoice{x}{\frac{x}{y}}{x}{x}", 5),
        ];

        for (latex, expected) in formulas {
            // When / Then
            assert_eq!(levels(latex), Ok(expected), "{latex}");
        }
    }

    #[test]
    fn test_long_formulas_that_do_not_nest_are_allowed() {
        for unit in [
            r"\frac{a}{b} + ",
            r"(f(x)\cdot\hat\alpha) & ",
            r"\sum_{i=1}^n x_i\,",
            r"[0, 1[ \\ ",
            r"\vec{a}\vec{b}=",
        ] {
            // Given
            let latex = format!(r"\begin{{matrix}}{}\end{{matrix}}", unit.repeat(1000));

            // When
            let found = levels(&latex);

            // Then
            assert!(found.is_ok(), "{unit}: {found:?}");
        }
    }

    #[test]
    fn test_each_limit_is_reported_by_its_name() {
        // Given
        let too_much = [
            ("{".repeat(MAX_LEVELS + 1), TooMuch::Levels),
            ("(".repeat(MAX_BRACKETS + 1), TooMuch::Brackets),
            (r"\Bigl| x".repeat(MAX_BRACKETS + 1), TooMuch::Brackets),
            (r"\langle x".repeat(MAX_BRACKETS + 1), TooMuch::Brackets),
            ("{(}".repeat(MAX_BRACKETS + 1), TooMuch::Brackets),
            (r"(\hat)".repeat(MAX_BRACKETS + 1), TooMuch::Brackets),
            ("x!".repeat(MAX_CLOSINGS + 1), TooMuch::Closings),
            (r"\sin ".repeat(MAX_RUN + 1), TooMuch::Commands),
            (r"\operatorname x".repeat(MAX_RUN + 1), TooMuch::Commands),
            (r"\def\a#1{\a{#1#1}}\a x".to_string(), TooMuch::Expansion),
            (r"\mathchoice{x}{\hat}{x}{x}y".to_string(), TooMuch::Choice),
        ];

        for (latex, expected) in too_much {
            // When / Then
            assert_eq!(levels(&latex), Err(expected), "{latex}");
            assert!(!expected.message().is_empty());
        }
        assert_eq!(
            TooMuch::Levels.message(),
            "The formula nests more than 32 levels deep."
        );
    }

    #[test]
    fn test_time_grows_with_the_length_of_the_formula() {
        /// Five times what the length alone explains; a quadratic takes 62,500.
        const LIMIT: u32 = 5 * 250;

        for unit in [
            "x+",
            r"\frac{a}{b}+",
            r"\begin{matrix}x\end{matrix}+",
            r"(\hat\alpha)&",
            r"\def\a{x}+",
            "\\hspace{1em}% x\n+",
            "{x}+",
        ] {
            // Given — the short one is read between two interruptions of a busy machine
            let formulas = [32, 8_000].map(|count| unit.repeat(count));

            // When — the shortest of many times is that of the work alone
            let mut shortest = [Duration::MAX; 2];
            for round in 0..50 {
                if round >= 5 && shortest[1] < shortest[0] * LIMIT {
                    break;
                }
                for (latex, shortest) in formulas.iter().zip(&mut shortest) {
                    let start = Instant::now();
                    let _ = levels(latex);
                    *shortest = start.elapsed().min(*shortest);
                }
            }

            // Then — 250 times the length takes not much more than 250 times
            let [short, long] = shortest;
            assert!(long < short * LIMIT, "{unit}: {short:?} and {long:?}");
        }
    }
}
