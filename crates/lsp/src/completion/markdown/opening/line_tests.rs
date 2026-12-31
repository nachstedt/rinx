//! What a line opens at the cursor, and the line that finishes it.

use rinx_parser::{ParseCtx, load_parser_config, parse_prefix};

use super::*;

/// What is read at the `|` in the last line of `marked`, by name, what is
/// typed of it, and what a completion replaces.
fn read(marked: &str) -> Option<(&'static str, String, String)> {
    let (before, last) = marked.rsplit_once('\n').unwrap_or(("", marked));
    let longest_run = longest_backtick_run(marked);
    let cursor = last.chars().position(|c| c == '¦').expect("a cursor");
    let line = last.replacen('¦', "", 1);
    let extensions = r#"["colon_fence", "dollarmath", "substitution"]"#;
    let config = format!("[myst]\nenable_extensions = {extensions}\n");
    let config = load_parser_config(&config).expect("a valid configuration");
    let ctx = ParseCtx::default().with_parser_config(&config);
    let number = marked.matches('\n').count();
    let found = openings(&line, cursor, ('{', '}'), false, longest_run)
        .into_iter()
        .find(|opening| {
            let text = if number == 0 {
                opening.finished_line.clone()
            } else {
                format!("{before}\n{}", opening.finished_line)
            };
            opening.is_read_in(&parse_prefix("a.md", &text, &ctx), number)
        })?;
    let (name, typed, replace) = match found.opened {
        Opened::Directive(DirectiveContext::Fence(it)) => ("directive", it.typed, it.replace),
        Opened::Directive(DirectiveContext::Argument(it)) => ("file", it.typed, it.replace),
        Opened::Directive(other) => panic!("no context of a fence: {other:?}"),
        Opened::Target(it) => ("target", it.typed, it.replace),
        Opened::Destination(it) => ("link", it.typed, it.written),
        Opened::Substitution(it) => ("substitution", it.typed, it.replace),
        Opened::RoleName(it) => ("role", it.typed, it.replace),
        Opened::Language(replace) => ("language", String::new(), replace),
    };
    let replaced = line.chars().skip(replace.start).take(replace.len());
    Some((name, typed, replaced.collect()))
}

#[test]
fn test_openings_are_read_where_markdown_reads_them() {
    // Given
    let cases = [
        ("```{no¦", ("directive", "no", "no")),
        ("```{¦}", ("directive", "", "}")),
        ("> - :::{no¦te} x", ("directive", "no", "note")),
        ("````{note}\n```{¦", ("directive", "", "")),
        ("```{image} im¦g.png", ("file", "im", "img.png")),
        ("a {re¦", ("role", "re", "re")),
        ("a {re¦}", ("role", "re", "re}")),
        ("a {re¦f}`x`", ("role", "re", "ref")),
        ("- {¦} b", ("role", "", "}")),
        ("a {ref}`na¦", ("target", "na", "na")),
        ("é {ref}`na¦me` b", ("target", "na", "name")),
        ("> {ref}`T <na¦", ("target", "na", "na")),
        ("{ref}``na¦", ("target", "na", "na")),
        ("```{note}\n{ref}`na¦", ("target", "na", "na")),
        ("[a](pa¦", ("link", "pa", "pa")),
        ("[a](pa¦ge.md) b", ("link", "pa", "page.md")),
        ("[](<a b¦", ("link", "a b", "a b")),
        ("![](im¦", ("link", "im", "im")),
        ("a <proj¦", ("link", "proj", "proj")),
        ("a <project:x¦y> b", ("link", "project:x", "project:xy")),
        ("[a]: pa¦", ("link", "pa", "pa")),
        ("a {{ na¦", ("substitution", "na", "na")),
        ("{{¦}}", ("substitution", "", "")),
        ("```py¦", ("language", "", "py")),
        ("- ~~~ ¦", ("language", "", "")),
    ];

    for (marked, (name, typed, replaced)) in cases {
        // When / Then
        let expected = (name, typed.to_string(), replaced.to_string());
        assert_eq!(read(marked), Some(expected), "{marked:?}");
    }
}

#[test]
fn test_nothing_is_read_in_code_math_comments_or_prose() {
    // Given
    let cases = [
        "```python\n{ref}`na¦",
        "```python\n[a](¦",
        "```python\n```{¦",
        "`a {re¦` b",
        "`` {ref}`na¦ ``",
        "`[a](b¦)`",
        "    {ref}`na¦",
        "$a {re¦$",
        "% {ref}`na¦",
        "% [a](¦",
        "a \\{re¦",
        "a {ref}`b` c¦",
        "a [b](c) d¦",
        "a {ref} `b¦",
        "a < b¦",
        "[a](https://e.org) (¦",
        "(label¦)=",
        "```\nx\n```¦",
        "::: py¦",
        "text {#na¦",
        "text {.na me¦",
        "[^a]: b¦",
        ":ref:`na¦",
        ".. no¦",
    ];

    for marked in cases {
        // When / Then
        assert_eq!(read(marked), None, "{marked:?}");
    }
}

/// The first opening of `line` with the cursor at its `¦`.
fn first(marked: &str, is_closed: bool) -> Opened {
    let cursor = marked.chars().position(|c| c == '¦').expect("a cursor");
    let line = marked.replacen('¦', "", 1);
    let mut found = openings(&line, cursor, ('{', '}'), is_closed, 3).into_iter();
    found.next().expect("an opening").opened
}

