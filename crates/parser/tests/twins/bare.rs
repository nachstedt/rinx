//! Writing the directives of a text without braces, as `fence_as_directive` allows.

use std::collections::BTreeSet;

use crate::colons::marker_of;

/// `text`, Markdown, whose directives have no braces around their names, and these
/// names. `{eval-rst}` keeps its braces, without which it is none, and code is
/// copied as it is.
pub(crate) fn with_bare_names(text: &str) -> (String, BTreeSet<String>) {
    let mut names = BTreeSet::new();
    let mut written = String::new();
    // The markers of the open fences, and whether each holds code.
    let mut open: Vec<(&str, bool)> = Vec::new();
    for line in text.split_inclusive('\n') {
        let fence = line.trim_start_matches([' ', '>', '-', '*', '\t']);
        let marker = marker_of(fence);
        let info = &fence[marker.len()..];
        let is_end = |open: &(&str, bool)| marker.starts_with(open.0) && info.trim().is_empty();
        if open.last().is_some_and(is_end) {
            open.pop();
        } else if !marker.is_empty() && !open.last().is_some_and(|open| open.1) {
            let name = info.strip_prefix('{').and_then(|rest| rest.split_once('}'));
            open.push((
                marker,
                name.is_none_or(|(name, _)| name.starts_with("code")),
            ));
            if let Some((name, rest)) = name.filter(|(name, _)| *name != "eval-rst") {
                names.insert(name.to_string());
                written.extend([&line[..line.len() - info.len()], name, rest]);
                continue;
            }
        }
        written.push_str(line);
    }
    (written, names)
}

#[test]
fn test_with_bare_names_changes_the_fences_of_directives() {
    // Given
    let text =
        "~~~{a} b\n> ```{c:d}\n> ```\n```python\n~~~{x}\n```\n~~~\n`{e}`f`\n```{eval-rst}\n:{g}\n";

    // When
    let (written, names) = with_bare_names(text);

    // Then
    assert_eq!(
        written,
        "~~~a b\n> ```c:d\n> ```\n```python\n~~~{x}\n```\n~~~\n`{e}`f`\n```{eval-rst}\n:{g}\n"
    );
    assert_eq!(names, BTreeSet::from(["a", "c:d"].map(String::from)));
}
