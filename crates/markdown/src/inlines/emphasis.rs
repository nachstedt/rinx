//! `*emphasis*`, `**strong emphasis**` and `~~struck text~~`: what the runs of
//! these characters do.

use super::balance_pairs::{Delimiter, Marker, balance_pairs};
use super::state::{Container, State, Token, TokenKind};
use super::strikethrough;
use crate::characters::{is_punctuation, is_whitespace};

/// What the characters of a pair do to the text between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Effect {
    Emphasis,
    Strong,
    /// By `~` on either side.
    StruckByOne,
    /// By `~~`.
    StruckByTwo,
}

impl Effect {
    /// How many characters mark it on either side.
    pub(super) const fn width(self) -> usize {
        match self {
            Self::Emphasis | Self::StruckByOne => 1,
            Self::Strong | Self::StruckByTwo => 2,
        }
    }
}

/// What a character of a [`TokenKind::Delimiters`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    /// Text.
    Text,
    /// The first character that starts an effect.
    Open(Effect),
    /// The first character that ends one.
    Close(Effect),
    /// The second character of `**`, `__` or `~~`.
    Second,
}

/// Reads the run of `*` or `_` at `state.at`.
pub(super) fn read(state: &mut State) {
    let marker = state.byte(state.at);
    let run = state
        .rest()
        .bytes()
        .take_while(|&byte| Some(byte) == marker);
    state.push(run.count(), TokenKind::Delimiters);
}

/// The role of each character in the delimiters among `tokens`, in the order
/// written. `source` is the text they were read from.
pub(super) fn roles(source: &str, tokens: &[Token]) -> Vec<Role> {
    let mut roles = Vec::new();
    // The delimiters of each link that is open, and those outside of links,
    // each with its index in `roles`. Emphasis cannot reach out of a link.
    let mut levels = vec![Level::default()];
    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            TokenKind::Delimiters => {
                let flanks = flanks(source, tokens, index);
                if let Some(level) = levels.last_mut() {
                    level.add(source, token, flanks, roles.len());
                }
                roles.resize(roles.len() + token.range.len(), Role::Text);
            }
            TokenKind::Open(..) => levels.push(Level::default()),
            TokenKind::Close(_) => {
                if let Some(level) = levels.pop() {
                    level.assign(&mut roles);
                }
            }
            _ => {}
        }
    }
    for level in levels {
        level.assign(&mut roles);
    }
    roles
}

/// The delimiters that can form pairs with each other.
#[derive(Debug, Default)]
struct Level {
    delimiters: Vec<Delimiter>,
    /// The index of each in the list of roles.
    roles: Vec<usize>,
}

impl Level {
    /// Adds each delimiter of the run `token`, whose first character has the role
    /// at index `role`.
    fn add(&mut self, source: &str, token: &Token, flanks: Flanks, role: usize) {
        let marker = match source.as_bytes()[token.range.start] {
            b'*' => Marker::Asterisk,
            b'_' => Marker::Underscore,
            _ => {
                for (offset, delimiter) in strikethrough::delimiters(&token.range, flanks) {
                    self.roles.push(role + offset);
                    self.delimiters.push(delimiter);
                }
                return;
            }
        };
        let run_length = token.range.len();
        for (offset, at) in token.range.clone().enumerate() {
            self.roles.push(role + offset);
            self.delimiters.push(Delimiter {
                marker,
                at,
                width: 1,
                behind_one: false,
                run_length,
                opens: flanks.can_open(marker),
                closes: flanks.can_close(marker),
                closer: None,
            });
        }
    }

    /// Pairs the delimiters, and writes what each is to `roles`
    /// (`postProcess`).
    fn assign(mut self, roles: &mut [Role]) {
        balance_pairs(&mut self.delimiters);
        let delimiters = &self.delimiters;
        strikethrough::assign(delimiters, &self.roles, roles);
        let mut index = delimiters.len();
        while index > 0 {
            index -= 1;
            let Some(closer) = delimiters[index].closer else {
                continue;
            };
            if delimiters[index].marker == Marker::Tilde {
                continue;
            }
            // `*` within `*`, without anything between them on either side,
            // make one strong emphasis.
            let is_strong = index > 0
                && delimiters[index - 1].closer == Some(closer + 1)
                && delimiters[index].follows(&delimiters[index - 1])
                && delimiters[closer + 1].follows(&delimiters[closer]);
            if is_strong {
                roles[self.roles[index]] = Role::Second;
                roles[self.roles[closer + 1]] = Role::Second;
                index -= 1;
            }
            let effect = if is_strong {
                Effect::Strong
            } else {
                Effect::Emphasis
            };
            roles[self.roles[index]] = Role::Open(effect);
            roles[self.roles[closer]] = Role::Close(effect);
        }
    }
}

