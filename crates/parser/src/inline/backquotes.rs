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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_backquotes_needs_two() {
        // When / Then
        assert_eq!(backquotes("a`b`c"), Some((1, 3)));
        assert_eq!(backquotes("a`b"), None);
    }
}
