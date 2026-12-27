//! Where problems in directives, and the parts of a directive an editor
//! colours, are said to stand.

use rinx_ast::{Span, TokenKind};

use crate::myst::test_support::reported;
use crate::parse_placed;

#[test]
fn test_problems_in_a_directive_are_reported_where_they_stand() {
    // Given a directive, and the code and place of each problem in it
    let cases = [
        (
            "an option",
            "```{image} a.png\n:width: 1px\n:b: c\n```\n",
            &[("directive.unknown-option", 3, 1)][..],
        ),
        (
            "an option of a block",
            "```{image} a.png\n---\nwidth: 1px\nb: c\n---\n```\n",
            &[("directive.unknown-option", 4, 1)],
        ),
        (
            "a quoted option",
            "> - ```{image} a.png\n>   :b: c\n>   ```\n",
            &[("directive.unknown-option", 2, 5)],
        ),
        (
            "a block that is no YAML",
            "- ```{note}\n  ---\n  a: b\n  c\n  ---\n  ```\n",
            &[
                ("directive.invalid-options", 4, 3),
                ("directive.missing-content", 1, 3),
            ],
        ),
        (
            "a comment in the options",
            "```{image} a.png\n---\nclass: b # c\n---\n```\n",
            &[("directive.option-comment", 3, 1)],
        ),
        (
            "content",
            "> ````{dropdown}\n> :open:\n>\n> c\n>\n> ```{d}\n> ```\n> ````\n",
            &[("directive.unknown", 6, 3)],
        ),
        (
            "content behind a tab",
            "-\t````{note}\n\n\t```{d}\n\t```\n\t````\n",
            &[("directive.unknown", 3, 2)],
        ),
        (
            "a role in the content",
            "```{note}\nb\n\né {c}`d`\n```\n",
            &[("interpreted.unknown-role", 4, 3)],
        ),
        (
            "a role in the title",
            "~~~{admonition} é {c}`d`\nb\n~~~\n",
            &[("interpreted.unknown-role", 1, 19)],
        ),
        (
            "a role in an option",
            "```{code-block} c\n:caption: é {d}`e`\nb\n```\n",
            &[("interpreted.unknown-role", 2, 13)],
        ),
        (
            "a role in an option's folded value",
            "```{code-block} c\n---\ncaption: a\n  é {d}`e`\n---\nb\n```\n",
            &[("interpreted.unknown-role", 4, 5)],
        ),
        (
            "roles behind an escape of a code and of a tab",
            "```{code-block} c\n:caption: \"\\x41 {a}`b` \\t {a}`b`\"\nb\n```\n",
            &[
                ("interpreted.unknown-role", 2, 17),
                ("interpreted.unknown-role", 2, 27),
            ],
        ),
        (
            "a role behind a doubled quote",
            "```{code-block} c\n:caption: 'it''s {a}`b`'\nb\n```\n",
            &[("interpreted.unknown-role", 2, 18)],
        ),
        (
            "a role behind escaped quotes",
            "```{code-block} c\n:caption: \"a \\\"b\\\" {a}`b`\"\nb\n```\n",
            &[("interpreted.unknown-role", 2, 20)],
        ),
        (
            "roles behind an escaped line ending and a line that goes on",
            "```{code-block} c\n---\ncaption: \"a\\n{a}`b` \\\n  {a}`b`\"\n---\nb\n```\n",
            &[
                ("interpreted.unknown-role", 3, 14),
                ("interpreted.unknown-role", 4, 3),
            ],
        ),
        (
            "a filter, whose offset names no column behind an escape",
            "```{entity-table}\n:filter: \"\\x73tatus =\"\n```\n",
            &[("entity-table.invalid-filter", 2, 1)],
        ),
        (
            "a filter without an escape",
            "```{entity-table}\n:filter: \"status =\"\n```\n",
            &[("entity-table.invalid-filter", 2, 18)],
        ),
    ];

    for (name, text, expected) in cases {
        // When / Then
        assert_eq!(reported(text), expected, "{name}");
    }
}

#[test]
fn test_the_name_and_the_options_of_a_directive_are_recorded() {
    // Given
    let source = "> ```{note} a\n> :class: b\n> ```\n\n~~~ {note}\n---\n\"class\": b\nname: |\n  c\n---\n~~~\n";

    // When
    let (_, map) = parse_placed("a.md", source);

    // Then
    let place = |span: Span| {
        let (start, end) = (span.start, span.end);
        assert_eq!(start.line, end.line);
        (start.line, start.column, end.column)
    };
    let tokens: Vec<_> = map
        .syntax
        .tokens
        .iter()
        .map(|token| (token.kind, place(token.span)))
        .collect();
    let (directive, option) = (TokenKind::Directive, TokenKind::Option);
    assert_eq!(
        tokens,
        [
            (directive, (1, 6, 12)),
            (option, (2, 3, 10)),
            (directive, (5, 5, 11)),
            (option, (7, 1, 9)),
            (option, (8, 1, 6)),
        ]
    );
}
