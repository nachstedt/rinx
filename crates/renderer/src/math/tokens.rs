//! The tokens of LaTeX as `math-core` reads them, with the macros of rinx and those
//! that a formula defines written out.
//!
//! It exists only for [`super::nesting`], which has to know how deeply a formula
//! nests before `math-core` sees it: a macro can nest what is not nested as it is
//! written. Where `math-core` stops at a mistake, what comes behind it does not
//! matter, so mistakes are not reported here.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::macros::{self, MACROS};
use super::meaning::Meaning;

/// A piece of LaTeX. Whitespace separates tokens and is none itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Token<'a> {
    /// `\name` or `\,`, without the backslash.
    Command(&'a str),
    /// The same with the meaning it has in `math-core`, whatever the formula
    /// defines: what `\let` remembers.
    BuiltIn(&'a str),
    /// `\begin{name}`
    Begin(&'a str),
    /// `\end{name}`
    End(&'a str),
    /// `{`, or `\begingroup` once it is known to be no macro.
    Open,
    /// `}`, or `\endgroup` likewise.
    Close,
    /// `#1` to `#9`, as 0 to 8.
    Parameter(usize),
    /// `%` and the rest of its line.
    Comment,
    /// Anything else.
    Char(char),
}

impl Token<'_> {
    /// `\begingroup` and `\endgroup` as the braces they stand for.
    fn as_brace(self) -> Self {
        match self {
            Self::Command("begingroup") | Self::BuiltIn("begingroup") => Self::Open,
            Self::Command("endgroup") | Self::BuiltIn("endgroup") => Self::Close,
            token => token,
        }
    }
}

/// How many macros `math-core` writes out before it gives up on a formula.
const MAX_EXPANSIONS: usize = 1000;

/// How many tokens macros may write. A macro that uses its parameter twice can
/// double them each time, and would take all memory.
const MAX_EXPANDED_TOKENS: usize = 100_000;

/// What a macro stands for.
#[derive(Debug, Clone)]
struct Macro<'a> {
    parameters: usize,
    body: Vec<Token<'a>>,
}

impl<'a> Macro<'a> {
    /// The macro that stands for `latex`.
    fn of(latex: &'a str) -> Self {
        let mut rest = latex;
        let body: Vec<_> = std::iter::from_fn(|| {
            let (token, behind) = first_token(rest)?;
            rest = behind;
            Some(token)
        })
        .collect();
        let parameters = body.iter().map(|token| match token {
            Token::Parameter(number) => number + 1,
            _ => 0,
        });
        Self {
            parameters: parameters.max().unwrap_or(0),
            body,
        }
    }
}

/// The tokens of a formula, one after the other, with its macros written out.
pub(super) struct Tokens<'a> {
    /// What is left of the formula.
    rest: &'a str,
    /// What macros wrote, to be read before `rest`.
    written: VecDeque<Token<'a>>,
    macros: BTreeMap<&'a str, Macro<'a>>,
    expansions: usize,
    written_by_macros: usize,
    has_choice: bool,
    /// The macros of rinx that a `\newcommand` or `\providecommand` has named.
    defined_anew: BTreeSet<&'a str>,
}

impl<'a> Tokens<'a> {
    pub(super) fn of(latex: &'a str) -> Self {
        Self::without(latex, &defined_anew(latex))
    }

    /// The tokens of `latex` with the macros that `math-core` is given if those
    /// `left_out` are not.
    fn without(latex: &'a str, left_out: &BTreeSet<&str>) -> Self {
        let macros = macros::without(left_out).into_iter();
        Self {
            rest: latex,
            written: VecDeque::new(),
            // A formula may define the commands in these to be others.
            macros: macros
                .map(|(name, latex)| (name, Macro::of(latex)))
                .collect(),
            expansions: 0,
            written_by_macros: 0,
            has_choice: false,
            defined_anew: BTreeSet::new(),
        }
    }

    /// Whether macros wrote more than they may. No token comes behind that.
    pub(super) const fn wrote_too_much(&self) -> bool {
        self.written_by_macros > MAX_EXPANDED_TOKENS
    }

    /// Whether there was a `\mathchoice`.
    pub(super) const fn have_choice(&self) -> bool {
        self.has_choice
    }

    /// Takes a `[` if it comes next.
    pub(super) fn take_bracket(&mut self) -> bool {
        self.take(Token::Char('['))
    }

