//! Refuses the texts for formatting on which `MiniJinja` panics.
//!
//! `MiniJinja` 3.1.0 looks for the end of a key, `{0[key]}` or `%(key)s`, by
//! cutting one byte after the other off the text (`parse_till` in its
//! `formatting.rs`), which panics within a character of several bytes. All
//! else it reads by character, or only where it has seen an ASCII one, so a key
//! is the one place where other characters have to be refused.

use minijinja::value::{Rest, ValueOrKwargs};
use minijinja::{Error, ErrorKind, State, Value, filters};

/// The filter `format` of `MiniJinja`, without its panic.
pub(crate) fn format_filter(
    state: &mut State,
    text: &Value,
    arguments: Rest<ValueOrKwargs>,
) -> Result<Value, Error> {
    check(printf_keys(text.as_str().unwrap_or_default()))?;
    filters::format(state, text, arguments)
}

/// An error if `text.format(…)` would panic.
pub(crate) fn check_format_method(text: &str) -> Result<(), Error> {
    check(brace_keys(text))
}

/// An error if one of `keys` has a character that is not ASCII.
fn check(keys: Vec<&str>) -> Result<(), Error> {
    let Some(key) = keys.into_iter().find(|key| !key.is_ascii()) else {
        return Ok(());
    };
    let message = format!("the key '{key}' in a text to format may only have ASCII characters");
    Err(Error::new(ErrorKind::InvalidOperation, message))
}

/// The keys in the fields of `text`, such as `k` in `%(k)s`.
fn printf_keys(text: &str) -> Vec<&str> {
    let mut keys = Vec::new();
    let mut rest = text;
    while let Some((_, field)) = rest.split_once('%') {
        rest = field.strip_prefix('%').unwrap_or(field);
        if let Some(key) = field.strip_prefix('(') {
            let (key, after) = key.split_once(')').unwrap_or((key, ""));
            keys.push(key);
            rest = after;
        }
    }
    keys
}

/// The keys in the fields of `text`, such as `k` in `{0.a[k]}`.
fn brace_keys(text: &str) -> Vec<&str> {
    let mut keys = Vec::new();
    let mut rest = text;
    while let Some((_, field)) = rest.split_once('{') {
        if let Some(escaped) = field.strip_prefix('{') {
            rest = escaped;
            continue;
        }
        rest = after_name(field);
        if rest.len() == field.len() {
            // Without a name, what follows is no path.
            continue;
        }
        loop {
            if let Some(attribute) = rest.strip_prefix('.') {
                rest = after_name(attribute);
            } else if let Some(key) = rest.strip_prefix('[') {
                let (key, after) = key.split_once(']').unwrap_or((key, ""));
                keys.push(key);
                rest = after;
            } else {
                break;
            }
        }
    }
    keys
}

/// `text` without the name or number it starts with.
fn after_name(text: &str) -> &str {
    text.trim_start_matches(|it: char| it.is_ascii_alphanumeric() || it == '_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use minijinja::Environment;
    use minijinja::formatting::{FormatStyle, format};

    #[test]
    fn test_the_keys_of_printf_fields_are_found() {
        for (text, expected) in [
            ("é %s %d%% é", vec![]),
            ("%(a)s é %(é)d", vec!["a", "é"]),
            ("%%(é)s %(b", vec!["b"]),
            ("%5(é)s", vec![]),
            ("%(a%(é)s", vec!["a%(é"]),
        ] {
            // Given / When / Then
            assert_eq!(printf_keys(text), expected, "{text}");
        }
    }

    #[test]
    fn test_the_keys_of_brace_fields_are_found() {
        for (text, expected) in [
            ("é {} {0} {a.b:é>5} é[é]", vec![]),
            ("{0[é]}", vec!["é"]),
            ("{a_1.b[c][é].d[2]} {b[é", vec!["c", "é", "2", "é"]),
            ("{{a[é]}} {{{a[b]}}}", vec!["b"]),
            ("{[é]} {é[é]} {:{<5}[é]", vec![]),
            ("{:{<5}{b[{{é]}", vec!["{{é"]),
        ] {
            // Given / When / Then
            assert_eq!(brace_keys(text), expected, "{text}");
        }
    }

    #[test]
    fn test_a_name_ends_at_the_first_other_character() {
        for (text, expected) in [("a_1.b", ".b"), ("12[", "["), ("é", "é"), ("", "")] {
            // Given / When / Then
            assert_eq!(after_name(text), expected, "{text}");
        }
    }

    #[test]
    fn test_only_a_key_that_is_not_ascii_is_refused() {
        // Given / When / Then
        assert!(check(vec!["a", "b c"]).is_ok());
        let message = check(vec!["a", "é"]).unwrap_err().to_string();
        assert!(message.contains("the key 'é'"), "{message}");
    }

    #[test]
    fn test_no_accepted_text_panics() {
        // Given: every text of up to five of the characters that matter
        let characters = ['{', '}', '[', ']', 'a', ':', '<', '.', 'é'];
        let mut texts = vec![String::new()];
        let mut from = 0;
        for _ in 0..5 {
            let until = texts.len();
            for index in from..until {
                let longer = characters.map(|it| format!("{}{it}", texts[index]));
                texts.extend(longer);
            }
            from = until;
        }

        for text in texts {
            // When / Then
            if check_format_method(&text).is_ok() {
                let _ = format(FormatStyle::StrFormat, &text, &[]);
            }
            let text = text.replace('{', "%").replace('[', "(").replace(']', ")");
            if check(printf_keys(&text)).is_ok() {
                let _ = format(FormatStyle::Printf, &text, &[]);
            }
        }
    }

    #[test]
    fn test_the_filter_formats_all_but_such_keys() {
        // Given
        let mut environment = Environment::new();
        environment.add_filter(
            "format",
            |state: &mut State, text: Value, arguments: Rest<ValueOrKwargs>| {
                format_filter(state, &text, arguments)
            },
        );
        let render = |text: &str| environment.render_str(text, ());

        // When / Then
        assert_eq!(render("{{ 'é %(a)s'|format(a='ü') }}").unwrap(), "é ü");
        assert!(render("{{ 'é %(é)s'|format(a='ü') }}").is_err());
        assert!(render("{{ 1|format(1) }}").is_err());
    }
}
