//! Finding what a construct holds between its backquotes.
//!
//! A construct's own backquotes are its first and its last: none of what may
//! stand around them, a role or a reference suffix, holds one, while the text
//! between them may — escaped, or where it closes nothing.

/// The byte offsets of the first and last backquote of `construct`, when it
/// holds two.
pub(super) fn backquotes(construct: &str) -> Option<(usize, usize)> {
    let open = construct.find('`')?;
    let close = construct.rfind('`')?;
    (close > open).then_some((open, close))
}

/// What `construct`, as the scan matched it, holds between its backquotes:
/// nothing when it has none.
pub(super) fn backquoted_text(construct: &str) -> &str {
    backquotes(construct).map_or("", |(open, close)| &construct[open + 1..close])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_backquotes_needs_two() {
        // When / Then
        assert_eq!(backquotes("a`b`c"), Some((1, 3)));
        assert_eq!(backquotes("a`b"), None);
    }

    #[test]
    fn test_backquoted_text_keeps_the_backquotes_inside() {
        // When / Then
        assert_eq!(backquoted_text(":t:`a ` b`"), "a ` b");
        assert_eq!(backquoted_text("`a`:t:"), "a");
        assert_eq!(backquoted_text("a"), "");
    }
}
