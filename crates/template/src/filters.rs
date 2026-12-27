//! The filters and tests of `MiniJinja` that do more work than they pay for,
//! each with what makes it pay first.
//!
//! The work they do is on values that are short to build: a list may hold the
//! same text or the same list a hundred thousand times.

use minijinja::value::{DynObject, Kwargs, Rest, StringInput, ValueKind, ValueOrKwargs};
use minijinja::{Environment, Error, ErrorKind, State, Value, filters, functions, tests};

use crate::format_keys::format_filter;
use crate::limits::{BYTES_PER_FUEL, charge_contents, charge_contents_times, charge_fields};

/// The filters that write out the values they are given.
const WRITING: [&str; 13] = [
    "string",
    "join",
    "safe",
    "escape",
    "e",
    "upper",
    "lower",
    "title",
    "capitalize",
    "replace",
    "trim",
    "indent",
    "pprint",
];

/// The filters that compare the items they are given.
const COMPARING: [&str; 6] = ["sort", "dictsort", "groupby", "unique", "min", "max"];

/// How many items `sum` copies for one unit of fuel: `MiniJinja` adds up 32 lists
/// before it copies all of them into one, but tuples at once.
const LIST_ITEMS_PER_FUEL: usize = 32;
const TUPLE_ITEMS_PER_FUEL: usize = 8;

/// Replaces the filters and tests of `environment` by those that pay first.
pub(crate) fn add_charged_filters(environment: &mut Environment) {
    for name in WRITING {
        environment.add_filter(
            name,
            move |state: &mut State, arguments: Rest<ValueOrKwargs>| {
                let arguments = arguments.into_values();
                charge_written(state, &arguments)?;
                original(name, state, &arguments)
            },
        );
    }
    for name in COMPARING {
        environment.add_filter(
            name,
            move |state: &mut State, arguments: Rest<ValueOrKwargs>| {
                let arguments = arguments.into_values();
                // What cannot be compared is for the filter itself to report.
                let compared = compared_by(name, state, &arguments).unwrap_or_default();
                charge_comparisons(state, &compared)?;
                original(name, state, &arguments)
            },
        );
    }
    environment.add_filter(
        "sum",
        |state: &mut State, arguments: Rest<ValueOrKwargs>| {
            let arguments = arguments.into_values();
            charge_sum(state, &arguments)?;
            original("sum", state, &arguments)
        },
    );
    environment.add_filter("format", charged_format);
    add_selecting_filters(environment);
    environment.add_test(
        "startingwith",
        |state: &State, text: Value, start: Value| {
            let (text, start) = (text_of(state, &text)?, text_of(state, &start)?);
            let (text, start) = (text.as_str().into(), start.as_str().into());
            Ok::<_, Error>(tests::is_startingwith(text, start))
        },
    );
    environment.add_test("endingwith", |state: &State, text: Value, end: Value| {
        let (text, end) = (text_of(state, &text)?, text_of(state, &end)?);
        let (text, end) = (text.as_str().into(), end.as_str().into());
        Ok::<_, Error>(tests::is_endingwith(text, end))
    });
    environment.add_function("debug", charged_debug);
}

/// Adds the filters that take the name of a test, or of an attribute, and write
/// out what they get for one. They run in the environment of the template, whose
/// tests they call.
fn add_selecting_filters(environment: &mut Environment) {
    type Arguments = Rest<ValueOrKwargs>;
    environment.add_filter(
        "select",
        |state: &mut State, value: Value, test: Option<Value>, arguments: Arguments| {
            let test = name_of(state, test.as_ref())?;
            filters::select(state, value, test.map(Into::into), arguments)
        },
    );
    environment.add_filter(
        "reject",
        |state: &mut State, value: Value, test: Option<Value>, arguments: Arguments| {
            let test = name_of(state, test.as_ref())?;
            filters::reject(state, value, test.map(Into::into), arguments)
        },
    );
    environment.add_filter(
        "selectattr",
        |state: &mut State,
         value: Value,
         attribute: Value,
         test: Option<Value>,
         arguments: Arguments| {
            let attribute = written_text(state, &attribute)?.into();
            let test = name_of(state, test.as_ref())?;
            filters::selectattr(state, value, attribute, test.map(Into::into), arguments)
        },
    );
    environment.add_filter(
        "rejectattr",
        |state: &mut State,
         value: Value,
         attribute: Value,
         test: Option<Value>,
         arguments: Arguments| {
            let attribute = written_text(state, &attribute)?.into();
            let test = name_of(state, test.as_ref())?;
            filters::rejectattr(state, value, attribute, test.map(Into::into), arguments)
        },
    );
}

