//! The field marker `:name:`, which a document's leading metadata and the
//! question of what may be a definition-list term both read.

/// Splits `line` into the name and value of the field its marker opens, or
/// `None` when it opens none — docutils' `field_marker` pattern:
///
/// ```text
/// :(?![: ])([^:\\]|\\.|:(?!([ `]|$)))*(?<! ):( +|$)
/// ```
///
/// So the marker ends at the first unescaped colon followed by a space or the
/// end of the line, and one followed by a backquote belongs to a role: the
/// line `` :func:`spawn` `` is text. Both parts are as written, the value with
/// the blanks after the marker.
pub(crate) fn split_field_marker(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_end().strip_prefix(':')?;
    if rest.starts_with([':', ' ']) {
        return None;
    }
    let mut chars = rest.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next()?;
            }
            ':' => {
                let (name, value) = (&rest[..at], &rest[at + 1..]);
                if value.is_empty() || value.starts_with(' ') {
                    return (!name.is_empty() && !name.ends_with(' ')).then_some((name, value));
                }
                if value.starts_with('`') {
                    return None;
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_field_marker_reads_name_and_value() {
        // Given / When / Then
        assert_eq!(split_field_marker(":name: value"), Some(("name", " value")));
        assert_eq!(split_field_marker(":orphan:"), Some(("orphan", "")));
        assert_eq!(split_field_marker(":a name:  b "), Some(("a name", "  b")));
    }

    #[test]
    fn test_split_field_marker_passes_over_colons_inside_the_name() {
        // Given — a colon not followed by a blank, and an escaped one
        // When / Then
        assert_eq!(split_field_marker(":a:b: c"), Some(("a:b", " c")));
        assert_eq!(split_field_marker(r":a\: b: c"), Some((r"a\: b", " c")));
    }

    #[test]
    fn test_split_field_marker_rejects_a_role() {
        // Given / When / Then — also where text and a colon follow the role
        assert_eq!(split_field_marker(":func:`spawn`"), None);
        assert_eq!(split_field_marker(":c:func:`spawn`: text"), None);
    }

    #[test]
    fn test_split_field_marker_rejects_a_malformed_name() {
        // Given — no name, a name starting or ending with a space, and a
        // marker never closed
        // When / Then
        for line in [
            "::", ":", ": a: b", ":a : b", ":a", r":a\: b", r":a\", "a: b",
        ] {
            assert_eq!(split_field_marker(line), None, "for {line:?}");
        }
    }
}
