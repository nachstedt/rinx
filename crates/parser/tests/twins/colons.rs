//! Writing the fences of a text with colons.

/// More colons than any fence of a sample has characters. Each fence gets one
/// fewer than the one it stands in.
const COLONS: usize = 30;

/// An open fence.
struct Open<'a> {
    /// What it is made of, the shortest line that closes it.
    marker: &'a str,
    /// How many colons stand for it, unless it is copied as it is.
    colons: Option<usize>,
    /// Whether what it holds is code, which is copied as it is.
    holds_code: bool,
}

/// `text`, Markdown, with colons for the fences of its directives. Code keeps
/// its backquotes, and so does `{eval-rst}`, which only those have.
pub(crate) fn with_colons(text: &str) -> String {
    let mut open: Vec<Open<'_>> = Vec::new();
    let mut written = String::new();
    for line in text.split_inclusive('\n') {
        let fence = line.trim_start_matches([' ', '>', '-', '*', '\t']);
        let before = &line[..line.len() - fence.len()];
        let is_code = open.last().is_some_and(|open| open.holds_code);
        let marker = marker_of(fence);
        let rest = &fence[marker.len()..];
        let closes = |open: &Open<'_>| marker.starts_with(open.marker) && rest.trim().is_empty();
        let colons = if open.last().is_some_and(closes) {
            open.pop().and_then(|open| open.colons)
        } else if marker.is_empty() || is_code {
            None
        } else {
            let is_directive = rest.starts_with('{') && !rest.starts_with("{eval-rst}");
            let colons = is_directive.then(|| COLONS - open.len());
            open.push(Open {
                marker,
                colons,
                holds_code: !is_directive || rest.starts_with("{code"),
            });
            colons
        };
        match colons {
            Some(count) => written.extend([before, &":".repeat(count), rest]),
            None => written.push_str(line),
        }
    }
    written
}

/// The backquotes or tildes `line` starts with, if they are enough for a fence.
pub(crate) fn marker_of(line: &str) -> &str {
    let of = |character| &line[..line.len() - line.trim_start_matches(character).len()];
    let marker = if line.starts_with('~') {
        of('~')
    } else {
        of('`')
    };
    if marker.len() < 3 { "" } else { marker }
}

#[test]
fn test_with_colons_changes_the_fences_of_directives() {
    // Given
    let text =
        "~~~{a} b\n:c: d\n> ```{e}\n> ```\n```python\n~~~\n```\n~~~~\n`x`\n```{eval-rst}\n```\n";
    let (outer, inner) = (":".repeat(COLONS), ":".repeat(COLONS - 1));

    // When / Then
    assert_eq!(
        with_colons(text),
        format!(
            "{outer}{{a}} b\n:c: d\n> {inner}{{e}}\n> {inner}\n```python\n~~~\n```\n{outer}\n`x`\n\
             ```{{eval-rst}}\n```\n"
        )
    );
}

#[test]
fn test_marker_of_needs_three() {
    assert_eq!(marker_of("~~~~`"), "~~~~");
    assert_eq!(marker_of("```a"), "```");
    assert_eq!((marker_of("``a"), marker_of("a")), ("", ""));
}
