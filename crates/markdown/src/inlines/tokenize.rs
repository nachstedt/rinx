//! Reading a text into tokens, and those into a tree (markdown-it's
//! `parser_inline`).

use super::state::State;
use super::{
    autolink, backticks, build, emphasis, entity, escape, html_inline, link, myst_role, newline,
};
use crate::definitions::LinkDefinitions;
use crate::inline_tree::Inlines;
use crate::options::Options;
use crate::text::Text;

/// Reads the markup within `text`, which is that of a paragraph or heading.
///
/// `definitions` are those of the whole document, since a link may stand above
/// its definition. How much of [`Options::nesting_left`] the content around
/// the text takes is for the caller to say.
#[must_use]
pub fn parse_inline<'a>(
    text: &Text<'a>,
    definitions: &LinkDefinitions,
    options: &Options,
) -> Inlines<'a> {
    let source = text.joined();
    let mut state = State::new(&source, definitions, options.syntax);
    tokenize(&mut state);
    let State {
        tokens, refused, ..
    } = state;
    let roles = emphasis::roles(&source, &tokens);
    build::build(
        &source,
        tokens,
        &roles,
        &text.positions(),
        refused,
        options.nesting_left,
    )
}

/// Reads the whole text of `state` into its tokens.
pub(super) fn tokenize(state: &mut State) {
    loop {
        while let Some(byte) = state.byte(state.at) {
            read_token(state, byte);
        }
        if link::finish(state) {
            break;
        }
    }
}

/// Reads what starts with `byte`, the next one of the text.
///
/// A new rule takes its place at the character it starts with, in
/// [`starts_markup`] as well. Where several start with one character, they are
/// tried in markdown-it's order.
pub(super) fn read_token(state: &mut State, byte: u8) {
    match byte {
        b'\n' => newline::read(state),
        b'\\' => escape::read(state),
        b'{' => {
            if !myst_role::read(state) {
                state.push_text(1);
            }
        }
        b'`' => backticks::read(state),
        b'*' | b'_' => emphasis::read(state),
        b'[' | b'!' => link::open(state),
        b']' => link::close(state),
        b'<' => {
            if !autolink::read(state) && !html_inline::read(state) {
                state.push_text(1);
            }
        }
        b'&' => entity::read(state),
        _ => state.push_text(text_length(state.rest())),
    }
}

/// Whether a rule other than that for text starts with `byte`. All are ASCII.
const fn starts_markup(byte: u8) -> bool {
    matches!(
        byte,
        b'\n' | b'\\' | b'{' | b'`' | b'*' | b'_' | b'[' | b'!' | b']' | b'<' | b'&'
    )
}

/// [`starts_markup`] for each byte: a look at a table is faster than up to
/// eleven comparisons, and most bytes of a text are asked about.
static STARTS_MARKUP: [bool; 256] = {
    let mut table = [false; 256];
    let mut byte = 0;
    while byte < 128 {
        table[byte as usize] = starts_markup(byte);
        byte += 1;
    }
    table
};

/// How many bytes of `rest` stand before the next markup (the `text` rule).
fn text_length(rest: &str) -> usize {
    let mut bytes = rest.bytes();
    let next = bytes.position(|byte| STARTS_MARKUP[usize::from(byte)]);
    next.unwrap_or(rest.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inlines::test_support::{abc, outline, read, text, tokens};
    use crate::parse;

    #[test]
    fn test_parse_inline_reads_every_kind_of_markup() {
        // Given
        let source = "a *b* **c** `d` [e](/f) ![g][a]\n<hh:i>\\!&amp;<j>";

        // When
        let inlines = parse_inline(&text(source), &abc(), &Options::commonmark(1))
            .nodes
            .len();

        // Then
        assert_eq!(
            read(source),
            "a {em b} {strong c} {code d} {link e|/f} {image g|/a Full}{soft}\
             {auto hh:i}{\\!}{&&}{html <j>}"
        );
        assert_eq!(inlines, 15);
    }

    #[test]
    fn test_parse_inline_shares_the_definitions() {
        // Given
        let mut table = abc();
        let options = Options::commonmark(1);
        let before = parse_inline(&text("[a] [d]"), &table, &options);

        // When — more are entered while what was read before is in use
        for definition in parse("[d]: /d", &options).definitions {
            table.enter(definition);
        }
        let after = parse_inline(&text("[a] [d]"), &table, &options);

        // Then
        assert_eq!(outline(&before), "{link a|/a Shortcut} [d]");
        assert_eq!(outline(&after), "{link a|/a Shortcut} {link d|/d Shortcut}");
    }

    #[test]
    fn test_parse_inline_of_an_empty_text() {
        // Given
        let definitions = abc();

        // When
        let inlines = parse_inline(&Text::default(), &definitions, &Options::commonmark(1));

        // Then
        assert_eq!(outline(&inlines), "");
    }

    #[test]
    fn test_tokenize_leaves_nothing_out() {
        // Given
        let source = "é <a <b:c *`` ]![x]\n &c\\";

        // When
        let pieces = tokens(source, |_| true);

        // Then
        assert_eq!(pieces.concat(), source);
    }

    #[test]
    fn test_text_length_ends_at_the_next_markup() {
        // Given / When / Then
        assert_eq!(text_length("é$ *"), 4);
        assert_eq!(text_length("ab"), 2);
    }

    #[test]
    fn test_starts_markup_is_ascii_punctuation_or_a_line_ending() {
        // Given / When
        let bytes: Vec<u8> = (0..=255).filter(|&byte| starts_markup(byte)).collect();

        // Then
        assert_eq!(bytes, b"\n!&*<[\\]_`{");
        for byte in 0..=255 {
            assert_eq!(STARTS_MARKUP[usize::from(byte)], starts_markup(byte));
        }
    }
}
