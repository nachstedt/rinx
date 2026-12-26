//! Rendering one document's source as a Jinja template.

use std::collections::BTreeMap;

use minijinja::syntax::SyntaxConfig;
use minijinja::value::{Rest, ValueOrKwargs};
use minijinja::{Environment, ErrorKind, State, UndefinedBehavior, Value, escape_formatter};

use crate::error::{TemplateError, TemplateErrorKind};
use crate::format_keys::format_filter;
use crate::limits::{charge_contents, charge_for_written_values};
use crate::loader::TemplateLoader;
use crate::marker::{SourceLine, inject, strip};
use crate::scan::{Scan, scan};

/// The name the document itself is registered under.
///
/// Angle brackets so it cannot collide with a file somebody wrote: a template
/// is named by a path, and no path is spelled like this.
const DOCUMENT: &str = "<document>";

/// How deep a chain of `{% include %}`s may go.
///
/// A backstop rather than the mechanism — a genuine cycle is caught exactly,
/// and this only bounds a chain that is long without repeating.
const MAX_DEPTH: usize = 16;

/// How much the rendering of a document may take, in `MiniJinja`'s unit: an
/// instruction, or 64 bytes of what it makes.
///
/// A page of 1 MB with a tag in it takes 20,000, and a loop that writes a table
/// of 10,000 rows and 10 columns 1,300,000. All of it is spent in half a
/// second in a debug build, or on 256 MB.
const FUEL: u64 = 4_000_000;

/// The most bytes that a document may become. Parsing takes many times that.
const MAX_BYTES: usize = 8 * 1024 * 1024;

/// How deep macros, recursive loops and blocks may call each other, in
/// `MiniJinja`'s unit. Its own 500 needs more than a thread's stack in a debug
/// build.
const MAX_RECURSION: usize = 300;

/// A document's source after the Jinja pass, and where each line came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedSource {
    /// The rendered text, with every line marker removed.
    pub text: String,
    /// One entry per line of [`text`](Self::text), in order.
    pub lines: Vec<SourceLine>,
    /// The loader ids of the templates rendered into this document, indexed by
    /// [`SourceLine::template`].
    pub templates: Vec<String>,
}

impl RenderedSource {
    /// The identity result: `text` unchanged, every line its own.
    fn unchanged(text: &str) -> Self {
        Self {
            text: text.to_string(),
            lines: (1..=u32::try_from(text.lines().count()).unwrap_or(u32::MAX))
                .map(|line| SourceLine::unshifted(None, line))
                .collect(),
            templates: Vec::new(),
        }
    }
}

/// One template read on the way to rendering a document.
struct Template {
    /// The name it is written as, which is how `MiniJinja` resolves it.
    name: String,
    /// The loader's resolved id, which is how a diagnostic names it.
    id: String,
    /// Its text, with line markers injected.
    marked: String,
}

/// Renders `text` as a Jinja template, tracking where every rendered line came
/// from.
///
/// `context` binds names the template may read, in the way a Sphinx project's
/// `html_context` does. A template that reads a name bound by neither it nor a
/// `{% set %}` is an error rather than an empty string.
///
/// # Errors
///
/// Returns the first construct that could not be scanned, read or rendered,
/// attributed to the file it was written in.
pub fn render_source(
    text: &str,
    loader: &dyn TemplateLoader,
    context: &[(String, String)],
) -> Result<RenderedSource, TemplateError> {
    if !holds_jinja(text) {
        return Ok(RenderedSource::unchanged(text));
    }
    let document = scan(text)?;
    let mut templates = Vec::new();
    collect(&document, None, &mut Vec::new(), &mut templates, loader)?;

    let marked = inject(text, 0, &document);
    let rendered = render_marked(&marked, &templates, context)?;
    let (text, lines) = strip(&rendered);
    Ok(RenderedSource {
        text,
        lines,
        templates: templates.into_iter().map(|template| template.id).collect(),
    })
}

/// Whether `text` contains a Jinja delimiter at all.
///
/// The fast path matters twice: it keeps a project that templates nothing from
/// paying for a renderer, and it keeps a document that merely *mentions* `{{`
/// from being rendered — this pass is opt-in per library, and within a library
/// only the documents that actually use Jinja should be subject to its rules.
fn holds_jinja(text: &str) -> bool {
    text.contains("{{") || text.contains("{%") || text.contains("{#")
}