/// How long the openings at the end of `line` take at best, `often` times.
fn shortest(line: &str, often: usize) -> std::time::Duration {
    let cursor = line.chars().count();
    let times = (0..often).map(|_| {
        let start = std::time::Instant::now();
        let _ = openings(line, cursor, ('{', '}'), false, 3);
        start.elapsed()
    });
    times.min().unwrap_or_default()
}

#[test]
fn test_a_long_line_takes_time_linear_in_its_length() {
    // Given
    for part in ["{a}`b", "{a}``b` ", "[a](", "`", "{", "{{ a", "<", "```{a"] {
        let short = part.repeat(2_000);
        let long = part.repeat(16_000);
        let mut times = [std::time::Duration::MAX; 2];

        // When — more rounds while a load may be to blame
        for round in 0..50 {
            if round >= 2 && times[1] < times[0] * 24 {
                break;
            }
            times[0] = times[0].min(shortest(&short, 8));
            times[1] = times[1].min(shortest(&long, 1));
        }

        // Then
        assert!(times[1] < times[0] * 24, "{part}: {times:?}");
    }
}

#[test]
fn test_the_longest_run_of_backticks_is_found_wherever_it_stands() {
    // When / Then
    assert_eq!(longest_backtick_run("a"), 0);
    assert_eq!(longest_backtick_run("`a` é``\n`"), 2);
    assert_eq!(longest_backtick_run("a\n```"), 3);
}

#[test]
fn test_a_finished_line_keeps_the_backticks_of_what_is_replaced() {
    // Given
    let cases = [
        ("`a {re¦` b", "`a {ref}````x```` ` b"),
        ("a {re¦}``b` c", "a {ref}``x`` b` c"),
        ("``a {ref}`i¦n`` b` c", "``a {ref}`xxx``xx` c"),
        ("``a {ref}`i¦`` b", "``a {ref}`x` `` b"),
        ("`[a](b¦c` d", "`[a](xx`rinx-probe) d"),
        ("`{{ a¦ | b }}` c", "`{{ x}} | b }}` c"),
        ("```{no¦}```", "```{note}"),
        ("```{no¦}T` ", "```{note} T"),
        ("```{no¦te} T```", "```{note} T```"),
        ("````{image} i¦m```", "````{image} i m"),
        ("```py¦``` a", "```python ``` a"),
        ("~~~py¦~~~", "~~~python"),
    ];

    for (marked, finished) in cases {
        // When
        let cursor = marked.chars().position(|c| c == '¦').expect("a cursor");
        let line = marked.replacen('¦', "", 1);
        let found = openings(&line, cursor, ('{', '}'), false, 3);

        // Then
        assert_eq!(found[0].finished_line, finished, "{marked}");
    }
}

#[test]
fn test_a_line_loses_what_an_editor_closed_and_nothing_else() {
    // Given
    let cases = [
        ("> ```{no¦}`", Some("> ```{note}")),
        ("```{¦```", Some("```{note}")),
        (":::{no¦}::: ", Some(":::{note}")),
        ("```{no¦}", None),
        ("```{no¦} ", None),
        ("```{no¦} a`", None),
        ("a {no¦}`", None),
    ];

    for (marked, expected) in cases {
        // When
        let cursor = marked.chars().position(|c| c == '¦').expect("a cursor");
        let line = line_without_closers(&marked.replacen('¦', "", 1), cursor);

        // Then
        assert_eq!(line.as_deref(), expected, "{marked}");
    }
}

#[test]
fn test_a_directive_name_says_what_is_still_to_be_written() {
    // Given
    let cases = [
        ("```{no¦", false, FenceRest::Nothing, ""),
        ("```{¦}", false, FenceRest::Nothing, ""),
        ("```{no¦", true, FenceRest::Argument, ""),
        ("```{¦}", true, FenceRest::Closed, ""),
        ("  > ```{no¦}", false, FenceRest::Nothing, "> "),
        ("```{no¦}", true, FenceRest::Closed, ""),
        ("1. ```{no¦} a", false, FenceRest::Closed, "   "),
        ("```{no¦ a", false, FenceRest::Argument, ""),
    ];

    for (marked, is_closed, rest, margin) in cases {
        // When
        let opened = first(marked, is_closed);

        // Then
        let Opened::Directive(DirectiveContext::Fence(name)) = opened else {
            panic!("{marked}: {opened:?}");
        };
        assert_eq!(
            (name.rest, name.margin.as_str()),
            (rest, margin),
            "{marked}"
        );
    }
}

#[test]
fn test_a_substitution_says_how_it_is_to_be_closed() {
    // Given
    let cases = [
        ("{{¦", "}}", false),
        ("{{ a¦", "}}", true),
        ("{{ a¦ }}", "", true),
        ("{{ a¦ | upper }}", "", true),
    ];

    for (marked, closing, is_spaced) in cases {
        // When
        let opened = first(marked, false);

        // Then
        let Opened::Substitution(context) = opened else {
            panic!("{marked}: {opened:?}");
        };
        assert_eq!(context.closing, closing, "{marked}");
        assert_eq!(context.is_spaced, is_spaced, "{marked}");
    }
}
