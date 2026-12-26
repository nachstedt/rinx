//! `{{ name }}` within a text (`substitution_inline` of the plugin
//! `substitution`).

use super::state::{State, TokenKind};

/// Reads the substitution that starts at `state.at`, and tells whether there
/// is any. It ends at the next closing delimiter, whatever stands before that.
///
/// With delimiters at which markdown-it does not stop anyway, such as `|`, it
/// finds only those behind other markup. Here they are found anywhere.
pub(super) fn read(state: &mut State) -> bool {
    // Asked at every token, so what is cheap comes first.
    if !state.rest().starts_with(state.substitution.open) {
        return false;
    }
    let [open, close] = state.substitution.doubled();
    let Some(behind) = state.rest().strip_prefix(&*open) else {
        return false;
    };
    // Where none is found, there is none for any that starts later.
    if state.no_substitution_ends {
        return false;
    }
    let Some(length) = behind.find(&*close) else {
        state.no_substitution_ends = true;
        return false;
    };
    let delimiters = [open.len(), close.len()];
    let whole = open.len() + length + close.len();
    state.push(whole, TokenKind::Substitution(delimiters));
    true
}

#[cfg(test)]
mod tests {
    use crate::Syntax;
    use crate::inlines::parse_inline;
    use crate::inlines::test_support::{abc, outline, read_with, text};
    use crate::options::{Feature, Options, SubstitutionDelimiters};

    const SUBSTITUTIONS: Syntax = Syntax::MYST.with(Feature::SubstitutionInline);

    #[test]
    fn test_read_takes_all_up_to_the_next_two_braces() {
        // Given
        let cases = [
            ("a {{ b }} c", "a {subst b} c"),
            ("{{a}}{{b}}", "{subst a}{subst b}"),
            ("{{ a\n  b }}", "{subst a\n  b}"),
            ("{{a}b}}", "{subst a}b}"),
            ("{{a}}}", "{subst a}}"),
            ("{{{a}}}", "{subst {a}}"),
            ("{{}}", "{subst }"),
            ("*{{ *a* }}*", "{em {subst *a*}}"),
            ("[{{a]}}](/u)", "{link {subst a]}|/u}"),
            ("`{{a}}` \\{{b}}", "{code {{a}}} {\\{}{b}}"),
            ("{{a} {{b", "{{a} {{b"),
            ("{a}`b` {{", "{role a b} {{"),
        ];

        for (source, expected) in cases {
            // When / Then
            assert_eq!(read_with(source, SUBSTITUTIONS), expected, "{source}");
        }
    }

    #[test]
    fn test_read_goes_by_the_delimiters_set() {
        // Given
        let options = |open, close| Options {
            syntax: SUBSTITUTIONS,
            substitution: SubstitutionDelimiters { open, close },
            ..Options::myst(20)
        };
        let cases = [
            ('|', '|', "a|b||c||d {{e}}", "a|b{subst c}d {{e}}"),
            ('«', '»', "a«b««c»»d", "a«b{subst c}d"),
            ('[', ']', "[[a]] [a]", "{subst a} {link a|/a Shortcut}"),
        ];

        for (open, close, source, expected) in cases {
            // When
            let inlines = parse_inline(&text(source), &abc(), &options(open, close));

            // Then
            assert_eq!(outline(&inlines), expected);
        }
    }
}