/// What a character beside a run of delimiters is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Beside {
    Space,
    Punctuation,
    Other,
}

impl Beside {
    /// What `character` is. The start and end of a text count as spaces.
    fn new(character: Option<char>) -> Self {
        match character {
            Some(character) if is_punctuation(character) => Self::Punctuation,
            Some(character) if !is_whitespace(character) => Self::Other,
            _ => Self::Space,
        }
    }
}

/// What stands on either side of a run of delimiters (`scanDelims`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Flanks {
    before: Beside,
    after: Beside,
}

/// What stands on either side of the delimiters at `index` of `tokens`.
///
/// As in markdown-it, the end of a link or image counts as a space, and so does
/// the start of an image, but the start of a link is its `[`.
pub(super) fn flanks(source: &str, tokens: &[Token], index: usize) -> Flanks {
    let kind = |index: Option<usize>| Some(&tokens.get(index?)?.kind);
    let range = &tokens[index].range;
    let before = match kind(index.checked_sub(1)) {
        Some(TokenKind::Open(Container::Image(_))) => None,
        _ => source[..range.start].chars().next_back(),
    };
    let after = match kind(Some(index + 1)) {
        Some(TokenKind::Close(_)) => None,
        _ => source[range.end..].chars().next(),
    };
    Flanks {
        before: Beside::new(before),
        after: Beside::new(after),
    }
}

impl Flanks {
    /// Whether the run is left-flanking, in the specification's words.
    fn is_left_flanking(self) -> bool {
        match self.after {
            Beside::Space => false,
            Beside::Punctuation => self.before != Beside::Other,
            Beside::Other => true,
        }
    }

    /// Whether the run is right-flanking, in the specification's words.
    fn is_right_flanking(self) -> bool {
        let Self { before, after } = self;
        Self {
            before: after,
            after: before,
        }
        .is_left_flanking()
    }

    /// Whether a run of `marker` can start an effect: `_` not within a word.
    pub(super) fn can_open(self, marker: Marker) -> bool {
        self.is_left_flanking()
            && (marker != Marker::Underscore
                || !self.is_right_flanking()
                || self.before == Beside::Punctuation)
    }