    /// Takes `token` if it comes next.
    fn take(&mut self, token: Token<'a>) -> bool {
        let Some(next) = self.next_written() else {
            return false;
        };
        if next != token {
            self.written.push_front(next);
        }
        next == token
    }

    /// The next token as it is written, whether by a macro or in the formula.
    fn next_written(&mut self) -> Option<Token<'a>> {
        if let Some(token) = self.written.pop_front() {
            return Some(token);
        }
        let (token, rest) = first_token(self.rest)?;
        self.rest = rest;
        Some(token)
    }

    /// The next token that is no comment.
    fn next_but_comments(&mut self) -> Option<Token<'a>> {
        loop {
            let token = self.next_written()?;
            if token != Token::Comment {
                return Some(token);
            }
        }
    }

    /// The tokens up to the `}` of the group that has been opened.
    fn rest_of_group(&mut self) -> Option<Vec<Token<'a>>> {
        let mut tokens = Vec::new();
        let mut open = 1_usize;
        loop {
            let token = self.next_but_comments()?;
            match token.as_brace() {
                Token::Open => open += 1,
                Token::Close => open -= 1,
                _ => {}
            }
            if open == 0 {
                return Some(tokens);
            }
            tokens.push(token);
        }
    }

    /// An argument: a group without its braces, or one token.
    fn argument(&mut self) -> Option<Vec<Token<'a>>> {
        let token = self.next_but_comments()?;
        match token.as_brace() {
            Token::Open => self.rest_of_group(),
            _ => Some(vec![token]),
        }
    }

    /// The name that is defined next, in braces or not.
    fn defined_name(&mut self) -> Option<&'a str> {
        let name = match self.next_but_comments()? {
            Token::Open => self.rest_of_group()?,
            token => vec![token],
        };
        match name.as_slice() {
            [Token::Command(name) | Token::BuiltIn(name)] => Some(name),
            _ => None,
        }
    }

    /// Reads what stands behind the `command` that defines a macro. `None` for
    /// a mistake, which `math-core` reports.
    fn define(&mut self, command: &str) -> Option<()> {
        let name = self.defined_name()?;
        // Noted at once: `math-core` is to report a mistake that follows.
        if matches!(command, "newcommand" | "providecommand")
            && MACROS
                .iter()
                .any(|(macro_of_rinx, _)| *macro_of_rinx == name)
        {
            self.defined_anew.insert(name);
        }
        let mut defined = Macro {
            parameters: 0,
            body: Vec::new(),
        };
        match command {
            "let" => {
                self.take(Token::Char('='));
                defined = match self.next_but_comments()? {
                    Token::Command(meaning) => match self.macros.get(meaning) {
                        Some(known) => known.clone(),
                        None => Macro {
                            parameters: 0,
                            body: vec![Token::BuiltIn(meaning)],
                        },
                    },
                    token => Macro {
                        parameters: 0,
                        body: vec![token],
                    },
                };
            }
            "def" | "gdef" => {
                while self.take(Token::Parameter(defined.parameters)) {
                    defined.parameters += 1;
                }
                defined.body = self.argument()?;
            }
            _ => {
                if self.take_bracket() {
                    let Token::Char(digit) = self.next_but_comments()? else {
                        return None;
                    };
                    defined.parameters = usize::try_from(digit.to_digit(10)?).ok()?;
                    self.take(Token::Char(']')).then_some(())?;
                }
                defined.body = self.argument()?;
            }
        }
        // One that there is already stays as it is.
        let is_known = self.macros.contains_key(name)
            || predefined(name).is_some()
            || matches!(name, "begingroup" | "endgroup")
            || Meaning::of(name) != Meaning::Plain;
        if command != "providecommand" || !is_known {
            self.macros.insert(name, defined);
        }
        Some(())
    }

    /// Writes out `found`, reading its arguments. `None` for a mistake, or when
    /// there is too much to write.
    fn expand(&mut self, found: &Macro<'a>) -> Option<()> {
        self.expansions += 1;
        if self.expansions > MAX_EXPANSIONS {
            return None;
        }
        let arguments: Vec<_> = (0..found.parameters)
            .map(|_| self.argument())
            .collect::<Option<_>>()?;
        for token in found.body.iter().rev() {
            let argument = match token {
                Token::Parameter(number) => arguments.get(*number)?.as_slice(),
                token => std::slice::from_ref(token),
            };
            // `math-core` writes `{}` for an empty argument.
            let argument = if argument.is_empty() {
                &[Token::Open, Token::Close]
            } else {
                argument
            };
            self.written_by_macros += argument.len();
            if self.wrote_too_much() {
                return None;
            }
            for token in argument.iter().rev() {
                self.written.push_front(*token);
            }
        }
        Some(())
    }
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        loop {
            let token = self.next_written()?;
            let (Token::Command(name) | Token::BuiltIn(name)) = token else {
                return Some(token);
            };
            let found = match token {
                Token::Command(name) => self.macros.get(name).cloned(),
                _ => None,
            };
            let found = found.or_else(|| {
                self.has_choice |= name == "mathchoice";
                predefined(name)
            });
            if let Some(found) = found {
                self.expand(&found)?;
            } else if DEFINING.contains(&name) {
                self.define(name)?;
            } else if name != "global" {
                return Some(token.as_brace());
            }
        }
    }
}

