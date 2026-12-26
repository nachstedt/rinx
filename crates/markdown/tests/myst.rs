//! The syntax that `MyST` always reads, compared with what markdown-it-py and
//! its plugins make of it. `tests/myst/README.md` says where the files come
//! from.

mod html;
mod outline;
mod slices;

use rinx_markdown::{Options, Syntax, normalize, parse};

/// The cases in `file`: the title, text and expectation of each.
///
/// Each is a title and two parts, a line with a `.` around and between them.
fn cases(file: &str) -> Vec<(&str, String, &str)> {
    let mut parts = file.split("\n.\n").collect::<Vec<_>>();
    let rest = parts.pop();
    assert_eq!(rest.map(str::trim), Some(""), "the last case is closed");
    assert_eq!(parts.len() % 3, 0, "three parts for each case");
    let cases = parts.chunks(3);
    cases
        .map(|case| (case[0].trim(), format!("{}\n", case[1]), case[2]))
        .collect()
}

#[test]
fn test_the_blocks_and_markup_are_those_of_myst_parser() {
    // Given
    let cases = cases(include_str!("myst/cases.md"));

    for (title, source, expected) in cases {
        // When
        let source = normalize(&source);
        let document = parse(&source, &Options::myst(32));

        // Then
        let outline = outline::outline(&document, true).join("\n");
        assert_eq!(outline, expected.trim(), "{title}");
        slices::assert_stands_in(&source, &document, Syntax::MYST);
    }
}

#[test]
fn test_the_html_is_that_of_the_plugins() {
    // Given
    let files = [
        include_str!("myst/tables.md"),
        include_str!("myst/myst_block.md"),
        include_str!("myst/myst_role.md"),
    ];
    let mut compared = 0;

    for (title, source, expected) in files.iter().flat_map(|file| cases(file)) {
        // There is no way yet to turn off a rule of `CommonMark`.
        if title.contains("DISABLE-CODEBLOCKS") {
            continue;
        }

        // When
        let html = html::html(&source, Options::myst(1000));

        // Then
        let html = html.replace(" />", ">");
        assert_eq!(html.trim_end(), expected.trim_end(), "{title}");
        compared += 1;
    }
    assert_eq!(compared, 73);
}