/// The text of an optional `name`, once `state` has paid for it.
fn name_of(state: &State, name: Option<&Value>) -> Result<Option<String>, Error> {
    name.map(|name| written_text(state, name)).transpose()
}

/// The function `debug`, which pays for its arguments, or for the variables that
/// it lists without any.
fn charged_debug(state: &State, arguments: Rest<Value>) -> Result<String, Error> {
    if arguments.is_empty() {
        for name in state.known_variables() {
            charge_contents(state, &state.lookup(&name).unwrap_or_default())?;
        }
    }
    for argument in &*arguments {
        charge_contents(state, argument)?;
    }
    Ok(functions::debug(state, arguments))
}

/// The filter `format`, which pays for all that its fields may write out.
pub(crate) fn charged_format(
    state: &mut State,
    text: &Value,
    arguments: Rest<ValueOrKwargs>,
) -> Result<Value, Error> {
    let fields = text.as_str().map_or(0, |text| text.matches('%').count());
    let values = arguments.0.iter().cloned().map(Value::from);
    charge_fields(state, fields, &values.collect::<Vec<_>>())?;
    format_filter(state, text, arguments)
}

/// `value` as `MiniJinja` hands it to a function that takes a text, once `state`
/// has paid for all that it holds.
///
/// # Errors
///
/// If that is too much, or if `value` is undefined where this is an error.
pub fn written_text(state: &State, value: &Value) -> Result<String, Error> {
    let text = text_of(state, value)?;
    // MiniJinja charges for the bytes that it copies, and so does this.
    state.consume_fuel(text.as_str().len() as u64 / BYTES_PER_FUEL)?;
    Ok(text.as_str().to_string())
}

/// The text of `value`, copied only if it is none yet, once `state` has paid for
/// all that `value` holds.
fn text_of<'a>(state: &State, value: &'a Value) -> Result<StringInput<'a>, Error> {
    charge_written(state, std::slice::from_ref(value))?;
    StringInput::new(state, value)
}

/// Charges `state` for `values`, which are about to be written out. A text is
/// one already, and `MiniJinja` charges for what is made of it.
fn charge_written(state: &State, values: &[Value]) -> Result<(), Error> {
    let mut to_write = values.iter().filter(|value| value.as_str().is_none());
    to_write.try_for_each(|value| charge_contents(state, value))
}

/// Charges `state` for sorting by `keys`. `MiniJinja` charges the same for each
/// comparison, so this is for what the keys hold beyond a short text or number.
fn charge_comparisons(state: &State, keys: &[Value]) -> Result<(), Error> {
    let rounds = usize::BITS - keys.len().leading_zeros();
    charge_contents_times(state, keys, |contents| {
        contents
            .saturating_sub(keys.len() as u64)
            .saturating_mul(rounds.into())
    })
}

