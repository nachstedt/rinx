//! What keeps a short template from taking all the memory or all the stack.
//!
//! `MiniJinja`'s fuel bounds the instructions and the texts they make. Two
//! things it leaves open are bounded here: writing out a list, which is charged
//! only once it is written although `[[0] * 10 ** 5] * 10 ** 5` is short, and
//! the stack that an expression takes, which grows with each `+ 1` in it.

use minijinja::value::{DynObject, Kwargs, StringInput, ValueKind};
use minijinja::{Environment, Error, ErrorKind, State, Value, filters};

/// How many bytes of text one unit of fuel is worth to `MiniJinja`.
pub(crate) const BYTES_PER_FUEL: u64 = 64;

/// How deep the lists and mappings of a value that is written out may nest.
const MAX_VALUE_DEPTH: usize = 100;

/// How deep the parts of a template may lie within each other, counted in
/// tokens of an expression. All of it is on the stack at once. With this, a
/// debug build needs 1.5 MiB, and a thread of the language server has 2 MiB.
const MAX_DEPTH: usize = 1_000;

/// What a block takes, such as `{% if … %}`, and an `{% elif … %}`, which lies
/// within the condition before it.
const BLOCK_DEPTH: usize = 8;
const ELIF_DEPTH: usize = 5;

/// The tags that `{% end… %}` belongs to. `{% set %}` is one without a `=`.
const BLOCK_KEYWORDS: [&str; 9] = [
    "if",
    "for",
    "with",
    "set",
    "filter",
    "block",
    "macro",
    "call",
    "autoescape",
];

/// Charges `state` for all that `value` holds, before it is written out.
pub(crate) fn charge_contents(state: &State, value: &Value) -> Result<(), Error> {
    charge_nested(state, value, MAX_VALUE_DEPTH)
}

/// Lets the filters that write out a value charge for its contents first.
pub(crate) fn charge_for_written_values(environment: &mut Environment) {
    environment.add_filter("string", |state: &State, value: Value| {
        charge_contents(state, &value)?;
        filters::string(state, &value)
    });
    environment.add_filter(
        "join",
        |state: &mut State,
         value: Value,
         joiner: Option<StringInput>,
         attribute: Option<&str>,
         kwargs: Kwargs| {
            charge_contents(state, &value)?;
            filters::join(state, &value, joiner, attribute, kwargs)
        },
    );
}

