//! What an expression that anyone may write can take: a few characters must not
//! stop an editor or fill the memory.
//!
//! `MiniJinja`'s fuel pays for instructions, texts and the items that a filter
//! goes through. It does not see a value that stands in a list many times, as
//! `[text] * 10 ** 8` does: `~` writes out all of it before it pays. An expression
//! has two ways to such a list. `*` is refused for lists here, and what `map`,
//! `batch` and `slice` make is charged as if nothing in it were shared. `format`
//! may write a value many times too, and pays for all of them first.

use std::borrow::Cow;
use std::collections::BTreeSet;

use minijinja::value::{Rest, ValueKind, ValueOrKwargs};
use minijinja::{Environment, Error, ErrorKind, State, UndefinedBehavior, Value, filters};
use minijinja_contrib::pycompat;

use crate::format_keys::{check_format_method, format_filter};
use crate::limits::{BYTES_PER_FUEL, charge_contents};

/// The most bytes that a value may have on the way to the page.
pub(crate) const MAX_BYTES: usize = 4 * 1024 * 1024;

/// The most characters of an expression. Each may stand for a level of the
/// syntax tree, which is walked by recursion.
pub(crate) const MAX_CHARACTERS: usize = 1_000;

/// The fuel for [`MAX_BYTES`].
const FUEL: u64 = MAX_BYTES as u64 / BYTES_PER_FUEL;

/// The filter that gives back a value that can be multiplied.
const FACTOR: &str = "rinx_factor";

/// An environment with Python's methods, in which nothing that is undefined can
/// be used, and which stops an expression that takes too much.
pub(crate) fn expression_environment() -> Environment<'static> {
    let mut environment = Environment::new();
    environment.set_undefined_behavior(UndefinedBehavior::Strict);
    environment.set_fuel(Some(FUEL));
    minijinja_contrib::add_to_environment(&mut environment);
    // It would put the state of `MiniJinja` on the page.
    environment.remove_global("debug");
    environment.set_unknown_method_callback(|state, value, method, arguments| {
        if let ("format", Some(text)) = (method, value.as_str()) {
            check_format_method(text)?;
            charge_fields(state, text.matches('{').count(), arguments)?;
            state.consume_fuel(widths_in(text) / BYTES_PER_FUEL)?;
        }
        pycompat::unknown_method_callback(state, value, method, arguments)
    });
    environment.add_filter(FACTOR, factor);
    environment.add_filter(
        "map",
        |state: &mut State, value: Value, arguments: Rest<ValueOrKwargs>| {
            let made = filters::map(state, value, arguments)?;
            charged(state, made.into())
        },
    );
    environment.add_filter(
        "batch",
        |state: &State, value: Value, count: usize, fill: Option<Value>| {
            charged(state, filters::batch(state, value, count, fill)?)
        },
    );
    environment.add_filter(
        "slice",
        |state: &State, value: Value, count: usize, fill: Option<Value>| {
            charged(state, filters::slice(state, value, count, fill)?)
        },
    );
    environment.add_filter(
        "format",
        |state: &mut State, text: Value, arguments: Rest<ValueOrKwargs>| {
            let fields = text.as_str().map_or(0, |text| text.matches('%').count());
            let values = arguments.0.clone().into_iter().map(Value::from);
            charge_fields(state, fields, &values.collect::<Vec<_>>())?;
            format_filter(state, &text, arguments)
        },
    );
    environment
}

/// Lets `state` pay for `fields` of a text, each of which may be filled with
/// all of `arguments`.
fn charge_fields(state: &State, fields: usize, arguments: &[Value]) -> Result<(), Error> {
    let left = || state.fuel_levels().map_or(0, |(_, left)| left);
    let before = left();
    for argument in arguments {
        charge_contents(state, argument)?;
    }
    let once = before - left();
    state.consume_fuel(once.saturating_mul(fields as u64))
}

/// The sum of the widths and precisions in `text`, such as `{:>20}`.
fn widths_in(text: &str) -> u64 {
    let specifications = text.split('{').skip(1).filter_map(|field| {
        let (field, _) = field.split_once('}').unwrap_or((field, ""));
        Some(field.split_once(':')?.1)
    });
    specifications
        .flat_map(|it| it.split(|character: char| !character.is_ascii_digit()))
        .filter(|digits| !digits.is_empty())
        .map(|digits| digits.parse().unwrap_or(u64::MAX))
        .fold(0, u64::saturating_add)
}