/// The values by which the filter `name`, one of [`COMPARING`], compares.
fn compared_by(name: &str, state: &mut State, arguments: &[Value]) -> Result<Vec<Value>, Error> {
    let [value, options @ ..] = arguments else {
        return Ok(Vec::new());
    };
    let named = named_options(options);
    if name == "dictsort" {
        let by_value = matches!(named.peek("by"), Ok("value"));
        let pairs = value.as_object().and_then(DynObject::try_iter_pairs);
        let pairs = pairs.into_iter().flatten();
        return Ok(pairs
            .map(|(key, value)| if by_value { value } else { key })
            .collect());
    }
    let Some(attribute) = attribute_in(options, &named) else {
        return items_of(state, value);
    };
    if name != "sort" {
        return attribute_of_items(state, value, attribute);
    }
    let mut keys = Vec::new();
    for attribute in attribute.split(',').map(str::trim) {
        keys.extend(attribute_of_items(state, value, attribute)?);
    }
    Ok(keys)
}

/// The items of `value`, which `state` pays for, as there may be any number.
fn items_of(state: &State, value: &Value) -> Result<Vec<Value>, Error> {
    Ok(filters::list(state, value.clone())?.try_iter()?.collect())
}

/// The attribute that is first of `options`, or among those `named`.
fn attribute_in<'a>(options: &'a [Value], named: &'a Kwargs) -> Option<&'a str> {
    let first = options.first().and_then(Value::as_str);
    first.or_else(|| named.peek("attribute").ok())
}

/// The `attribute` of each item of `value`, and 0 for an item without it.
fn attribute_of_items(
    state: &mut State,
    value: &Value,
    attribute: &str,
) -> Result<Vec<Value>, Error> {
    let options = [("attribute", attribute.into()), ("default", 0.into())];
    let options = Value::from(Kwargs::from_iter(options));
    filters::map(state, value.clone(), Rest(vec![options.into()]))
}

/// Those of `arguments` that are given by name.
fn named_options(arguments: &[Value]) -> Kwargs {
    let last = arguments.last().cloned().unwrap_or_default();
    Kwargs::try_from(last).unwrap_or_else(|_| std::iter::empty::<(&str, Value)>().collect())
}

/// Charges `state` for the copies of lists that `sum` makes.
///
/// A text to start with is an error, as Python has it.
fn charge_sum(state: &mut State, arguments: &[Value]) -> Result<(), Error> {
    let [value, options @ ..] = arguments else {
        return Ok(());
    };
    let named = named_options(options);
    let start = options.get(1).filter(|start| !start.is_kwargs()).cloned();
    let Some(start) = start.or_else(|| named.peek("start").ok()) else {
        return Ok(());
    };
    if start.as_str().is_some() {
        let message = "sum does not take texts, join does";
        return Err(Error::new(ErrorKind::InvalidOperation, message));
    }
    if !matches!(start.kind(), ValueKind::Seq | ValueKind::Iterable) {
        return Ok(());
    }
    let lists = match attribute_in(options, &named) {
        Some(attribute) => attribute_of_items(state, value, attribute),
        None => items_of(state, value),
    };
    // What has no items is for the filter itself to report.
    let lists = lists.unwrap_or_default();
    let lengths = lists.iter().chain([&start]).filter_map(Value::len);
    let copied = lengths
        .fold(0, usize::saturating_add)
        .saturating_mul(lists.len());
    let copied_per_fuel = if start.is_tuple() {
        TUPLE_ITEMS_PER_FUEL
    } else {
        LIST_ITEMS_PER_FUEL
    };
    state.consume_fuel((copied / copied_per_fuel) as u64)
}

/// What the filter `name` of `MiniJinja` makes of `arguments`.
///
/// Some of its filters are public only without what they charge, or without some
/// of their arguments, and a replaced one cannot be reached. So this runs it in
/// an environment of its own, on the fuel that `state` has left.
fn original(name: &str, state: &State, arguments: &[Value]) -> Result<Value, Error> {
    let mut environment = Environment::new();
    let escape = state.auto_escape().clone();
    environment.set_auto_escape_callback(move |_| escape.clone());
    environment.set_undefined_behavior(state.undefined_behavior());
    environment.set_fuel(state.fuel_levels().map(|(_, left)| left));
    let template = environment.template_from_str("")?;
    let mut inner = template.new_state();
    let made = inner.apply_filter(name, arguments);
    state.consume_fuel(inner.fuel_levels().map_or(0, |(used, _)| used))?;
    made
}