/// [`charge_contents`] of a value in which `depth_left` more may nest.
fn charge_nested(state: &State, value: &Value, depth_left: usize) -> Result<(), Error> {
    let Some(depth_left) = depth_left.checked_sub(1) else {
        let message = "a value holds itself, or more lists within each other than rinx supports";
        return Err(Error::new(ErrorKind::InvalidOperation, message));
    };
    let bytes = value.as_str().map_or(0, str::len);
    state.consume_fuel(1 + bytes as u64 / BYTES_PER_FUEL)?;
    match value.kind() {
        ValueKind::Map => {
            let pairs = value.as_object().and_then(DynObject::try_iter_pairs);
            for (key, value) in pairs.into_iter().flatten() {
                charge_nested(state, &key, depth_left)?;
                charge_nested(state, &value, depth_left)?;
            }
        }
        ValueKind::Seq | ValueKind::Iterable => {
            for item in value.try_iter()? {
                charge_nested(state, &item, depth_left)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// How deep the parts of the expression in `tag` lie within each other at most.
///
/// Each of them has a token of its own, and those on both sides of a comma do
/// not lie within each other. So the tokens since the last comma, in all
/// brackets that are open, are at least as many.
fn depth_of(tag: &str) -> usize {
    let mut brackets = vec![0_usize];
    let mut depth = 0_usize;
    let mut deepest = 0;
    let mut characters = tag.chars().peekable();
    while let Some(character) = characters.next() {
        if matches!(character, ')' | ']' | '}') && brackets.len() > 1 {
            depth -= brackets.pop().unwrap_or_default();
        }
        match character {
            ',' => depth -= brackets.last_mut().map_or(0, std::mem::take),
            _ if character.is_whitespace() => {}
            _ => {
                if let Some(tokens) = brackets.last_mut() {
                    *tokens += 1;
                }
                depth += 1;
                match character {
                    '(' | '[' | '{' => brackets.push(0),
                    '"' | '\'' => skip_string(character, &mut characters),
                    // A name may stand right behind a number, as in `1if 1else 2`.
                    _ if character.is_ascii_digit() => {
                        while characters.next_if(char::is_ascii_digit).is_some() {}
                    }
                    _ if is_of_name(character) => {
                        while characters.next_if(|&next| is_of_name(next)).is_some() {}
                    }
                    _ => {}
                }
            }
        }
        deepest = deepest.max(depth);
    }
    deepest
}

/// Moves behind the string that `quote` has opened.
fn skip_string(quote: char, characters: &mut impl Iterator<Item = char>) {
    while let Some(character) = characters.next() {
        if character == '\\' {
            characters.next();
        } else if character == quote {
            return;
        }
    }
}

/// Whether `character` may stand in a name.
fn is_of_name(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// The blocks that are open at some place of a template, by what each takes.
#[derive(Debug, Default)]
pub(crate) struct OpenBlocks {
    depths: Vec<usize>,
}

impl OpenBlocks {
    /// Whether an expression in `tag`, at this place, is deeper than the stack
    /// has room for.
    pub(crate) fn have_no_room_for(&self, tag: &str) -> bool {
        self.depths.iter().sum::<usize>() + depth_of(tag) > MAX_DEPTH
    }

    /// Takes note of a `{% keyword … %}`.
    pub(crate) fn pass(&mut self, keyword: &str) {
        if BLOCK_KEYWORDS.contains(&keyword) {
            self.depths.push(BLOCK_DEPTH);
        } else if keyword.starts_with("end") {
            self.depths.pop();
        } else if let ("elif", Some(depth)) = (keyword, self.depths.last_mut()) {
            *depth += ELIF_DEPTH;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value of `expression`.
    fn value(expression: &str) -> Value {
        let environment = Environment::new();
        let compiled = environment
            .compile_expression(expression)
            .expect("an expression");
        compiled.eval(Value::UNDEFINED).expect("a value")
    }

    /// What `charge_contents` says of `value`, and the fuel it takes.
    fn charge(value: &Value) -> (Result<(), ErrorKind>, u64) {
        let mut environment = Environment::new();
        environment.set_fuel(Some(100_000));
        let state = environment.empty_state();
        let charged = charge_contents(&state, value).map_err(|error| error.kind());
        let (consumed, _) = state.fuel_levels().expect("fuel is set");
        (charged, consumed)
    }

    #[test]
    fn test_contents_are_charged_with_all_that_is_in_them() {
        for (expression, expected) in [
            ("1", 1),
            ("'a' * 640", 11),
            ("[1, [2, 3]]", 5),
            ("{'a': {'b': 1}}", 5),
            ("[0] * 1000", 1001),
        ] {
            // Given / When / Then
            assert_eq!(
                charge(&value(expression)),
                (Ok(()), expected),
                "{expression}"
            );
        }
    }

    #[test]
    fn test_contents_too_large_or_too_deep_are_refused() {
        // Given
        let large = value("[[0] * 10 ** 5] * 10 ** 5");
        let nested = |levels| (1..levels).fold(value("[]"), |inner, _| Value::from(vec![inner]));

        // When / Then
        assert_eq!(charge(&large).0, Err(ErrorKind::OutOfFuel));
        assert_eq!(charge(&nested(MAX_VALUE_DEPTH)).0, Ok(()));
        let deeper = nested(MAX_VALUE_DEPTH + 1);
        assert_eq!(charge(&deeper).0, Err(ErrorKind::InvalidOperation));
    }

    #[test]
    fn test_filters_that_write_a_value_charge_for_its_contents() {
        // Given
        let mut environment = Environment::new();
        environment.set_fuel(Some(100_000));
        charge_for_written_values(&mut environment);
        let evaluate = |expression: &str| {
            let compiled = environment.compile_expression(expression)?;
            compiled.eval(Value::UNDEFINED)
        };

        for (expression, expected) in [
            ("[1, 'a']|string", "[1, 'a']"),
            ("[1, 'a']|join", "1a"),
            ("[{'a': 1}, {'a': 2}]|join(', ', attribute='a')", "1, 2"),
            ("[1, 2]|join(d='/')", "1/2"),
        ] {
            // When / Then
            let value = evaluate(expression).expect(expression);
            assert_eq!(value.as_str(), Some(expected), "{expression}");
        }
        for filter in ["string", "join"] {
            // When / Then
            let expression = format!("([[0] * 10 ** 5] * 10 ** 5)|{filter}");
            let error = evaluate(&expression).expect_err("too much");
            assert_eq!(error.kind(), ErrorKind::OutOfFuel, "{filter}");
        }
    }

    #[test]
    fn test_depth_counts_what_may_lie_within_each_other() {
        for (tag, expected) in [
            ("", 0),
            (" name ", 1),
            (" a.b1 + 25 ", 5),
            ("---1", 4),
            ("'a.b.c, d' ~ \"\\\"+++\"", 3),
            ("a, b, c + d", 3),
            ("a + b, c", 3),
            ("a + [b, c.d, e] + f", 6),
            ("a[0][0]", 5),
            ("[1, 2, 3, 4, 5, 6]", 2),
            ("[(1, 2), {'a': [3]}]", 6),
            (") ] }", 3),
            ("'open", 1),
            ("1\nif\r1\telse\x0c1", 5),
            ("1if 1else 1", 5),
            ("a1 1_0", 3),
        ] {
            // Given / When / Then
            assert_eq!(depth_of(tag), expected, "{tag}");
        }
    }

    #[test]
    fn test_skip_string_stops_behind_the_quote() {
        // Given
        let mut characters = r#"a'\"b" c"#.chars();

        // When
        skip_string('"', &mut characters);

        // Then
        assert_eq!(characters.as_str(), " c");
    }

    #[test]
    fn test_is_of_name_takes_letters_digits_and_underscores() {
        // Given / When / Then
        assert!("aé1_".chars().all(is_of_name));
        assert!(!"-. |".chars().any(is_of_name));
    }

    #[test]
    fn test_open_blocks_leave_less_room() {
        // Given
        let mut blocks = OpenBlocks::default();
        let fits = |blocks: &OpenBlocks, depth: usize| !blocks.have_no_room_for(&"-".repeat(depth));
        assert!(fits(&blocks, MAX_DEPTH));
        assert!(!fits(&blocks, MAX_DEPTH + 1));

        // When
        for keyword in ["for", "if", "elif", "elif", "else", "include"] {
            blocks.pass(keyword);
        }

        // Then
        let left = MAX_DEPTH - 2 * BLOCK_DEPTH - 2 * ELIF_DEPTH;
        assert!(fits(&blocks, left));
        assert!(!fits(&blocks, left + 1));

        // When
        for keyword in ["endif", "endfor", "endfor"] {
            blocks.pass(keyword);
        }

        // Then
        assert!(fits(&blocks, MAX_DEPTH));
    }
}