/// The names of the macros of rinx that `latex` defines with `\newcommand` or
/// `\providecommand`. The formula's own definition is to win over them, as
/// `\def` and `\renewcommand` make it do without help.
pub(super) fn defined_anew(latex: &str) -> BTreeSet<&str> {
    // Few formulas define anything, and only those are read for it.
    if !latex.contains("command") {
        return BTreeSet::new();
    }
    // What is left out changes how the formula reads, and so what it defines:
    // it is read again until no name is added.
    let mut left_out = BTreeSet::new();
    loop {
        let mut tokens = Tokens::without(latex, &left_out);
        tokens.by_ref().for_each(drop);
        let known = left_out.len();
        left_out.extend(tokens.defined_anew);
        if left_out.len() == known {
            return left_out;
        }
    }
}

/// The commands that `math-core` replaces with others and what they take as an
/// argument, like a macro. Those without an argument do not matter here.
///
/// Of the four of `\mathchoice` it takes one, whichever that is, without its
/// braces. Behind the `\displaystyle` each counts as a level until its group
/// ends, since a command in it may go on with what follows.
const PREDEFINED: [(&str, &str); 13] = [
    ("Bra", r"\left\langle #1 \right|"),
    ("Braket", r"\left\langle #1 \right\rangle"),
    ("Ket", r"\left| #1 \right\rangle"),
    ("Set", r"\left\{ #1 \right\}"),
    ("bra", r"\langle #1 \rvert"),
    ("braket", r"\langle #1 \rangle"),
    ("fbox", r"\boxed \text{#1}"),
    ("ket", r"\lvert #1 \rangle"),
    ("mathchoice", r"\displaystyle{{#1}{#2}{#3}{#4}}"),
    ("pmod", r"(\operatorname{mod} #1)"),
    ("pod", r"(#1)"),
    ("set", r"\{ #1 \}"),
    ("textcolor", r"{\color{#1} #2}"),
];

/// The macro that the command `name` of `math-core` is, whatever the formula
/// defines the commands in it to be.
fn predefined(name: &str) -> Option<Macro<'static>> {
    let (_, latex) = PREDEFINED.iter().find(|(known, _)| *known == name)?;
    let mut found = Macro::of(latex);
    for token in &mut found.body {
        if let Token::Command(name) = *token {
            *token = Token::BuiltIn(name);
        }
    }
    Some(found)
}

/// The commands that define a macro.
const DEFINING: [&str; 6] = [
    "def",
    "gdef",
    "let",
    "newcommand",
    "providecommand",
    "renewcommand",
];

/// The first token of `latex` and what stands behind it.
fn first_token(latex: &str) -> Option<(Token<'_>, &str)> {
    let latex = latex.trim_ascii_start();
    let first = latex.chars().next()?;
    let rest = &latex[first.len_utf8()..];
    Some(match first {
        '\\' => command(rest),
        '{' => (Token::Open, rest),
        '}' => (Token::Close, rest),
        '%' => {
            let rest = rest.split_once('\n').map_or("", |(_, rest)| rest);
            (Token::Comment, rest)
        }
        '#' => {
            let digit = rest.chars().next().and_then(|digit| digit.to_digit(10));
            let number = digit.and_then(|digit| usize::try_from(digit).ok()?.checked_sub(1));
            match number {
                Some(number) => (Token::Parameter(number), &rest[1..]),
                None => (Token::Char('#'), rest),
            }
        }
        _ => (Token::Char(first), rest),
    })
}