/// `value`, once `state` has paid for all that it holds.
fn charged(state: &State, value: Value) -> Result<Value, Error> {
    charge_contents(state, &value).map(|()| value)
}

/// `value`, unless it is a list.
fn factor(value: Value) -> Result<Value, Error> {
    if matches!(value.kind(), ValueKind::Seq | ValueKind::Iterable) {
        let message = "rinx does not repeat a list";
        return Err(Error::new(ErrorKind::InvalidOperation, message));
    }
    Ok(value)
}

/// `expression`, with both sides of each `*` handed to [`FACTOR`].
pub(crate) fn with_factors(expression: &str) -> Cow<'_, str> {
    let tokens = tokens_of(expression);
    let mut ends = BTreeSet::new();
    for (index, token) in tokens.iter().enumerate() {
        if token.text != "*" {
            continue;
        }
        let left = index.checked_sub(1);
        let right = end_of_factor(&tokens, index + 1);
        ends.extend([left, right].into_iter().flatten());
    }
    if ends.is_empty() {
        return expression.into();
    }
    let mut written = String::new();
    let mut from = 0;
    for index in ends {
        let end = tokens[index].start + tokens[index].text.len();
        written.push_str(&expression[from..end]);
        written.push('|');
        written.push_str(FACTOR);
        from = end;
    }
    written.push_str(&expression[from..]);
    written.into()
}

/// The last token of the factor that starts at `index`: a value with the
/// attributes, indices, arguments and filters behind it.
fn end_of_factor(tokens: &[Token], index: usize) -> Option<usize> {
    let text_at = |index: usize| tokens.get(index).map(|token| token.text);
    let mut index = index;
    while matches!(text_at(index), Some("-" | "+")) {
        index += 1;
    }
    let mut end = end_of_group(tokens, index)?;
    loop {
        end = match text_at(end + 1) {
            Some("(" | "[") => end_of_group(tokens, end + 1)?,
            Some("." | "|") if end + 2 < tokens.len() => end + 2,
            _ => return Some(end),
        };
    }
}

/// The token at `index`, or the one that closes it if it is a bracket.
fn end_of_group(tokens: &[Token], index: usize) -> Option<usize> {
    let mut open = 0_usize;
    for (index, token) in tokens.iter().enumerate().skip(index) {
        match token.text {
            "(" | "[" | "{" => open += 1,
            ")" | "]" | "}" => open = open.checked_sub(1)?,
            _ => {}
        }
        if open == 0 {
            return Some(index);
        }
    }
    None
}

/// A piece of an expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Token<'a> {
    text: &'a str,
    /// The byte it starts at.
    start: usize,
}

/// The names, numbers, texts and signs in `expression`.
fn tokens_of(expression: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut start = 0;
    while let Some(first) = expression[start..].chars().next() {
        let length = length_of_token(first, &expression[start..]);
        if !first.is_whitespace() {
            let text = &expression[start..start + length];
            tokens.push(Token { text, start });
        }
        start += length;
    }
    tokens
}