#[cfg(test)]
mod test {
    use super::*;
    use minijinja::UndefinedBehavior;

    /// An environment with the filters of this module, and `fuel`.
    fn environment(fuel: u64) -> Environment<'static> {
        let mut environment = Environment::new();
        environment.set_fuel(Some(fuel));
        add_charged_filters(&mut environment);
        environment
    }

    /// What `source` becomes on a page, or the kind of error.
    fn render(source: &str) -> Result<String, ErrorKind> {
        let rendered = environment(1_000_000).render_named_str("a.html", source, ());
        rendered.map_err(|error| error.kind())
    }

    /// The fuel that rendering `source` in `environment` takes.
    fn fuel_for(environment: &Environment, source: &str) -> u64 {
        let template = environment.template_from_str(source).expect("a template");
        let captured = template.render_captured(()).expect("is rendered");
        captured.state().fuel_levels().map_or(0, |(used, _)| used)
    }

    #[test]
    fn test_filters_and_tests_do_what_they_did() {
        let plain = Environment::new();
        for expression in [
            "[1, 'a']|string",
            "[{'a': 1}, {'a': 2}]|join(', ', attribute='a')",
            "[1, '<']|join(d='<br>'|safe)",
            "['<']|e",
            "[1]|safe",
            "'ab c'|upper ~ 'AB'|lower ~ 'ab c'|title ~ 'ab'|capitalize",
            "'<a>a'|replace('a', '<b>'|safe, 1)",
            "'<a>a'|replace('a', '<b>', count=1)",
            "'xax'|trim('x')",
            "'a\nb'|indent(2, first=true)",
            "[{'a': [1]}]|pprint",
            "'%s %(a)s'|format(a=[1])",
            "['b', 'C', 'a']|sort(reverse=true)",
            "[{'a': {'b': 2}}, {'a': {'b': 1}}, {}]|sort(attribute='a.b')",
            "[{'a': 2, 'b': 1}, {'a': 1, 'b': 1}]|sort(attribute='b, a')",
            "{'b': 1, 'a': 2}|dictsort ~ {'b': 1, 'a': 2}|dictsort(by='value')",
            "[{'a': 1}, {'a': 1}, {'a': 2}]|groupby('a')",
            "[{'a': 1}, {}]|groupby(attribute='a', default=3)",
            "['a', 'A', 'b']|unique|list",
            "[3, 1]|min ~ [3, 1]|max ~ []|min",
            "[{'a': 1}, {'a': 2}]|sum(attribute='a', start=3) ~ [[1], [2]]|sum(start=[])",
            "'ab' is startingwith('a') ~ 'ab' is endingwith('a') ~ 12 is startingwith(1)",
            "[0, 1, 2]|select|list ~ [1, 2]|select('odd')|list ~ [1, 2]|reject('eq', 1)|list",
            "[{'a': 1}, {'a': 0}]|selectattr('a')|list",
            "[{'a': 1}, {'a': 2}]|rejectattr('a', 'eq', 1)|list",
            "[1]|select(1)",
            "[1]|select('nope')",
            "[1]|selectattr",
            "[{'a': (1, 2)}, {'a': (3,)}]|sum(start=(), attribute='a')",
            "[[1], [2]]|sum(start=1)",
            "debug([1]) ~ debug(1, 2)",
            "nothing|upper ~ nothing|sort",
            "1|sort",
            "1|groupby",
            "'a'|replace",
        ] {
            // Given
            let source = format!("{{{{ {expression} }}}}");
            let expected = plain.render_named_str("a.html", &source, ());

            // When / Then
            let expected = expected.map_err(|error| error.kind());
            assert_eq!(render(&source), expected, "{expression}");
        }
    }

    #[test]
    fn test_what_is_undefined_is_reported_in_a_strict_environment() {
        for expression in [
            "nothing|upper",
            "nothing|trim",
            "nothing is endingwith('a')",
        ] {
            // Given
            let mut environment = environment(1_000);
            environment.set_undefined_behavior(UndefinedBehavior::Strict);

            // When
            let result = environment.render_str(&format!("{{{{ {expression} }}}}"), ());

            // Then
            let kind = result.expect_err(expression).kind();
            assert_eq!(kind, ErrorKind::UndefinedError, "{expression}");
        }
    }

    #[test]
    fn test_a_huge_value_is_refused_before_it_is_written() {
        let set = "{% set huge = [[0] * 10 ** 5] * 10 ** 5 %}";
        let calls = WRITING.map(|name| format!("huge|{name}"));
        let others = [
            "{'a': huge}|upper",
            "'a'|replace('a', huge)",
            "['a', 'b']|join(huge)",
            "'%s'|format(huge)",
            "['a']|map('replace', 'a', huge)|list",
            "huge is startingwith('a')",
            "'a' is endingwith(huge)",
            "[1]|select(huge)",
            "[1]|reject(huge)",
            "[1]|select('startingwith', huge)",
            "[{'a': 1}]|selectattr(huge)",
            "[{'a': 1}]|selectattr('a', huge)",
            "[{'a': 1}]|rejectattr(huge)",
            "[{'a': 1}]|rejectattr('a', huge)",
            "debug(huge)",
            "debug(1, huge)",
            "debug()",
        ];
        for call in calls.into_iter().chain(others.map(String::from)) {
            // Given / When
            let result = render(&format!("{set}{{% set x = {call} %}}"));

            // Then
            assert_eq!(result, Err(ErrorKind::OutOfFuel), "{call}");
        }
    }

    #[test]
    fn test_a_value_that_holds_itself_is_refused() {
        let calls = WRITING.map(|name| format!("a|{name}"));
        let others = ["[1]|selectattr(a)", "debug(a)", "debug()"];
        for name in calls.into_iter().chain(others.map(String::from)) {
            // Given
            let source =
                format!("{{% set a = namespace() %}}{{% set a.x = a %}}{{% set x = {name} %}}");

            // When / Then
            assert_eq!(render(&source), Err(ErrorKind::InvalidOperation), "{name}");
        }
    }

    #[test]
    fn test_comparing_long_values_is_charged() {
        let set = "{% set s = 'abcdefgh' * 20000 %}{% set l = [s] * 10000 %}\
                   {% set d = [{'a': {'b': s}}] * 10000 %}{% set t = s * 20 %}";
        for call in [
            "l|sort",
            "l|unique",
            "l|min",
            "l|max",
            "d|sort(attribute='a.b')",
            "d|sort(attribute='c, a.b')",
            "d|min(attribute='a.b')",
            "d|groupby('a.b')",
            "d|groupby(attribute='a.b')",
            "{'a': t, 'b': t, 'c': t, 'd': t, 'e': t, 'f': t}|dictsort(by='value')",
        ] {
            // Given / When
            let result = render(&format!("{set}{{% set x = {call} %}}"));

            // Then
            assert_eq!(result, Err(ErrorKind::OutOfFuel), "{call}");
        }
        for name in COMPARING.into_iter().filter(|name| *name != "dictsort") {
            for options in ["", "(attribute='a')"] {
                // Given / When
                let result = render(&format!("{{% set x = ([0] * 5000000)|{name}{options} %}}"));

                // Then
                assert_eq!(result, Err(ErrorKind::OutOfFuel), "{name}{options}");
            }
        }
        // What is not compared costs nothing.
        assert!(render(&format!("{set}{{% set x = d|sort(attribute='c') %}}")).is_ok());
    }

    #[test]
    fn test_comparing_short_values_costs_no_more_than_before() {
        // Given
        let state = environment(100);
        let state = state.empty_state();
        let short = vec![Value::from("a"); 90];
        let long = vec![Value::from("a".repeat(128)); 3];

        // When / Then: once for all, and then two for each in two rounds
        assert!(charge_comparisons(&state, &short).is_ok());
        assert_eq!(state.fuel_levels(), Some((90, 10)));
        assert!(charge_comparisons(&state, &long).is_err());
    }

    #[test]
    fn test_named_options_are_the_last_argument() {
        // Given
        let named = Kwargs::from_iter([("a", Value::from(1))]);

        // When / Then
        assert!(named_options(&[1.into(), named.into()]).has("a"));
        for arguments in [vec![], vec![Value::from("a")]] {
            assert!(!named_options(&arguments).has("a"));
        }
    }

    #[test]
    fn test_sum_takes_no_text_to_start_with() {
        for call in ["sum(start='')", "sum('a', '')"] {
            // Given / When / Then
            let result = render(&format!("{{{{ ['a']|{call} }}}}"));
            assert_eq!(result, Err(ErrorKind::InvalidOperation), "{call}");
        }
    }

    #[test]
    fn test_sum_pays_for_the_lists_it_copies() {
        let too_much = Err(ErrorKind::OutOfFuel);
        for (call, expected) in [
            ("([[1, 2, 3]] * 1000)|sum(start=[])|length", Ok("3000")),
            ("([[0]] * 10000)|sum(start=[])", too_much),
            ("([(0,)] * 1000)|sum(start=())|length", Ok("1000")),
            ("([(0,)] * 3000)|sum(start=())", too_much),
            ("([{'a': [0]}] * 10000)|sum('a', [])", too_much),
            ("([1] * 10000)|sum(start=0)", Ok("10000")),
        ] {
            // Given / When / Then
            let result = render(&format!("{{% set x = {call} %}}{{{{ x }}}}"));
            assert_eq!(result, expected.map(String::from), "{call}");
        }
    }

    #[test]
    fn test_a_text_is_only_paid_for_where_it_is_copied() {
        // Given
        let environment = environment(1_000);
        let state = environment.empty_state();
        let long = Value::from("a".repeat(6_400));

        // When / Then
        assert!(text_of(&state, &long).is_ok());
        assert_eq!(state.fuel_levels(), Some((0, 1_000)));
        assert!(name_of(&state, None).is_ok_and(|name| name.is_none()));
        assert!(name_of(&state, Some(&long)).is_ok());
        assert_eq!(state.fuel_levels(), Some((100, 900)));
    }

    #[test]
    fn test_asking_how_a_long_text_starts_or_ends_does_not_copy_it() {
        for test in ["startingwith", "endingwith"] {
            // Given
            let source = format!(
                "{{% set s = 'a' * 6400000 %}}\
                 {{% for i in range(1000) %}}{{% set x = s is {test}('a') %}}{{% endfor %}}"
            );

            // When
            let environment = environment(1_000_000);
            let used = fuel_for(&environment, &source);

            // Then
            assert!(used < 120_000, "{test}: {used}");
        }
    }

    #[test]
    fn test_original_spends_the_fuel_of_the_caller() {
        // Given
        let environment = environment(1_000);
        let state = environment.empty_state();

        // When
        let made = original("sort", &state, &[vec![2; 100].into()]);

        // Then
        assert!(made.is_ok());
        assert!(state.fuel_levels().is_some_and(|(used, _)| used >= 100));
        let made = original("indent", &state, &["a".into(), 640_000.into()]);
        assert_eq!(made.unwrap_err().kind(), ErrorKind::OutOfFuel);
    }

    #[test]
    fn test_written_text_is_the_text_of_any_value() {
        // Given
        let environment = environment(100);
        let state = environment.empty_state();

        // When / Then
        for (value, expected) in [("é".into(), "é"), (1.into(), "1"), (vec![1].into(), "[1]")] {
            assert_eq!(written_text(&state, &value).ok().as_deref(), Some(expected));
        }
        let long = Value::from(vec![0; 200]);
        assert!(written_text(&state, &long).is_err());
    }
}