/// Reads every template reachable from `origin`, depth first.
///
/// `chain` is the names currently being read, outermost first — what makes a
/// cycle detectable. `relative_to` is the loader id of the file `origin` was
/// scanned from, which is what a nested include resolves against.
fn collect(
    origin: &Scan,
    relative_to: Option<&str>,
    chain: &mut Vec<String>,
    templates: &mut Vec<Template>,
    loader: &dyn TemplateLoader,
) -> Result<(), TemplateError> {
    for include in &origin.includes {
        if chain.contains(&include.name) || chain.len() >= MAX_DEPTH {
            let mut cycle = chain.clone();
            cycle.push(include.name.clone());
            return Err(TemplateError {
                kind: TemplateErrorKind::RecursiveInclude(cycle),
                template: relative_to.map(ToString::to_string),
                line: Some(include.line),
            });
        }
        if templates.iter().any(|known| known.name == include.name) {
            continue;
        }
        let template =
            loader
                .load(&include.name, relative_to)
                .map_err(|message| TemplateError {
                    kind: TemplateErrorKind::NotFound {
                        name: include.name.clone(),
                        message,
                    },
                    template: relative_to.map(ToString::to_string),
                    line: Some(include.line),
                })?;
        let nested =
            scan(&template.text).map_err(|error| error.in_template(Some(template.id.clone())))?;
        let index = templates.len();
        templates.push(Template {
            name: include.name.clone(),
            id: template.id.clone(),
            marked: inject(&template.text, index + 1, &nested),
        });
        chain.push(include.name.clone());
        collect(&nested, Some(&template.id), chain, templates, loader)?;
        chain.pop();
    }
    Ok(())
}

/// Renders the already-marked document against the already-marked templates.
fn render_marked(
    marked: &str,
    templates: &[Template],
    context: &[(String, String)],
) -> Result<String, TemplateError> {
    let mut environment = Environment::new();
    // Strict rather than Jinja2's silent default: see `TemplateErrorKind::Undefined`.
    environment.set_undefined_behavior(UndefinedBehavior::Strict);
    charge_for_written_values(&mut environment);
    environment.add_filter(
        "format",
        |state: &mut State, text: Value, arguments: Rest<ValueOrKwargs>| {
            format_filter(state, &text, arguments)
        },
    );
    // MiniJinja drops a template's final newline unless told not to. Here that
    // would delete a blank line — which in reStructuredText ends a block — both
    // at the end of the document and at the end of every included fragment.
    let syntax = SyntaxConfig::builder().keep_trailing_newline(true).build();
    environment.set_syntax(syntax.map_err(|error| translate(&error, templates))?);
    for template in templates {
        environment
            .add_template_owned(template.name.clone(), template.marked.clone())
            .map_err(|error| translate(&error, templates))?;
    }
    environment
        .add_template_owned(DOCUMENT, marked.to_string())
        .map_err(|error| translate(&error, templates))?;
    environment.set_fuel(Some(FUEL));
    environment.set_recursion_limit(MAX_RECURSION);
    environment.set_formatter(|output, state, value| {
        charge_contents(state, value)?;
        escape_formatter(output, state, value)
    });
    let values: BTreeMap<String, Value> = context
        .iter()
        .map(|(name, value)| (name.clone(), Value::from(value.as_str())))
        .collect();
    let rendered = environment
        .get_template(DOCUMENT)
        .and_then(|template| template.render(Value::from(values)))
        .map_err(|error| translate(&error, templates))?;
    if rendered.len() > MAX_BYTES {
        let message = "the page becomes larger than 8 MB".to_string();
        let kind = TemplateErrorKind::Render(message);
        return Err(TemplateError::in_document(kind, None));
    }
    Ok(rendered)
}

