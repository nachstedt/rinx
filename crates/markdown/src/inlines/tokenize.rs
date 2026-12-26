//! Reading a text into tokens, and those into a tree (markdown-it's
//! `parser_inline`).

use super::state::State;
use super::{
    autolink, backticks, build, emphasis, entity, escape, gfm_autolink, html_inline, link, linkify,
    math_inline, myst_role, newline, smartquotes, strikethrough,
};
use crate::definitions::LinkDefinitions;
use crate::inline_tree::Inlines;
use crate::options::{Feature, Options, Syntax};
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
    let tokens = linkify::without_links_in_links(&source, definitions, options.syntax, tokens);
    let roles = emphasis::roles(&source, &tokens);
    let positions = text.positions();
    let mut inlines = build::build(&source, tokens, &roles, &positions, refused, options);
    if options.syntax.has(Feature::SmartQuotes) {
        smartquotes::typeset(&mut inlines.nodes, &source, &positions);
    }
    inlines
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
    let syntax = state.syntax;
    match byte {
        b'\n' => newline::read(state),
        b'\\' if syntax.has(Feature::Escape) => escape::read(state),
        b'{' if syntax.has(Feature::Role) && myst_role::read(state) => {}
        b'`' if syntax.has(Feature::Code) => backticks::read(state),
        b'$' if syntax.has(Feature::InlineMath) && math_inline::read(state) => {}
        b'*' | b'_' if syntax.has(Feature::Emphasis) => emphasis::read(state),
        b'~' if syntax.has(Feature::Strikethrough) => strikethrough::read(state),
        b'[' | b'!' => link::open(state),
        b']' => link::close(state),
        b'<' if syntax.has(Feature::Autolink) && autolink::read(state) => {}
        b'<' if syntax.has(Feature::InlineHtml) && html_inline::read(state) => {}
        b'&' if syntax.has(Feature::Entity) => entity::read(state),
        b':' if syntax.has(Feature::Linkify) && linkify::read(state) => {}
        b':' if syntax.has(Feature::GfmProtocol) && gfm_autolink::read_with_scheme(state) => {}
        b'w' if syntax.has(Feature::GfmWww) && gfm_autolink::read_www(state) => {}
        b'@' if syntax.has(Feature::GfmEmail) && gfm_autolink::read_email(state) => {}
        // Whatever starts no markup here is one character of text.
        _ => {
            let starts = if syntax.has_any(ADDRESSES) {
                &STARTS_MARKUP_OR_ADDRESS
            } else {
                &STARTS_MARKUP
            };
            state.push_text(text_length(state.rest(), starts).max(1));
        }
    }
}

/// What reads an address at a character that starts no other markup.
const ADDRESSES: Syntax = Syntax::NONE
    .with(Feature::Linkify)
    .with(Feature::GfmProtocol)
    .with(Feature::GfmWww)
    .with(Feature::GfmEmail);

/// Whether a rule other than that for text starts with `byte`, but for those in
/// [`ADDRESSES`]. All are ASCII.
const fn starts_markup(byte: u8) -> bool {
    matches!(
        byte,
        b'\n' | b'\\' | b'{' | b'`' | b'$' | b'*' | b'_' | b'~' | b'[' | b'!' | b']' | b'<' | b'&'
    )
}

/// [`starts_markup`] for each byte: a look at a table is faster than up to
/// thirteen comparisons, and most bytes of a text are asked about.
static STARTS_MARKUP: [bool; 256] = markup_starts(false);

/// The same with the characters at which an address is found.
static STARTS_MARKUP_OR_ADDRESS: [bool; 256] = markup_starts(true);

/// The table for these.
const fn markup_starts(with_addresses: bool) -> [bool; 256] {
    let mut table = [false; 256];
    let mut byte = 0;
    while byte < 128 {
        let starts_address = with_addresses && matches!(byte, b':' | b'w' | b'@');
        table[byte as usize] = starts_markup(byte) || starts_address;
        byte += 1;
    }
    table
}

/// How many bytes of `rest` stand before the next markup (the `text` rule), which
/// `starts` with one of these.
fn text_length(rest: &str, starts: &[bool; 256]) -> usize {
    let mut bytes = rest.bytes();
    let next = bytes.position(|byte| starts[usize::from(byte)]);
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
    fn test_read_token_takes_what_is_not_read_for_text() {
        // Given
        let source = "a *b* `d` [e](/f) ![g][a]\n<hh:i> \\!&amp;<j> [^k] {l}`m`";
        let all = outline_without(source, Syntax::NONE);
        let cases = [
            (Feature::Escape, "{\\!}", "\\!"),
            (Feature::Role, "{role l m}", "{l}{code m}"),
            (Feature::Code, "{code d}", "`d`"),
            (Feature::Emphasis, "{em b}", "*b*"),
            (Feature::Link, "{link e|/f}", "[e](/f)"),
            (Feature::Image, "{image g|/a Full}", "!{link g|/a Full}"),
            (Feature::Autolink, "{auto hh:i}", "<hh:i>"),
            (Feature::InlineHtml, "{html <j>}", "<j>"),
            (Feature::Entity, "{&&}", "&amp;"),
            (Feature::FootnoteReference, "{footnote k}", "[^k]"),
        ];

        for (feature, read, text) in cases {
            // When
            let found = outline_without(source, Syntax::NONE.with(feature));

            // Then
            assert!(all.contains(read), "{all}");
            assert_eq!(found, all.replace(read, text), "{feature:?}");
        }
    }

    /// The outline of `source`, read as `MyST` without `left_out`.
    fn outline_without(source: &str, left_out: Syntax) -> String {
        let options = Options {
            nesting_left: 20,
            syntax: Syntax::MYST.without_all(left_out),
        };
        outline(&parse_inline(&text(source), &abc(), &options))
    }

    #[test]
    fn test_parse_inline_reads_nothing_but_lines_without_syntax() {
        // Given
        let source = "a *b* `d` [e](/f) ![a]\\\n<hh:i>  \n \\!&amp;<j> [^k] {l}`m`";

        // When
        let found = outline_without(source, Syntax::MYST);

        // Then
        assert_eq!(
            found,
            source.replace("  \n ", "{soft}").replace('\n', "{soft}")
        );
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
        assert_eq!(text_length("é# *", &STARTS_MARKUP), 4);
        assert_eq!(text_length("aw", &STARTS_MARKUP), 2);
        assert_eq!(text_length("aw", &STARTS_MARKUP_OR_ADDRESS), 1);
    }

    #[test]
    fn test_starts_markup_is_ascii_punctuation_or_a_line_ending() {
        // Given / When
        let bytes: Vec<u8> = (0..=255).filter(|&byte| starts_markup(byte)).collect();

        // Then
        assert_eq!(bytes, b"\n!$&*<[\\]_`{~");
        for byte in 0..=255 {
            let is_markup = starts_markup(byte);
            assert_eq!(STARTS_MARKUP[usize::from(byte)], is_markup);
            let is_either = is_markup || b":w@".contains(&byte);
            assert_eq!(STARTS_MARKUP_OR_ADDRESS[usize::from(byte)], is_either);
        }
    }
}