/// The bytes of the token that `rest` begins with, whose first character is
/// `first`.
fn length_of_token(first: char, rest: &str) -> usize {
    let is_of_name = |character: char| character.is_alphanumeric() || character == '_';
    match first {
        '"' | '\'' => {
            let mut characters = rest.char_indices().skip(1);
            while let Some((index, character)) = characters.next() {
                if character == '\\' {
                    characters.next();
                } else if character == first {
                    return index + 1;
                }
            }
            rest.len()
        }
        '*' if rest.starts_with("**") => 2,
        _ if is_of_name(first) => {
            let length = rest.find(|it| !is_of_name(it)).unwrap_or(rest.len());
            let has_exponent = first.is_ascii_digit() && rest[..length].ends_with(['e', 'E']);
            let exponent = rest[length..].strip_prefix(['-', '+']);
            let exponent = exponent.filter(|_| has_exponent).unwrap_or_default();
            let digits = exponent.find(|it: char| !it.is_ascii_digit());
            match digits.unwrap_or(exponent.len()) {
                0 => length,
                digits => length + 1 + digits,
            }
        }
        _ => first.len_utf8(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value of `expression`, as text, or why it has none.
    fn evaluate(expression: &str) -> Result<String, String> {
        let environment = expression_environment();
        let expression = with_factors(expression);
        let compiled = environment.compile_expression(&expression);
        let value = compiled.and_then(|it| it.eval(Value::UNDEFINED));
        value
            .map(|value| value.to_string())
            .map_err(|error| error.to_string())
    }

    #[test]
    fn test_filters_and_methods_do_what_they_do_in_python() {
        for (expression, expected) in [
            ("'a'|upper", "A"),
            ("['a', 'b']|map('upper')|list", "['A', 'B']"),
            ("[{'a': 1}]|map(attribute='a')|join", "1"),
            ("[1, 2, 3]|batch(2, 0)|list", "[[1, 2], [3, 0]]"),
            ("[1, 2, 3]|slice(2)|list", "[[1, 2], [3]]"),
            ("'{}/{:>4}'.format('a', 'b')", "a/   b"),
            ("'a-b'.replace('-', '+').upper()", "A+B"),
            ("'aba'.count('')", "4"),
            ("'é b'.find('b')", "2"),
            ("'AB-C'.isupper()", "True"),
            ("'abcdef'|truncate(length=3, end='', leeway=0)", "abc"),
            ("-2 * 3 ** 2 * 2.5e-1", "-4.5"),
            ("'-' * 3 ~ 2 * [4][0]", "---8"),
        ] {
            // Given / When / Then
            let found = evaluate(expression);
            assert_eq!(found.as_deref(), Ok(expected), "{expression}");
        }
        assert!(evaluate("'a'|nope").is_err_and(|it| it.contains("nope")));
        assert!(evaluate("'a'.nope()").is_err());
        assert!(evaluate("debug()").is_err());
    }

    #[test]
    fn test_a_key_to_format_that_is_not_ascii_is_refused() {
        for expression in [
            "'Ubbbbb{gt[é'.format('a')",
            "'{a[é]}'.format(a={'é': 1})",
            "'%(é)s'|format(a=1)",
            "['%(é)s']|map('format', 1)|list",
        ] {
            // Given / When
            let found = evaluate(expression);

            // Then
            let message = found.expect_err(expression);
            assert!(message.contains("the key 'é"), "{expression}: {message}");
        }
        for (expression, expected) in [
            ("'é {a[k]:é>3} [é]'.format(a={'k': 'u'})", "é ééu [é]"),
            ("'é %(k)s (é)'|format(k='ü')", "é ü (é)"),
        ] {
            // Given / When / Then
            assert_eq!(
                evaluate(expression).as_deref(),
                Ok(expected),
                "{expression}"
            );
        }
    }

    #[test]
    fn test_what_takes_too_much_is_refused() {
        for expression in [
            "('a' * 9999999)|replace('a', 'bbb')",
            "('a' * 99999).replace('', 'b' * 9999)",
            "('a' * 99999)|join('a' * 9999)",
            "('a' * 9999).join('a' * 99999)",
            "'a'|indent(10 ** 12)",
            "('a\n' * 99999)|indent(9999)",
            "[1]|batch(10 ** 12, 0)",
            "[1]|slice(10 ** 12)",
            "'%999999999d'|format(1)",
            "'{:>999999999}'.format(1)",
            "('{0}' * 9999).format('a' * 99999)",
            "('%(a)s' * 9999)|format(a='a' * 99999)",
            "range(99999)|map('replace', 1, 'a' * 9999)|list",
            "range(99999)|map(attribute='a', default='a' * 9999) ~ ''",
            "range(3999)|map(attribute='a', default='a' * 9999)|list|length",
            "[1]|batch(99999, 'a' * 9999) ~ ''",
            "[1]|batch(99999, 'a' * 9999)|string",
            "[1]|slice(9999, 'a' * 9999)|string",
        ] {
            // Given / When
            let found = evaluate(expression);

            // Then
            let found = found.map(|text| text.len());
            assert!(
                found.as_ref().is_err_and(|it| it.contains("fuel")),
                "{expression}: {found:?}"
            );
        }
    }

    #[test]
    fn test_a_list_is_not_repeated() {
        for expression in [
            "[1] * 3",
            "3 * [1]",
            "3 * -1 * [1]",
            "('a' ~ [0] * 10 ** 8)",
            "[[1] * 9999] * 9999",
            "1 in [2] * 10 ** 15",
            "2 * ('a,b').split(',')",
            "2 * {'a': [1]}.a",
            "2 * 'ab'|list",
            "(1, 2) * 3",
            "range(3) * 3",
        ] {
            // Given / When
            let found = evaluate(expression);

            // Then
            let message = found.expect_err(expression);
            assert!(message.contains("repeat a list"), "{expression}: {message}");
        }
    }

    #[test]
    fn test_factors_are_what_stands_around_a_star() {
        for (expression, expected) in [
            ("a", "a"),
            ("a ** b", "a ** b"),
            ("'a * b'", "'a * b'"),
            ("a * b", "a# * b#"),
            ("a*b*c", "a#*b#*c#"),
            (
                "(a + b) * -c.d[1](2)|e(3) + 4",
                "(a + b)# * -c.d[1](2)|e(3)# + 4",
            ),
            ("2 * 1.5e-3 - 1", "2# * 1.5e-3# - 1"),
            ("[a * {'}': 1}]", "[a# * {'}': 1}#]"),
            ("a * b ** c", "a# * b# ** c"),
            ("* a", "* a#"),
            ("a *", "a# *"),
            ("a * (b", "a# * (b"),
            ("a * )", "a# * )"),
            ("a * b.", "a# * b#."),
            ("a * é'", "a# * é#'"),
        ] {
            // Given / When / Then
            let written = with_factors(expression).replace("|rinx_factor", "#");
            assert_eq!(written, expected, "{expression}");
        }
    }

    #[test]
    fn test_factor_and_charged_give_back_the_value() {
        // Given
        let state = Environment::new();
        let state = state.empty_state();

        // When / Then
        assert_eq!(factor("a".into()).ok(), Some("a".into()));
        assert!(factor(Value::from(vec![1])).is_err());
        assert_eq!(charged(&state, 1.into()).ok(), Some(1.into()));
    }

    #[test]
    fn test_charge_fields_pays_for_the_arguments_in_each_field() {
        // Given
        let mut environment = Environment::new();
        environment.set_fuel(Some(1_000));
        let state = environment.empty_state();

        // When — two values take one each, and so does the length of the text
        let charged = charge_fields(&state, 3, &["a".repeat(64).into(), 1.into()]);

        // Then
        assert!(charged.is_ok());
        assert_eq!(state.fuel_levels(), Some((3 + 3 * 3, 988)));
        assert!(charge_fields(&state, usize::MAX, &[1.into()]).is_err());
    }

    #[test]
    fn test_widths_are_the_numbers_behind_a_colon_in_braces() {
        for (text, expected) in [
            ("{} 12 {0} {a1}", 0),
            ("{:>20.5f} 7 {0:3}", 28),
            ("{:99999999999999999999}{:1}", u64::MAX),
            ("{:4", 4),
        ] {
            // Given / When / Then
            assert_eq!(widths_in(text), expected, "{text}");
        }
    }

    #[test]
    fn test_end_of_group_is_the_closing_bracket() {
        // Given
        let tokens = tokens_of("a (b [c]) ) (");

        // When / Then
        assert_eq!(end_of_group(&tokens, 0), Some(0));
        assert_eq!(end_of_group(&tokens, 1), Some(6));
        assert_eq!(end_of_group(&tokens, 7), None);
        assert_eq!(end_of_group(&tokens, 8), None);
        assert_eq!(end_of_group(&tokens, 9), None);
        assert_eq!(end_of_factor(&tokens, 0), Some(6));
        assert_eq!(end_of_factor(&tokens, 9), None);
    }

    #[test]
    fn test_tokens_are_names_numbers_texts_and_signs() {
        // Given
        let text = r#"é_1 "a\"b"**1.5E+3 1e- 'c"#;

        // When
        let tokens = tokens_of(text);

        // Then
        let texts: Vec<_> = tokens.iter().map(|token| token.text).collect();
        let expected = ["é_1", r#""a\"b""#, "**", "1", ".", "5E+3", "1e", "-", "'c"];
        assert_eq!(texts, expected);
        assert!(
            tokens
                .iter()
                .all(|token| text[token.start..].starts_with(token.text))
        );
    }
}
