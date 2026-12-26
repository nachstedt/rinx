//! The environment that every template of rinx starts from. Expressions in
//! Markdown have one of their own, whose `format` also charges for its work.

use minijinja::value::{Rest, ValueOrKwargs};
use minijinja::{Environment, State, Value};

use crate::format_keys::format_filter;

/// `MiniJinja`'s environment, with a filter `format` that refuses the keys on
/// which its own panics. It sets no limits to the work of a template.
///
/// Every template is rendered in one of these, whether it is a source, a page
/// template, a diagram or an entity, so that what `MiniJinja` lacks is made up
/// for in one place.
#[must_use]
pub fn template_environment<'source>() -> Environment<'source> {
    let mut environment = Environment::new();
    environment.add_filter(
        "format",
        |state: &mut State, text: Value, arguments: Rest<ValueOrKwargs>| {
            format_filter(state, &text, arguments)
        },
    );
    environment
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_the_environment_formats_all_but_a_key_that_is_not_ascii() {
        // Given
        let environment = template_environment();
        let render = |text: &str| environment.render_str(text, ());

        // When / Then
        assert_eq!(render("{{ 'é %(a)s'|format(a='ü') }}").unwrap(), "é ü");
        assert!(render("{{ 'é %(é)s'|format(a='ü') }}").is_err());
        assert!(render("{{ 1|format(1) }}").is_err());
    }
}
