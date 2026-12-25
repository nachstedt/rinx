//! The syntax of `MyST`, compared with what markdown-it-py and its plugins make
//! of it. `tests/myst/README.md` says where the files come from.

mod html;
mod merged;
mod outline;
mod slices;

use regex::{Captures, Regex};
use rinx_markdown::{Feature, Options, Syntax, normalize, parse};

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

/// That of `title` and `features`, as the tests of the plugins read a text: math
/// has neither spaces nor digits next to its `$`.
fn syntax_for(title: &str, features: &[Feature]) -> Syntax {
    let syntax = syntax_of(title)
        .without(Feature::MathSpaces)
        .without(Feature::MathDigits);
    syntax.with_all(features.iter().copied().collect())
}

/// The syntax of `MyST` as `title` changes it: `(+table -code)` at its end
/// turns the first rule on and the second off, `+dollarmath`,
/// `+gfm_autolink` and `+substitution` all of their rules on. How that reads math is as MyST-Parser sets it.
fn syntax_of(title: &str) -> Syntax {
    let myst = Syntax::MYST
        .with(Feature::MathLabels)
        .with(Feature::MathSpaces)
        .with(Feature::MathDigits)
        .with(Feature::FuzzyLinks);
    let changes = title.strip_suffix(')').and_then(|it| it.rsplit_once('('));
    let changes = changes.map_or("", |(_, changes)| changes).split(' ');
    changes.fold(myst, |syntax, change| {
        let name = change.get(1..).unwrap_or_default();
        match (Feature::from_name(name), change.as_bytes().first()) {
            _ if change == "+attrs_inline" => {
                syntax.with(Feature::Span).with(Feature::InlineAttributes)
            }
            _ if change == "-attr" => syntax.without_all(Feature::of_rule("attr").expect("a rule")),
            (Some(feature), Some(b'+')) => syntax.with(feature),
            (Some(feature), Some(b'-')) => syntax.without(feature),
            _ if change == "+dollarmath" => {
                syntax.with(Feature::MathBlock).with(Feature::InlineMath)
            }
            _ if change == "+gfm_autolink" => syntax
                .with(Feature::GfmWww)
                .with(Feature::GfmProtocol)
                .with(Feature::GfmEmail),
            _ if change == "+substitution" => syntax
                .with(Feature::SubstitutionBlock)
                .with(Feature::SubstitutionInline),
            _ if title.ends_with("DISABLE-CODEBLOCKS") => syntax.without(Feature::IndentedCode),
            _ => syntax,
        }
    })
}

#[test]
fn test_the_blocks_and_markup_are_those_of_myst_parser() {
    // Given
    let files = [
        include_str!("myst/cases.md"),
        include_str!("myst/options.md"),
    ];

    for (title, source, expected) in files.iter().flat_map(|file| cases(file)) {
        // When
        let source = normalize(&source);
        let syntax = syntax_of(title);
        let options = Options {
            syntax,
            ..Options::myst(32)
        };
        let document = parse(&source, &options);

        // Then
        let outline = outline::outline(&document, Some(syntax)).join("\n");
        assert_eq!(outline, expected.trim(), "{title}");
        slices::assert_stands_in(&source, &document, syntax);
    }
}

/// The cases whose HTML is another one, with the reason.
const DIFFERENT: [(&str, &str); 2] = [
    (
        "coverage, negative link level",
        "an address in a link is no link, whatever HTML stands before it",
    ),
    (
        "emails with a punycode domain",
        "an email address is shown as written, as between brackets",
    ),
];

/// `html` with the attributes of each tag in one order: the plugins write them as
/// they come.
fn with_sorted_attributes(html: &str) -> String {
    let tag = Regex::new("(<[a-z0-9]+)((?: [a-z]+=\"[^\"]*\"){2,})").expect("a pattern");
    let attribute = Regex::new(" [a-z]+=\"[^\"]*\"").expect("a pattern");
    let sorted = |found: &Captures| {
        let mut attributes: Vec<_> = attribute
            .find_iter(&found[2])
            .map(|it| it.as_str())
            .collect();
        attributes.sort_unstable();
        format!("{}{}", &found[1], attributes.concat())
    };
    tag.replace_all(html, sorted).into_owned()
}

#[test]
fn test_the_html_is_that_of_the_plugins() {
    // Given
    let struck = Feature::Strikethrough;
    let math = [
        Feature::MathBlock,
        Feature::InlineMath,
        Feature::MathLabels,
        Feature::DoubleInlineMath,
    ];
    let files = [
        (include_str!("myst/tables.md"), &[][..]),
        (include_str!("myst/myst_block.md"), &[]),
        (include_str!("myst/myst_role.md"), &[]),
        (include_str!("myst/alerts.md"), &[Feature::Alert]),
        (include_str!("myst/colon_fence.md"), &[Feature::ColonFence]),
        (include_str!("myst/deflist.md"), &[Feature::DefinitionList]),
        (include_str!("myst/tasklists.md"), &[Feature::TaskList]),
        (include_str!("myst/strikethrough.md"), &[struck]),
        (
            include_str!("myst/strikethrough_single_tilde.md"),
            &[struck, Feature::SingleTilde],
        ),
        (include_str!("myst/dollar_math.md"), &math),
        (include_str!("myst/amsmath.md"), &[Feature::AmsMath]),
        (
            include_str!("myst/typographer.md"),
            &[Feature::Replacements],
        ),
        (
            include_str!("myst/smartquotes.md"),
            &[Feature::Replacements, Feature::SmartQuotes],
        ),
        (
            include_str!("myst/linkify.md"),
            &[Feature::Linkify, Feature::FuzzyLinks],
        ),
        (
            include_str!("myst/gfm_autolink.md"),
            &[Feature::GfmWww, Feature::GfmProtocol, Feature::GfmEmail],
        ),
        (
            include_str!("myst/substitution.md"),
            &[Feature::SubstitutionBlock, Feature::SubstitutionInline],
        ),
        (include_str!("myst/disable_code_block.md"), &[]),
        (
            include_str!("myst/attrs.md"),
            &[
                Feature::Span,
                Feature::InlineAttributes,
                Feature::BlockAttributes,
            ],
        ),
    ];
    let cases = files.iter().flat_map(|(file, features)| {
        let cases = cases(file).into_iter();
        cases.map(move |case| (features, case))
    });
    let mut compared = 0;

    for (features, (title, source, expected)) in cases {
        // When
        let options = Options {
            syntax: syntax_for(title, features),
            ..Options::myst(1000)
        };
        let html = html::html(&source, options);

        // Then
        let html = with_sorted_attributes(&html.replace(" />", ">"));
        let expected = expected.replace(" />", ">").replace("\" >", "\">");
        let expected = with_sorted_attributes(&expected);
        let is_same = html.trim_end() == expected.trim_end();
        let is_known = DIFFERENT.iter().any(|(known, _)| *known == title);
        assert_eq!(is_same, !is_known, "{title}\n{html}\n{expected}");
        compared += 1;
    }
    assert_eq!(compared, 466);
}
