//! The environment that every template of rinx starts from. Expressions in
//! Markdown have one of their own, whose `format` also charges for its work.

use minijinja::value::{Rest, ValueOrKwargs};
use minijinja::{Environment, Error, ErrorKind, State, Value, escape_formatter};

use crate::format_keys::format_filter;
use crate::limits::{charge_contents, charge_for_written_values};

/// How much one rendering may take, in `MiniJinja`'s unit: an instruction, or
/// 64 bytes of what it makes.
///
/// A diagram that compares each of 1,000 entities with all others takes
/// 10,000,000. All of it is spent within two seconds in a release build, or on
/// 1 GB. The source of a document gets less, see `render`.
const FUEL: u64 = 16_000_000;

/// How deep macros, recursive loops and blocks may call each other, in
/// `MiniJinja`'s unit. Its own 500 needs more than a thread's stack in a debug
/// build.
const MAX_RECURSION: usize = 300;

/// What an author reads of a template that ran out of [`FUEL`].
pub(crate) const OUT_OF_FUEL: &str = "it takes too much work or memory";

/// `MiniJinja`'s environment, with limits to the work of a template, and with a
/// filter `format` that refuses the keys on which its own panics.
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
    environment.set_fuel(Some(FUEL));
    environment.set_recursion_limit(MAX_RECURSION);
    charge_for_written_values(&mut environment);
    environment.set_formatter(|output, state, value| {
        charge_contents(state, value)?;
        escape_formatter(output, state, value)
    });
    environment
}

/// What `error` says, where `MiniJinja`'s own text names its fuel, which no
/// author of a template knows of.
#[must_use]
pub fn describe_error(error: &Error) -> String {
    if error.kind() != ErrorKind::OutOfFuel {
        return error.to_string();
    }
    match (error.name(), error.line()) {
        (Some(name), Some(line)) => format!("{OUT_OF_FUEL} (in {name}:{line})"),
        _ => OUT_OF_FUEL.to_string(),
    }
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

    #[test]
    fn test_a_template_that_takes_too_much_is_stopped() {
        for source in [
            "{% for a in range(9999) %}{% for b in range(9999) %}{% endfor %}{% endfor %}",
            "{{ '%9999999999999999s'|format(1) }}",
            "{{ '%9223372036854775808s'|format(1) }}",
            "{{ [[0] * 10 ** 5] * 10 ** 5 }}",
            "{{ ([[0] * 10 ** 5] * 10 ** 5)|string }}",
            "{% macro m() %}{{ m() }}{% endmacro %}{{ m() }}",
        ] {
            // Given
            let environment = template_environment();

            // When
            let result = environment.render_str(source, ());

            // Then
            assert!(result.is_err(), "{source}");
        }
    }

    #[test]
    fn test_a_large_table_stays_within_the_limits() {
        // Given
        let environment = template_environment();
        let source = "{% for row in range(10000) %}{% for column in range(10) %}\
                      <td>{{ row }}</td>{% endfor %}{% endfor %}";

        // When
        let result = environment.render_str(source, ());

        // Then
        assert!(result.is_ok_and(|text| text.len() > 1_000_000));
    }

    #[test]
    fn test_describe_error_does_not_speak_of_fuel() {
        // Given
        let environment = template_environment();
        let describe = |source: &str| {
            let error = environment.render_named_str("t.html", source, ());
            describe_error(&error.expect_err("fails"))
        };

        // When / Then
        assert_eq!(
            describe("\n{{ '%9999999999999999s'|format(1) }}"),
            "it takes too much work or memory (in t.html:2)"
        );
        assert_eq!(
            describe_error(&ErrorKind::OutOfFuel.into()),
            "it takes too much work or memory"
        );
        assert!(describe("{{ 1|nothing }}").contains("unknown filter"));
    }
}
