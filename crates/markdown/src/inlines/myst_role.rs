//! Roles, `` {name}`content` `` (the plugin `myst_role`).

use super::backticks::{run_length, runs};
use super::state::{State, TokenKind};
use crate::options::Extension;

/// Reads the role that the `{` at `state.at` starts, and tells whether there is
/// one.
///
/// Its content ends at the first backticks as many as before it, even where
/// more follow, unlike that of code. No role is empty: in ``` {a}`` ``` the
/// backticks are the start of a content.
pub(super) fn read(state: &mut State) -> bool {
    if !state.syntax.has(Extension::Role) {
        return false;
    }
    let after = &state.rest()[1..];
    let name = after.bytes().take_while(|&byte| is_in_name(byte)).count();
    if name == 0 || !after[name..].starts_with('}') {
        return false;
    }
    let content = state.at + name + "{}".len();
    let marker = run_length(&state.source[content..]);
    let content = content + marker;
    // Without the second, the text behind each of many such would be searched.
    if marker == 0 || !runs(state).has_longer(marker, content) {
        return false;
    }
    let closing = &state.source[content - marker..content];
    let Some(length) = state.source[content..].find(closing) else {
        return false;
    };
    let end = content + length + marker;
    state.push(end - state.at, TokenKind::Role { name, marker });
    true
}

/// Whether `byte` may stand in the name of a role.
const fn is_in_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'+' | b':')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;
    use crate::inlines::parse_inline;
    use crate::inlines::test_support::{abc, outline, read as outline_of, text};

    #[test]
    fn test_read_needs_a_name_and_content() {
        // Given
        let cases = [
            ("a{b}`c`d", "a{role b c}d"),
            ("{py:a-B_1+}`c`", "{role py:a-B_1+ c}"),
            ("{a}`` b`c ``", "{role a  b`c }"),
            ("{a}`b``c`", "{role a b}{code c}"),
            ("{a}``b```", "{role a b}`"),
            ("{a}`\nb\\`", "{role a  b\\}"),
            ("{a}``", "{a}``"),
            ("{a}`` `", "{a}`` `"),
            ("{a}`", "{a}`"),
            ("{a}b", "{a}b"),
            ("{a}b `c`", "{a}b {code c}"),
            ("{a}", "{a}"),
            ("{}`b`", "{}{code b}"),
            ("{a b}`c`", "{a b}{code c}"),
            ("{é}`c`", "{é}{code c}"),
            ("{{a}`b`}", "{{role a b}}"),
            ("\\{a}`b`", "{\\{}a}{code b}"),
            ("[{a}`]`](/u)", "{link {role a ]}|/u}"),
            ("*{a}`*`*", "{em {role a *}}"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(outline_of(source), expected, "{source:?}");
        }
    }

    #[test]
    fn test_read_leaves_roles_to_myst() {
        // Given
        let source = text("{a}`b`");

        // When
        let inlines = parse_inline(&source, &abc(), &Options::commonmark(1));

        // Then
        assert_eq!(outline(&inlines), "{a}{code b}");
    }

    #[test]
    fn test_is_in_name_follows_the_pattern_of_the_plugin() {
        // Given / When
        let others: String = (0..=127)
            .filter(|&byte| is_in_name(byte) && !byte.is_ascii_alphanumeric())
            .map(char::from)
            .collect();

        // Then
        assert_eq!(others, "+-:_");
        assert!(is_in_name(b'a') && is_in_name(b'Z') && is_in_name(b'0'));
    }
}
