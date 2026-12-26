//! Twins made from the spec of each directive.

use std::fmt::Write as _;

use rinx_ast::Domain;
use rinx_entity::EntitySchema;
use rinx_parser::{DirectiveSpec, OptionSpec, OptionValue};

use crate::compare::difference;
use crate::support::{for_each_directive, schema, written_name};

/// One directive, not yet written in either format.
#[derive(Debug, Clone, Default)]
struct Written {
    name: String,
    argument: &'static str,
    options: Vec<(String, String)>,
    content: &'static str,
}

/// How a fence writes its options.
#[derive(Debug, Clone, Copy)]
enum Form {
    Colons,
    Dashes,
}

impl Written {
    fn in_rst(&self) -> String {
        let mut text = format!(".. {}:: {}", self.name, self.argument);
        text.truncate(text.trim_end().len());
        text.push('\n');
        for (name, value) in &self.options {
            let _ = writeln!(text, "   {}", format!(":{name}: {value}").trim_end());
        }
        if !self.content.is_empty() {
            text.push('\n');
        }
        for line in self.content.lines() {
            let _ = writeln!(text, "   {line}");
        }
        text
    }

    fn in_myst(&self, form: Form) -> String {
        let mut text = format!("````{{{}}} {}\n", self.name, self.argument);
        let dashes = matches!(form, Form::Dashes) && !self.options.is_empty();
        if dashes {
            text.push_str("---\n");
        }
        for (name, value) in &self.options {
            let colon = if dashes { "" } else { ":" };
            let _ = writeln!(text, "{}", format!("{colon}{name}: {value}").trim_end());
        }
        if dashes {
            text.push_str("---\n");
        }
        let _ = write!(text, "\n{}\n````\n", self.content);
        text
    }
}

/// A value of the kind `option` takes, or one it refuses.
fn value_of(option: &OptionSpec<'_>, is_right: bool) -> String {
    if !is_right {
        return match option.value {
            // The one value a flag is reported for in both formats.
            OptionValue::Flag => "no",
            _ => "!?",
        }
        .to_string();
    }
    match option.value {
        OptionValue::Flag => "",
        OptionValue::Text | OptionValue::TextList => "a, b c",
        OptionValue::Integer => "2",
        OptionValue::Length => "50%",
        OptionValue::Choice(words) => words().first().copied().unwrap_or_default(),
        OptionValue::Declared(words) | OptionValue::DeclaredList(words) => {
            return words.first().cloned().unwrap_or_default();
        }
        OptionValue::Classes => "a b-c",
        OptionValue::Path => "a.txt",
        OptionValue::Uri => "https://example.org/",
        OptionValue::Filter => "status == \"open\"",
        OptionValue::EntityIds(_) => "REQ_a",
    }
    .to_string()
}

/// The options of `spec` that both formats have.
fn shared_options<'a>(spec: &DirectiveSpec<'a>) -> impl Iterator<Item = &'a OptionSpec<'a>> {
    spec.option_specs()
        .filter(|option| option.only_in.is_none())
}

/// What `spec` can be written with, under `name`, right and wrong.
fn variants(name: &str, spec: &DirectiveSpec<'_>) -> Vec<Written> {
    let bare = Written {
        name: name.to_string(),
        ..Written::default()
    };
    let options = |is_right| {
        let of = |option: &OptionSpec<'_>| (option.name.to_string(), value_of(option, is_right));
        shared_options(spec).map(of).collect::<Vec<_>>()
    };
    let named = |name: &str, value: &str| (name.to_string(), value.to_string());
    let mut variants = vec![
        bare.clone(),
        Written {
            argument: "a.txt",
            ..bare.clone()
        },
        Written {
            argument: "f(x) *and* more words",
            ..bare.clone()
        },
        Written {
            content: "Some *text*.\n\nMore.",
            ..bare.clone()
        },
        Written {
            argument: "a.txt",
            content: "Some *text*.",
            ..bare.clone()
        },
        Written {
            argument: "a.txt",
            options: options(true),
            content: "Text.",
            ..bare.clone()
        },
        Written {
            argument: "a.txt",
            options: options(false),
            content: "Text.",
            ..bare.clone()
        },
    ];
    if spec.takes_options() {
        // Otherwise the line is an argument in reStructuredText, whose
        // arguments may run over several lines, and content in Markdown.
        variants.push(Written {
            options: vec![named("nonesuch", "a")],
            content: "Text.",
            ..bare.clone()
        });
    }
    for option in shared_options(spec) {
        for spelling in option.names() {
            let given = named(spelling, &value_of(option, true));
            variants.push(Written {
                argument: "a",
                options: vec![given.clone(), given],
                ..bare.clone()
            });
            variants.push(Written {
                options: vec![named(spelling, "")],
                content: "Text.",
                ..bare.clone()
            });
        }
    }
    variants
}

/// The differences between the twins of the directives of `schema` and all the
/// others.
fn differences(schema: &EntitySchema) -> Vec<String> {
    let mut found = Vec::new();
    for_each_directive(schema, |domain, spec| {
        for name in spec.names {
            found.extend(first_difference(domain, name, spec, schema));
        }
    });
    found
}

/// The first difference between the twins of the directive called `name`.
fn first_difference(
    domain: Option<Domain>,
    name: &str,
    spec: &DirectiveSpec<'_>,
    schema: &EntitySchema,
) -> Option<String> {
    let name = written_name(domain, name);
    variants(&name, spec).into_iter().find_map(|written| {
        [Form::Colons, Form::Dashes]
            .into_iter()
            .find_map(|form| difference(&written.in_rst(), &written.in_myst(form), schema))
    })
}

#[test]
fn test_every_directive_reads_the_same_in_both_formats() {
    // Given
    let schema = schema();

    // When
    let differences = differences(&schema);

    // Then
    let count = differences.len();
    assert!(
        differences.is_empty(),
        "{count} differ:\n{}",
        differences.join("\n\n")
    );
}
