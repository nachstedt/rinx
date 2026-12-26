//! Any text through the Markdown grammar: it must never panic, and each piece
//! of the tree, the markup within a text included, must be the source's text at
//! the place it says.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rinx_markdown::{Options, normalize, normalize_link, normalize_link_text, parse};

#[path = "../../crates/markdown/tests/slices/mod.rs"]
mod slices;

fuzz_target!(|text: &str| {
    let text = normalize(text);
    for nesting_left in [2, 32] {
        let document = parse(&text, &Options { nesting_left });
        slices::assert_stands_in(&text, &document);
    }
    // Destinations are short, and so are the lines that are one.
    for line in text.lines().filter(|line| line.len() < 300) {
        let _ = (normalize_link(line), normalize_link_text(line));
    }
});