/// The command written behind a backslash, `latex`, and what stands behind it.
fn command(latex: &str) -> (Token<'_>, &str) {
    let letters = latex.find(|character: char| !character.is_ascii_alphabetic());
    let end = match letters {
        Some(0) => latex.chars().next().map_or(0, char::len_utf8),
        Some(end) => end + usize::from(latex[end..].starts_with('*')),
        None => latex.len(),
    };
    let (name, rest) = latex.split_at(end);
    match name {
        "begin" | "end" => {
            let environment = rest.trim_ascii_start().strip_prefix('{');
            let environment = environment.and_then(|rest| rest.split_once('}'));
            let (environment, rest) = environment.unwrap_or(("", rest));
            let environment = environment.trim();
            if name == "begin" {
                (Token::Begin(environment), rest)
            } else {
                (Token::End(environment), rest)
            }
        }
        _ => (Token::Command(name), rest),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tokens of `latex` with its macros written out, as LaTeX.
    fn written_out(latex: &str) -> String {
        Tokens::of(latex).map(shown).collect::<Vec<_>>().join(" ")
    }

    fn shown(token: Token<'_>) -> String {
        match token {
            Token::Command(name) | Token::BuiltIn(name) => format!("\\{name}"),
            Token::Begin(name) => format!("begin({name})"),
            Token::End(name) => format!("end({name})"),
            Token::Open => "{".to_string(),
            Token::Close => "}".to_string(),
            Token::Parameter(number) => format!("#{number}"),
            Token::Comment => "%".to_string(),
            Token::Char(character) => character.to_string(),
        }
    }

    #[test]
    fn test_a_formula_is_split_as_math_core_splits_it() {
        // Given
        let latex = "\\frac1{é} \\,\\{\\hat*x% \\a }\n\\begin {align*}\\end{align*}#1#\\begingroup\\endgroup\\";

        // When
        let tokens = written_out(latex);

        // Then
        let expected = "\\frac 1 { é } \\, \\{ \\hat* x % begin(align*) end(align*) #0 # { } \\";
        assert_eq!(tokens, expected);
    }

    #[test]
    fn test_first_token_and_command_give_what_stands_behind() {
        // When / Then
        assert_eq!(first_token("  "), None);
        assert_eq!(first_token(" {x"), Some((Token::Open, "x")));
        assert_eq!(command("é x"), (Token::Command("é"), " x"));
        assert_eq!(command("begin x"), (Token::Begin(""), " x"));
    }

    #[test]
    fn test_macros_are_written_out() {
        // Given
        let formulas = [
            (r"\def\a{x}\a\a", "x x"),
            (r"\gdef\a#1#2{#2 #1}\a x{y z}", "y z x"),
            (r"\newcommand{\v}[1]{\mathbf{#1}}\v x", r"\mathbf { x }"),
            (r"\newcommand\v{y}\renewcommand\v z \v", "z"),
            (r"\def\a#1{(#1)}\a{}", "( { } )"),
            // A name is looked up when it is used, but for one that `\let` gives.
            (r"\def\a{\b}\def\b{x}\a", "x"),
            (r"\let\a=\vec\renewcommand\vec{\a}\vec", r"\vec"),
            (r"\def\b{x}\let\a\b\def\b{y}\a", "x"),
            (r"\let\a{\a", "{"),
            (r"\providecommand\sqrt{x}\sqrt", r"\sqrt"),
            (r"\providecommand\a{x}\providecommand\a{y}\a", "x"),
            (r"\global\def\a{x}\a", "x"),
            (r"\def\a#1{(#1)}\a\begingroup x\endgroup", "( x )"),
            (r"\providecommand\endgroup{x}\endgroup", "}"),
            (r"\renewcommand\endgroup{x}\endgroup", "x"),
        ];

        for (latex, expected) in formulas {
            // When / Then
            assert_eq!(written_out(latex), expected, "{latex}");
        }
    }

    #[test]
    fn test_what_math_core_defines_itself_is_written_out() {
        // When / Then
        assert_eq!(written_out(r"\pod{x}"), "( x )");
        assert_eq!(written_out(r"\textcolor{red}x"), r"{ \color { r e d } x }");
        assert!(predefined("alpha").is_none());
        let mut tokens = Tokens::of(r"x\mathchoice abcd");
        assert_eq!(tokens.next(), Some(Token::Char('x')));
        assert!(!tokens.have_choice());
        assert_eq!(tokens.next(), Some(Token::BuiltIn("displaystyle")));
        assert!(tokens.have_choice());
    }

    #[test]
    fn test_the_macros_of_rinx_are_written_out() {
        // Given
        let logo = r"{ \text { T } \kern - . 1 6 6 7 e m \raisebox { - . 5 e x } { E } \kern - . 1 2 5 e m \text { X } }";

        // When / Then
        assert_eq!(written_out(r"\TeX"), logo);
        assert!(written_out(r"\LaTeX").ends_with(&format!("{logo} }}")));
        assert_eq!(written_out(r"\providecommand\TeX{x}\TeX"), "x");
        assert_eq!(written_out(r"\renewcommand\TeX{x}\TeX"), "x");
    }

    #[test]
    fn test_macro_of_counts_its_parameters() {
        // When
        let found = Macro::of(r"\hat #2");

        // Then
        assert_eq!(found.parameters, 2);
        assert_eq!(found.body, [Token::Command("hat"), Token::Parameter(1)]);
        assert_eq!(Macro::of("x").parameters, 0);
    }

    #[test]
    fn test_defined_anew_names_the_macros_of_rinx_that_a_formula_defines() {
        // Given
        for (latex, expected) in [
            (
                r"\newcommand{\mbox}[1]{#1}\providecommand\TeX{T}",
                &["TeX", "mbox"][..],
            ),
            (
                r"\newcommand{\foo}{x} \renewcommand{\mbox}{y} \def\hbox{z}",
                &[],
            ),
            ("% \\newcommand{\\mbox}{y}", &[]),
        ] {
            // When
            let names = defined_anew(latex);

            // Then
            assert_eq!(names.into_iter().collect::<Vec<_>>(), expected, "{latex}");
        }
    }

    #[test]
    fn test_latex_keeps_its_logo_in_the_check_when_tex_is_defined_anew() {
        // Given
        let logo = written_out(r"\TeX");

        // When
        let written = written_out(r"\newcommand\TeX{x}\LaTeX");

        // Then
        assert!(written.ends_with(&format!("{logo} }}")), "{written}");
    }

    #[test]
    fn test_defined_anew_reads_the_formula_with_the_macros_math_core_is_given() {
        // Given a `\TeX` that would swallow what stands behind a `\LaTeX` using it
        let latex = r"\newcommand{\TeX}[2]{}\LaTeX\newcommand{\mbox}{z}";

        // When
        let names = defined_anew(latex);

        // Then
        assert_eq!(names, BTreeSet::from(["TeX", "mbox"]));
    }

    #[test]
    fn test_defined_anew_names_a_macro_whose_definition_is_not_finished() {
        // When
        let names = defined_anew(r"\newcommand{\mbox}[x]{z}");

        // Then
        assert_eq!(names, BTreeSet::from(["mbox"]));
    }

    #[test]
    fn test_a_mistake_ends_the_formula() {
        for latex in [
            r"x\def",
            r"x\def a{b}c",
            r"x\newcommand\a[b]{c}d",
            r"x\newcommand\a[1b]{c}d",
            r"x\def\a#1{b}\a",
            r"x\def\a{#1}\a b",
            r"x\def\a{b",
            r"x\let\a",
        ] {
            // When / Then
            assert_eq!(written_out(latex), "x", "{latex}");
        }
    }

    #[test]
    fn test_a_macro_without_end_is_left_when_math_core_leaves_it() {
        // Given
        let mut tokens = Tokens::of(r"\def\a{x\a}\a");

        // When
        let count = tokens.by_ref().count();

        // Then
        assert_eq!(count, MAX_EXPANSIONS);
        assert!(!tokens.wrote_too_much());
    }

    #[test]
    fn test_a_macro_that_doubles_its_argument_is_stopped() {
        // Given
        let mut tokens = Tokens::of(r"\def\a#1{\a{#1#1}}\a x");

        // When
        let count = tokens.by_ref().count();

        // Then
        assert_eq!(count, 0);
        assert!(tokens.wrote_too_much());
    }

    #[test]
    fn test_take_bracket_takes_nothing_else() {
        // Given
        let mut tokens = Tokens::of("[x");

        // When / Then
        assert!(tokens.take_bracket());
        assert!(!tokens.take_bracket());
        assert_eq!(tokens.next(), Some(Token::Char('x')));
        assert!(!tokens.take_bracket());
    }
}
