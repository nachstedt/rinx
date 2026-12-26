//! Any text through the Markdown grammar: it must never panic, and each piece
//! of the tree, the markup within a text included, must be the source's text at
//! the place it says. Its length and first byte say which syntax is read beside
//! the usual ones.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rinx_markdown::{
    Feature, Options, Syntax, normalize, normalize_link, normalize_link_text, parse,
};

#[path = "../../crates/markdown/tests/slices/mod.rs"]
mod slices;

fuzz_target!(|text: &str| {
    let text = normalize(text);
    for (nesting_left, syntax) in [
        (2, Syntax::MYST),
        (32, Syntax::MYST),
        (32, Syntax::COMMONMARK),
        (32, chosen_syntax(&text)),
    ] {
        let options = Options {
            syntax,
            ..Options::myst(nesting_left)
        };
        let document = parse(&text, &options);
        slices::assert_stands_in(&text, &document, syntax);
    }
    // Destinations are short, and so are the lines that are one.
    for line in text.lines().filter(|line| line.len() < 300) {
        let _ = (normalize_link(line), normalize_link_text(line));
    }
});

/// The features `text` stands for, which has nothing to do with what is
/// written in it.
fn chosen_syntax(text: &str) -> Syntax {
    let seed = text.bytes().take(8).fold(text.len() as u64, |seed, byte| {
        (seed ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    let is_chosen = |index: &usize| seed.rotate_left(17) >> index & 1 == 1;
    let features = Feature::ALL.into_iter().enumerate();
    features
        .filter(|(index, _)| is_chosen(index))
        .map(|(_, feature)| feature)
        .collect()
}