    /// Whether a run of `marker` can end one: `_` not within a word.
    pub(super) fn can_close(self, marker: Marker) -> bool {
        self.is_right_flanking()
            && (marker != Marker::Underscore
                || !self.is_left_flanking()
                || self.after == Beside::Punctuation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;
    use crate::definitions::LinkDefinitions;
    use crate::inlines::test_support::{read as outline, tokens};
    use crate::inlines::tokenize::tokenize;

    fn flanks_of(before: &str, after: &str) -> Flanks {
        Flanks {
            before: Beside::new(before.chars().next()),
            after: Beside::new(after.chars().next()),
        }
    }

    #[test]
    fn test_read_takes_a_run_of_one_character() {
        // Given / When
        let runs = tokens("**_*a", |token| token.kind == TokenKind::Delimiters);

        // Then
        assert_eq!(runs, ["**", "_", "*"]);
    }

    #[test]
    fn test_emphasis_nests_as_the_specification_says() {
        // Given
        let cases = [
            ("*a* _b_ **c** __d__", "{em a} {em b} {strong c} {strong d}"),
            ("***a***", "{em {strong a}}"),
            ("****a****", "{strong {strong a}}"),
            ("***a** b*", "{em {strong a} b}"),
            ("**a*", "*{em a}"),
            ("*a**b*", "{em a**b}"),
            ("a_b_c a*b*c", "a_b_c a{em b}c"),
            ("* a *", "* a *"),
            ("**", "**"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(outline(source), expected, "{source}");
        }
    }

    #[test]
    fn test_emphasis_does_not_reach_out_of_a_link() {
        // Given / When / Then
        assert_eq!(outline("*[x*](u)"), "*{link x*|u}");
        assert_eq!(outline("*[x](u)*"), "{em {link x|u}}");
        assert_eq!(outline("[*x](u)*"), "{link *x|u}*");
        assert_eq!(outline("*[x*]"), "{em [x}]");
    }

    #[test]
    fn test_roles_number_the_characters_of_all_runs() {
        // Given
        let definitions = LinkDefinitions::default();
        let source = "**a** *";
        let mut state = State::new(source, &definitions, &Options::myst(1));
        tokenize(&mut state);

        // When
        let roles = roles(source, &state.tokens);

        // Then
        let strong = Effect::Strong;
        let expected = [
            Role::Open(strong),
            Role::Second,
            Role::Close(strong),
            Role::Second,
            Role::Text,
        ];
        assert_eq!(roles, expected);
    }

    #[test]
    fn test_assign_makes_adjacent_pairs_strong() {
        // Given
        let source = "***a***";
        let run = |range| Token {
            range,
            kind: TokenKind::Delimiters,
        };
        let mut level = Level::default();
        level.add(source, &run(0..3), flanks_of(" ", "a"), 1);
        level.add(source, &run(4..7), flanks_of("a", " "), 4);
        let mut roles = [Role::Text; 7];

        // When
        level.assign(&mut roles);

        // Then
        let (weak, strong) = (Effect::Emphasis, Effect::Strong);
        let expected = [
            Role::Text,
            Role::Open(weak),
            Role::Open(strong),
            Role::Second,
            Role::Close(strong),
            Role::Second,
            Role::Close(weak),
        ];
        assert_eq!(roles, expected);
    }

    #[test]
    fn test_width_is_the_length_of_a_marker() {
        // Given / When / Then
        assert_eq!(Effect::Emphasis.width(), 1);
        assert_eq!(Effect::Strong.width(), 2);
        assert_eq!(Effect::StruckByOne.width(), 1);
        assert_eq!(Effect::StruckByTwo.width(), 2);
    }

    #[test]
    fn test_flanks_at_the_ends_of_links_and_images() {
        // Given
        let definitions = LinkDefinitions::default();
        for (source, before, after) in [
            ("[*](u)", Beside::Punctuation, Beside::Space),
            ("![*](u)", Beside::Space, Beside::Space),
            ("[*]", Beside::Punctuation, Beside::Punctuation),
            ("*", Beside::Space, Beside::Space),
            ("é*\u{a0}", Beside::Other, Beside::Space),
        ] {
            let mut state = State::new(source, &definitions, &Options::myst(1));
            tokenize(&mut state);
            let is_run = |token: &Token| token.kind == TokenKind::Delimiters;
            let index = state.tokens.iter().position(is_run).expect("a run");

            // When
            let found = flanks(source, &state.tokens, index);

            // Then
            assert_eq!(found, Flanks { before, after }, "{source}");
        }
    }

    #[test]
    fn test_can_open_and_can_close_depend_on_both_sides() {
        // Given — before, after, and whether `*` and `_` open and close
        let cases = [
            (" ", "a", [true, true], [false, false]),
            ("a", " ", [false, false], [true, true]),
            ("a", "a", [true, false], [true, false]),
            ("a", ".", [false, false], [true, true]),
            (".", "a", [true, true], [false, false]),
            (".", ".", [true, true], [true, true]),
            (" ", ".", [true, true], [false, false]),
            (" ", " ", [false, false], [false, false]),
        ];
        let markers = [Marker::Asterisk, Marker::Underscore];

        for (before, after, opens, closes) in cases {
            // When
            let flanks = flanks_of(before, after);

            // Then
            assert_eq!(markers.map(|it| flanks.can_open(it)), opens, "{flanks:?}");
            assert_eq!(markers.map(|it| flanks.can_close(it)), closes, "{flanks:?}");
            assert_eq!(flanks.is_left_flanking(), opens[0]);
            assert_eq!(flanks.is_right_flanking(), closes[0]);
        }
    }
}