/// Turns a `MiniJinja` failure into one of ours, attributed to the file it
/// happened in.
///
/// An error raised inside an `{% include %}` arrives wrapped: the outer layer
/// names the including template and the inner one the real cause, so the chain
/// is walked for both the message and the position.
fn translate(error: &minijinja::Error, templates: &[Template]) -> TemplateError {
    let mut cause = error;
    let mut located = error.line().map(|_| error);
    while let Some(source) = std::error::Error::source(cause)
        .and_then(|source| source.downcast_ref::<minijinja::Error>())
    {
        cause = source;
        if cause.line().is_some() {
            located = Some(cause);
        }
    }
    let kind = kind_of(cause);
    let position = located.unwrap_or(cause);
    TemplateError {
        kind,
        template: position
            .name()
            .filter(|name| *name != DOCUMENT)
            .and_then(|name| templates.iter().find(|template| template.name == name))
            .map(|template| template.id.clone()),
        line: position.line(),
    }
}

/// What `error` says is wrong.
pub(crate) fn kind_of(error: &minijinja::Error) -> TemplateErrorKind {
    let message = match error.detail() {
        None | Some("") => error.kind().to_string(),
        Some(message) => message.to_string(),
    };
    match error.kind() {
        ErrorKind::SyntaxError => TemplateErrorKind::Syntax(message),
        ErrorKind::UndefinedError => TemplateErrorKind::Undefined(message),
        ErrorKind::OutOfFuel => {
            TemplateErrorKind::Render("it takes too much work or memory".to_string())
        }
        _ => TemplateErrorKind::Render(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loader::{LoadedTemplate, RejectTemplates};

    /// A loader over a fixed set of `(id, text)` pairs, resolving a name to
    /// itself.
    struct Fixed(Vec<(&'static str, &'static str)>);

    impl TemplateLoader for Fixed {
        fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedTemplate, String> {
            self.0
                .iter()
                .find(|(id, _)| *id == path)
                .map(|(id, text)| LoadedTemplate {
                    id: (*id).to_string(),
                    text: (*text).to_string(),
                })
                .ok_or_else(|| format!("no such file '{path}'"))
        }
    }

    fn render(text: &str, loader: &dyn TemplateLoader) -> RenderedSource {
        render_source(text, loader, &[]).expect("renders")
    }

    #[test]
    fn test_text_without_jinja_is_returned_unchanged() {
        // Given
        let text = "Title\n=====\n\nA { brace } and a 100% sign.\n";

        // When
        let rendered = render(text, &RejectTemplates);

        // Then
        assert_eq!(rendered.text, text);
        assert_eq!(rendered.templates, Vec::<String>::new());
        assert_eq!(rendered.lines.len(), 4);
        assert_eq!(rendered.lines[3].line, 4);
    }

    #[test]
    fn test_a_set_and_an_include_splice_the_template_in() {
        // Given
        let loader = Fixed(vec![("header.rst", "Source: {{page}}\n")]);
        let text =
            "{% set page=\"index.rst\" %}\n{% include \"header.rst\" with context %}\n\nBody\n";

        // When
        let rendered = render(text, &loader);

        // Then
        assert_eq!(rendered.text, "\nSource: index.rst\n\n\nBody\n");
        assert_eq!(rendered.templates, vec!["header.rst".to_string()]);
    }

    #[test]
    fn test_every_rendered_line_names_the_file_it_was_written_in() {
        // Given
        let loader = Fixed(vec![("header.rst", "one\ntwo\n")]);
        let text = "{% include \"header.rst\" %}\nafter\n";

        // When
        let rendered = render(text, &loader);

        // Then
        assert_eq!(rendered.text, "one\ntwo\n\nafter\n");
        let origins: Vec<_> = rendered
            .lines
            .iter()
            .map(|line| (line.template, line.line))
            .collect();
        assert_eq!(
            origins,
            vec![
                (Some(0), 1), // the included file's first line
                (Some(0), 2), // its second
                (Some(0), 2), // the blank line it ended with, carried over
                (None, 2),    // and the document's own text below it
            ]
        );
    }

    #[test]
    fn test_a_context_value_is_bound_for_the_document_to_read() {
        // Given
        let text = "Version {{ version }}\n";

        // When
        let rendered = render_source(
            text,
            &RejectTemplates,
            &[("version".to_string(), "1.2".to_string())],
        )
        .expect("renders");

        // Then
        assert_eq!(rendered.text, "Version 1.2\n");
    }

    #[test]
    fn test_an_undefined_value_is_reported_rather_than_emptied() {
        // Given
        let text = "Version {{ version }}\n";

        // When
        let error = render_source(text, &RejectTemplates, &[]).expect_err("undefined");

        // Then
        assert!(matches!(error.kind, TemplateErrorKind::Undefined(_)));
        assert_eq!(error.template, None);
        assert_eq!(error.line, Some(1));
    }

    #[test]
    fn test_a_missing_template_names_the_file_and_the_line_it_was_asked_for() {
        // Given
        let text = "intro\n\n{% include \"header.rst\" %}\n";

        // When
        let error = render_source(text, &Fixed(vec![]), &[]).expect_err("missing");

        // Then
        assert_eq!(
            error.kind,
            TemplateErrorKind::NotFound {
                name: "header.rst".to_string(),
                message: "no such file 'header.rst'".to_string(),
            }
        );
        assert_eq!(error.line, Some(3));
    }

    #[test]
    fn test_a_syntax_error_inside_a_template_names_that_template() {
        // Given
        let loader = Fixed(vec![("header.rst", "ok\n{% for %}\n")]);
        let text = "{% include \"header.rst\" %}\n";

        // When
        let error = render_source(text, &loader, &[]).expect_err("bad template");

        // Then
        assert!(matches!(error.kind, TemplateErrorKind::Syntax(_)));
        assert_eq!(error.template.as_deref(), Some("header.rst"));
        assert_eq!(error.line, Some(2));
    }

    #[test]
    fn test_an_include_cycle_is_reported_as_a_chain() {
        // Given
        let loader = Fixed(vec![
            ("a.rst", "{% include \"b.rst\" %}\n"),
            ("b.rst", "{% include \"a.rst\" %}\n"),
        ]);
        let text = "{% include \"a.rst\" %}\n";

        // When
        let error = render_source(text, &loader, &[]).expect_err("cycle");

        // Then
        assert_eq!(
            error.kind,
            TemplateErrorKind::RecursiveInclude(vec![
                "a.rst".to_string(),
                "b.rst".to_string(),
                "a.rst".to_string(),
            ])
        );
    }

    #[test]
    fn test_a_computed_template_name_is_refused_by_name() {
        // Given
        let text = "{% set page=\"a.rst\" %}\n{% include page %}\n";

        // When
        let error = render_source(text, &Fixed(vec![]), &[]).expect_err("dynamic");

        // Then
        assert_eq!(
            error.kind,
            TemplateErrorKind::DynamicName("page".to_string())
        );
        assert_eq!(error.line, Some(2));
    }

    #[test]
    fn test_a_whitespace_control_modifier_is_refused_on_its_own_line() {
        // Given
        let text = "intro\n{%- set page=\"a\" %}\n";

        // When
        let error = render_source(text, &Fixed(vec![]), &[]).expect_err("trim");

        // Then
        assert_eq!(error.kind, TemplateErrorKind::WhitespaceControl);
        assert_eq!(error.line, Some(2));
    }

    #[test]
    fn test_a_loop_maps_every_generated_line_to_the_line_that_generated_it() {
        // Given
        let text = "{% for name in [\"a\", \"b\"] %}\n* {{ name }}\n{% endfor %}\n";

        // When
        let rendered = render(text, &RejectTemplates);

        // Then
        assert_eq!(rendered.text, "\n* a\n\n* b\n\n");
        let origins: Vec<_> = rendered.lines.iter().map(|line| line.line).collect();
        // Line 3 is where `{% endfor %}` is written, and the text before it
        // is part of the body — so every iteration passes through it.
        assert_eq!(origins, vec![1, 2, 3, 2, 3]);
    }

    #[test]
    fn test_a_column_right_of_a_substitution_maps_to_where_it_was_written() {
        // Given
        let text = "{{ name }} see |missing|\n";

        // When
        let rendered = render_source(
            text,
            &RejectTemplates,
            &[("name".to_string(), "x".to_string())],
        )
        .expect("renders");

        // Then `|missing|`, at column 6 of `x see |missing|`, was written at 15
        assert_eq!(rendered.text, "x see |missing|\n");
        assert_eq!(rendered.lines[0].columns.written_column(6), 15);
    }

    #[test]
    fn test_a_set_capture_holds_exactly_the_text_it_captured() {
        // Given a captured value compared against its literal text
        let text = "{% set x %}{{ a }}b{% endset %}{% if x == \"ab\" %}same{% endif %}\n";

        // When
        let rendered = render_source(
            text,
            &RejectTemplates,
            &[("a".to_string(), "a".to_string())],
        )
        .expect("renders");

        // Then no marker found its way into the value
        assert_eq!(rendered.text, "same\n");
    }

    #[test]
    fn test_a_raw_block_keeps_its_jinja_as_text() {
        // Given
        let text = "{% raw %}\n{{ not_a_value }}\n{% endraw %}\n";

        // When
        let rendered = render(text, &RejectTemplates);

        // Then
        assert_eq!(rendered.text, "\n{{ not_a_value }}\n\n");
    }

    /// The message for `text`, which is rendered on as little stack as there is
    /// when the language server parses.
    fn message_of(text: String) -> Option<String> {
        let thread = std::thread::Builder::new().stack_size(1536 * 1024);
        let work = move || render_source(&text, &RejectTemplates, &[]);
        let rendered = thread.spawn(work).expect("a thread").join();
        let error = rendered.expect("no panic").err()?;
        Some(error.to_string())
    }

    #[test]
    fn test_a_template_that_takes_too_much_is_reported() {
        for (text, expected) in [
            ("{{ 'a' * 10 ** 9 }}", "too much work"),
            ("{{ [[0] * 10 ** 5] * 10 ** 5 }}", "too much work"),
            ("{{ ([[0] * 10 ** 5] * 10 ** 5)|string }}", "too much work"),
            ("{{ ([[0] * 10 ** 5] * 10 ** 5)|join }}", "too much work"),
            ("{{ 1 in [2] * 10 ** 15 }}", "too large"),
            ("{{ '%.70000f'|format(1.5) * 9999 }}", "too much work"),
            (
                "{% for i in range(99999) %}{% for j in range(99999) %}{% endfor %}{% endfor %}",
                "too much work",
            ),
            (
                "{% set all = namespace(x='abcdefgh') %}{% for i in range(60) %}\
                 {% set all.x = all.x ~ all.x %}{% endfor %}",
                "too much work",
            ),
            (
                "{% set all = namespace() %}{% set all.x = all %}{{ all }}",
                "holds itself",
            ),
            (
                "{% set all = namespace() %}{% set all.x = all %}{{ all|string }}",
                "holds itself",
            ),
            (
                "{% set all = namespace() %}{% set all.x = all %}{{ [all]|join }}",
                "holds itself",
            ),
            (
                "{% macro f() %}{{ f() }}{% endmacro %}{{ f() }}",
                "recursion limit",
            ),
            ("{{ 'a\n' * 9000000 }}", "larger than 8 MB"),
        ] {
            // Given / When
            let message = message_of(text.to_string()).unwrap_or_default();

            // Then
            assert!(message.contains(expected), "{text}: {message}");
        }
    }

    #[test]
    fn test_a_large_page_is_rendered() {
        // Given
        let prose = "A line of prose, as long as most of them are.\n".repeat(20_000);
        let table = "{% for row in range(10000) %}\n{% for column in range(10) %}| {{ row }} \
                     {% endfor %}|\n{% endfor %}";

        // When / Then
        assert_eq!(message_of(format!("{{% set x = 1 %}}\n{prose}")), None);
        assert_eq!(message_of(table.to_string()), None);
    }

    #[test]
    fn test_values_are_written_as_jinja2_writes_them() {
        for (expression, expected) in [
            ("['a', 1.5, true, none]", "['a', 1.5, True, None]"),
            ("{'b': 1, 'a': 2}", "{'b': 1, 'a': 2}"),
            ("(1, 2)", "(1, 2)"),
            ("2.5|round", "2.0"),
            ("7 // -2", "-4"),
            ("\"don't\"|title", "Don't"),
            ("'abc'[2:0:-1]", "cb"),
            ("[1, 'a']|string|upper", "[1, 'A']"),
            ("[1, 'a']|join('-')", "1-a"),
            ("[{'a': 1}, {'a': 2}]|join(', ', attribute='a')", "1, 2"),
            ("[1, 2]|map('string')|join(d='/')", "1/2"),
        ] {
            // Given
            let text = format!("{{{{ {expression} }}}}");

            // When / Then
            assert_eq!(render(&text, &RejectTemplates).text, expected);
        }
    }

    #[test]
    fn test_what_ended_the_process_is_a_value_or_an_error() {
        for (text, expected) in [
            ("{{ ''[::-1] }}{{ [][::-1] }}{{ 'abc'[1:2:-1] }}", "[]"),
            ("{{ 'abc'|slice(2)|list }}", "[['a', 'b'], ['c']]"),
        ] {
            // Given / When / Then
            assert_eq!(render(text, &RejectTemplates).text, expected, "{text}");
        }
        for text in [
            "{{ 3 is divisibleby(0) }}",
            "{{ ([1] * 2 ** 62)[::-1] }}",
            "{{ [1, 2] * 2 ** 63 }}",
        ] {
            // Given / When / Then
            assert!(message_of(text.to_string()).is_some(), "{text}");
        }
    }

    #[test]
    fn test_a_key_to_format_that_is_not_ascii_is_reported() {
        // Given
        let text = "{{ '%(é)s'|format(a=1) }}\n".to_string();

        // When
        let message = message_of(text);

        // Then
        let message = message.expect("the page is refused");
        assert!(message.contains("the key 'é'"), "{message}");
    }

    #[test]
    fn test_nothing_hides_how_deep_a_template_is() {
        let long = "1 if 1 else ".repeat(4_000);
        for text in [
            "{{ 1".to_string() + &"\nor\n1".repeat(20_000) + " }}",
            "{% if 0 %}".to_string() + &"{% elif\n0 %}".repeat(1_000) + "{% endif %}",
            "{% if 0 %}".to_string() + &"{% elif-0 %}".repeat(1_000) + "{% endif %}",
            "{% set a|replace(old=1) %}".repeat(4_000) + &"{% endset %}".repeat(4_000),
            format!("{{{{ {{'a': {{}}}} if 1 else {long} 1 }}}}"),
            format!("{{% raw %}}{{% ' %}}{{% endraw %}}{{{{ {long} 1 }}}}"),
            format!("{{% raw %}}{{%- endraw %}}{{{{ {long} 1 }}}}"),
            format!("{{% raw+%}}{{{{ ' {{% endraw %}}{{{{ {long} 1 }}}}"),
        ] {
            // Given / When
            let start = text[..40].to_string();
            let message = message_of(text).unwrap_or_default();

            // Then
            assert!(message.contains("within each other"), "{start}: {message}");
        }
    }

    #[test]
    fn test_nothing_that_is_accepted_needs_more_stack() {
        let expressions: [fn(usize) -> String; 10] = [
            |times| format!("'a'{}", "|e".repeat(times)),
            |times| format!("x{}", "[0]".repeat(times)),
            |times| format!("x{}", ".k()".repeat(times)),
            |times| format!("1{}", " ~ 1".repeat(times)),
            |times| format!("(1{})", " if 1 else 1".repeat(times)),
            |times| format!("{}1", "-".repeat(times)),
            |times| format!("(1{})", "\nif\n1\nelse\n1".repeat(times)),
            |times| format!("(1{})", "if 1else 1".repeat(times)),
            |times| format!("1{}", "\nis\ndefined".repeat(times)),
            |times| format!("{}1", "not\n".repeat(times)),
        ];
        for blocks in [0, 60, 120] {
            for elifs in [0, 60] {
                for expression in expressions {
                    // Given
                    let page = |times| {
                        let start = "{% if 1 %}".repeat(blocks) + "{% if 0 %}";
                        let conditions = "{% elif 0 %}".repeat(elifs);
                        let end = "{% endif %}".repeat(blocks + 1);
                        format!("{start}{conditions}{{% elif {} %}}{end}", expression(times))
                    };
                    let is_accepted = |times: usize| scan(&page(times)).is_ok();

                    // When — the largest that is accepted, and one more
                    let times = (0..10).rev().fold(0, |times, bit| {
                        let more = times + (1 << bit);
                        if is_accepted(more) { more } else { times }
                    });

                    // Then — nothing of it ends the process
                    message_of(page(times));
                    let message = message_of(page(times + 1)).unwrap_or_default();
                    assert!(message.contains("within each other"), "{message}");
                }
            }
        }
    }
}
