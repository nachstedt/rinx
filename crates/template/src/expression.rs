//! Evaluating one expression, as Jinja does between `{{` and `}}`.

use std::collections::{BTreeMap, BTreeSet};

use minijinja::value::ValueKind;
use minijinja::{Environment, Expression, Value};
use serde::{Serialize, Serializer};

use crate::error::TemplateErrorKind;
use crate::expression_limits::{MAX_BYTES, MAX_CHARACTERS, expression_environment, with_factors};
use crate::moment::Moment;
use crate::python_text::python_text;
use crate::render::kind_of;

/// The name of what MyST-Parser gives to an expression besides the values: the
/// environment of Sphinx.
const ENVIRONMENT: &str = "env";

/// A value an expression may use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateValue(Value);

impl TemplateValue {
    /// Python's `None`.
    #[must_use]
    pub fn none() -> Self {
        Self(Value::from(()))
    }

    /// The whole number written as `digits`, which stays a text when it has too
    /// many of them.
    #[must_use]
    pub fn integer(digits: &str) -> Self {
        Self(
            digits
                .parse::<i128>()
                .map_or_else(|_| digits.into(), Value::from),
        )
    }

    /// The list of `items`.
    #[must_use]
    pub fn list(items: Vec<Self>) -> Self {
        Self(Value::from_iter(items.into_iter().map(|item| item.0)))
    }

    /// The mapping of `pairs`, in their order.
    #[must_use]
    pub fn mapping(pairs: Vec<(Self, Self)>) -> Self {
        let pairs = pairs.into_iter().map(|(key, value)| (key.0, value.0));
        Self(Value::from_pairs(pairs))
    }

    /// Whether it is Python's `None`.
    #[must_use]
    pub fn is_none(&self) -> bool {
        self.0.is_none()
    }

    /// The text it is, or `None` when it is something else.
    #[must_use]
    pub fn as_text(&self) -> Option<&str> {
        self.0.as_str()
    }

    /// The items of the list it is, or `None` when it is something else.
    #[must_use]
    pub fn items(&self) -> Option<Vec<Self>> {
        let is_list = self.0.kind() == ValueKind::Seq;
        is_list.then(|| self.0.try_iter().into_iter().flatten().map(Self).collect())
    }

    /// The keys and values of the mapping it is, or `None` when it is something
    /// else.
    #[must_use]
    pub fn pairs(&self) -> Option<Vec<(Self, Self)>> {
        if self.0.kind() != ValueKind::Map {
            return None;
        }
        let keys = self.0.try_iter().into_iter().flatten();
        let pairs = keys.map(|key| {
            let value = self.0.get_item(&key).unwrap_or_default();
            (Self(key), Self(value))
        });
        Some(pairs.collect())
    }
}

impl Serialize for TemplateValue {
    /// Writes the value with the types it has, for a file it may be read from
    /// again. What few formats have, such as a date or a whole number of more
    /// than 64 bits, is written as its text.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if let Some(items) = self.items() {
            return serializer.collect_seq(items);
        }
        if let Some(pairs) = self.pairs() {
            return serializer.collect_map(pairs);
        }
        match self.0.kind() {
            ValueKind::None | ValueKind::Undefined => serializer.serialize_none(),
            ValueKind::Bool => serializer.serialize_bool(self.0.is_true()),
            ValueKind::Number if self.0.is_integer() => {
                // MiniJinja keeps whole numbers in 128 bits, which few formats
                // have.
                match i64::try_from(self.0.clone()) {
                    Ok(number) => serializer.serialize_i64(number),
                    Err(_) => serializer.collect_str(&self.0),
                }
            }
            ValueKind::Number => {
                let number = f64::try_from(self.0.clone()).map_err(serde::ser::Error::custom)?;
                serializer.serialize_f64(number)
            }
            _ => serializer.collect_str(&self.0),
        }
    }
}

impl From<bool> for TemplateValue {
    fn from(value: bool) -> Self {
        Self(value.into())
    }
}

impl From<f64> for TemplateValue {
    fn from(value: f64) -> Self {
        Self(value.into())
    }
}

impl From<&str> for TemplateValue {
    fn from(value: &str) -> Self {
        Self(value.into())
    }
}

impl From<Moment> for TemplateValue {
    fn from(value: Moment) -> Self {
        Self(Value::from_object(value))
    }
}

/// The page an expression is on, as far as Sphinx's environment tells of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageFacts {
    /// `env.docname`: the path of the page in the project, without its suffix.
    pub docname: String,
    /// `env.metadata[env.docname]`: the fields at the head of the page.
    pub metadata: BTreeMap<String, String>,
}

/// What an expression gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluatedExpression {
    /// Its value, as Python's `str()` writes it.
    pub text: String,
    /// The names of the values it uses.
    pub names: BTreeSet<String>,
}

/// Evaluates the expressions of one page.
#[derive(Debug)]
pub struct ExpressionEvaluator {
    environment: Environment<'static>,
    /// All that an expression can name, by name.
    values: BTreeMap<String, Value>,
    /// The same as one value.
    context: Value,
}

impl ExpressionEvaluator {
    /// For a page about which `page` is known, whose expressions may use
    /// `values`. One called `env` is hidden by Sphinx's environment.
    #[must_use]
    pub fn new(values: &BTreeMap<String, TemplateValue>, page: &PageFacts) -> Self {
        let mut values: BTreeMap<_, _> = values
            .iter()
            .map(|(name, value)| (name.clone(), value.0.clone()))
            .collect();
        values.insert(ENVIRONMENT.to_string(), page_environment(page));
        Self {
            environment: expression_environment(),
            context: Value::from_pairs(values.iter().map(|(name, value)| (&**name, value.clone()))),
            values,
        }
    }

    /// The value of `expression`, which is written between `{{` and `}}`.
    ///
    /// The name of a value stands for that value whatever characters it has,
    /// as in MyST-Parser: `foo-bar` is no subtraction then.
    ///
    /// # Errors
    ///
    /// What is wrong with it: [`Syntax`](TemplateErrorKind::Syntax),
    /// [`Undefined`](TemplateErrorKind::Undefined) or
    /// [`Render`](TemplateErrorKind::Render).
    pub fn evaluate(&self, expression: &str) -> Result<EvaluatedExpression, TemplateErrorKind> {
        let expression = expression.trim();
        if expression == ENVIRONMENT {
            let message = "`env` holds what is known about the page and is no text";
            return Err(TemplateErrorKind::Render(message.to_string()));
        }
        if let Some(value) = self.values.get(expression) {
            let names = BTreeSet::from([expression.to_string()]);
            return Ok(EvaluatedExpression {
                text: text_of(value)?,
                names,
            });
        }
        let compiled = self.compile(expression)?;
        let undeclared = |nested| -> BTreeSet<String> {
            let names = compiled.undeclared_variables(nested);
            names.into_iter().collect()
        };
        let names = undeclared(false);
        let undefined = || {
            let paths = undeclared(true);
            TemplateErrorKind::Undefined(self.what_is_undefined(&names, &paths))
        };
        let value = match compiled.eval(self.context.clone()) {
            Ok(value) if value.is_undefined() => return Err(undefined()),
            Ok(value) => value,
            Err(error) => {
                return Err(match kind_of(&error) {
                    TemplateErrorKind::Undefined(_) => undefined(),
                    kind => kind,
                });
            }
        };
        let is_value = |name: &String| name != ENVIRONMENT && self.values.contains_key(name);
        Ok(EvaluatedExpression {
            text: text_of(&value)?,
            names: names.into_iter().filter(is_value).collect(),
        })
    }

    /// `expression`, which is not the name of a value, as a syntax tree.
    fn compile(&self, expression: &str) -> Result<Expression<'_, 'static>, TemplateErrorKind> {
        // Next to the braces, these take away whitespace around them.
        let expression = expression.strip_prefix(['-', '+']).unwrap_or(expression);
        let expression = expression.strip_suffix('-').unwrap_or(expression);
        if expression.chars().count() > MAX_CHARACTERS {
            let message = format!("it has more than {MAX_CHARACTERS} characters");
            return Err(TemplateErrorKind::Syntax(message));
        }
        self.environment
            .compile_expression_owned(with_factors(expression).to_string())
            .map_err(|error| kind_of(&error))
    }

    /// Whether `expression` uses one of `names`, none of which is the name of one
    /// of the values, or is one.
    #[must_use]
    pub fn uses_any(&self, expression: &str, names: &BTreeSet<&str>) -> bool {
        let expression = expression.trim();
        let used = |compiled: Expression<'_, '_>| {
            let used = compiled.undeclared_variables(false);
            used.iter().any(|name| names.contains(&**name))
        };
        names.contains(expression) || self.compile(expression).is_ok_and(used)
    }

    /// What is wrong with an expression that uses `names`, and the attributes
    /// in `paths`, one of which is undefined.
    fn what_is_undefined(&self, names: &BTreeSet<String>, paths: &BTreeSet<String>) -> String {
        let is_known = |name: &str| self.values.contains_key(name) || FUNCTIONS.contains(&name);
        if let Some(name) = names.iter().find(|name| !is_known(name)) {
            return format!("'{name}' is undefined");
        }
        let mut of_page = paths.iter().filter_map(|path| {
            let known = path.strip_prefix(ENVIRONMENT)?.strip_prefix('.')?;
            let name = known.split('.').next()?;
            (!PAGE_ATTRIBUTES.contains(&name)).then_some(path)
        });
        if let Some(path) = of_page.next() {
            let known = PAGE_ATTRIBUTES.map(|name| format!("`{ENVIRONMENT}.{name}`"));
            let known = known.join(" and ");
            return format!("'{path}' is undefined, as rinx only has {known}");
        }
        let paths: Vec<_> = paths.iter().filter(|path| path.contains('.')).collect();
        match &paths[..] {
            [path] => format!("'{path}' is undefined"),
            _ => "a value it uses is undefined".to_string(),
        }
    }
}

/// The functions an expression may call without a value of that name.
const FUNCTIONS: [&str; 5] = ["cycler", "dict", "joiner", "namespace", "range"];

/// What [`page_environment`] has.
const PAGE_ATTRIBUTES: [&str; 2] = ["docname", "metadata"];

/// Sphinx's environment, as far as a page may be read by itself.
fn page_environment(page: &PageFacts) -> Value {
    let metadata = page
        .metadata
        .iter()
        .map(|(name, value)| (&**name, &**value));
    let metadata = Value::from_pairs([(&*page.docname, Value::from_pairs(metadata))]);
    Value::from_pairs(
        PAGE_ATTRIBUTES
            .into_iter()
            .zip([Value::from(&*page.docname), metadata]),
    )
}

/// `value` as a text.
fn text_of(value: &Value) -> Result<String, TemplateErrorKind> {
    let too_large = |_| TemplateErrorKind::Render("the value becomes too large".to_string());
    python_text(value, MAX_BYTES).map_err(too_large)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An evaluator with a value of every kind.
    fn evaluator() -> ExpressionEvaluator {
        let text = TemplateValue::from;
        let mapping = TemplateValue::mapping(vec![
            (text("z"), TemplateValue::integer("1")),
            (text("a"), true.into()),
        ]);
        let day = Moment {
            year: 2020,
            month: 1,
            day: 2,
            time: None,
        };
        let values = [
            ("name", text("rinx")),
            ("foo-bar", text("dashed")),
            ("none", TemplateValue::none()),
            ("large", TemplateValue::integer(&"9".repeat(50))),
            ("half", 0.5.into()),
            ("list", TemplateValue::list(vec![text("b"), 1e20.into()])),
            ("map", mapping),
            ("day", day.into()),
            ("env", text("hidden")),
        ];
        let page = PageFacts {
            docname: "a/b".to_string(),
            metadata: BTreeMap::from([("author".to_string(), "me".to_string())]),
        };
        let values = values.map(|(name, value)| (name.to_string(), value));
        ExpressionEvaluator::new(&values.into(), &page)
    }

    #[test]
    fn test_a_value_is_written_with_the_types_it_has() {
        // Given
        let text = TemplateValue::list(vec!["1".into(), TemplateValue::integer("1")]);
        let value = TemplateValue::mapping(vec![
            ("a".into(), 2.0.into()),
            ("b".into(), text),
            (
                "c".into(),
                TemplateValue::list(vec![true.into(), TemplateValue::none()]),
            ),
        ]);

        // When
        let written = serde_json::to_string(&value).expect("a value");

        // Then
        assert_eq!(written, r#"{"a":2.0,"b":["1",1],"c":[true,null]}"#);
    }

    #[test]
    fn test_a_value_gives_back_what_it_was_made_of() {
        // Given
        let (one, two) = (TemplateValue::from("1"), TemplateValue::from("2"));
        let list = TemplateValue::list(vec![one.clone(), two.clone()]);
        let mapping = TemplateValue::mapping(vec![(one.clone(), two.clone())]);

        // When / Then
        assert_eq!(one.as_text(), Some("1"));
        assert_eq!(list.items(), Some(vec![one.clone(), two.clone()]));
        assert_eq!(mapping.pairs(), Some(vec![(one.clone(), two)]));
        assert!(TemplateValue::none().is_none() && !one.is_none());
        assert_eq!((list.as_text(), list.pairs()), (None, None));
        assert_eq!(
            (mapping.items(), one.items(), one.pairs()),
            (None, None, None)
        );
    }

    #[test]
    fn test_evaluate_gives_what_jinja_puts_on_the_page() {
        // Given
        let evaluator = evaluator();
        let nines = "9".repeat(50);

        for (expression, expected) in [
            ("name", "rinx"),
            (" foo-bar ", "dashed"),
            ("none", "None"),
            ("large", &*nines),
            ("half * 3", "1.5"),
            ("list", "['b', 1e+20]"),
            ("list.0", "b"),
            ("list[1]", "1e+20"),
            ("map", "{'z': 1, 'a': True}"),
            ("{'b': (1, 'x'), 'a': (2,)}", "{'b': (1, 'x'), 'a': (2,)}"),
            ("()", "()"),
            ("map.z + 1", "2"),
            ("map|length", "2"),
            ("day", "2020-01-02"),
            ("day.strftime('%b %d, %Y')", "Jan 02, 2020"),
            ("env.docname | upper", "A/B"),
            ("env.metadata[env.docname]['author']", "me"),
            ("'<b>&'", "<b>&"),
            ("'<b>'|e", "&lt;b&gt;"),
            (
                "'[a](https://{}.org)'.format(name)",
                "[a](https://rinx.org)",
            ),
            ("- name -", "rinx"),
            ("'a' if half > 1 else 'b'", "b"),
            ("range(3)|list", "[0, 1, 2]"),
            ("nope|default('x')", "x"),
        ] {
            // When
            let found = evaluator.evaluate(expression).map(|found| found.text);

            // Then
            assert_eq!(found.as_deref(), Ok(expected), "{expression}");
        }
    }

    #[test]
    fn test_evaluate_says_what_is_wrong() {
        // Given
        let evaluator = evaluator();

        for (expression, expected) in [
            ("nope", "'nope' is undefined"),
            ("name ~ b ~ a", "'a' is undefined"),
            ("map.nope", "'map.nope' is undefined"),
            ("name|nope", "nope"),
            ("list[5]", "a value it uses is undefined"),
            (
                "env.srcdir",
                "'env.srcdir' is undefined, as rinx only has `env.docname` and `env.metadata`",
            ),
            (
                "env.config.version",
                "'env.config.version' is undefined, as rinx",
            ),
            ("env", "no text"),
            ("[0] * 10 ** 9", "repeat a list"),
            ("'ab' * 10 ** 9", "too much work"),
            (
                "range(99999)|map('string')|list ~ range(99999)",
                "too much work",
            ),
            ("name +", "unexpected end"),
            ("", "unexpected end"),
            ("name }} {{ name", "unexpected"),
            ("debug()", "debug is unknown"),
            (
                "env.foo ~ env.bar ~ env.baz ~ env.docname",
                "'env.bar' is undefined, as rinx",
            ),
        ] {
            // When
            let message = match evaluator.evaluate(expression) {
                Err(
                    TemplateErrorKind::Undefined(message)
                    | TemplateErrorKind::Syntax(message)
                    | TemplateErrorKind::Render(message),
                ) => message,
                found => panic!("{expression}: {found:?}"),
            };

            // Then
            assert!(message.contains(expected), "{expression}: {message}");
        }
    }

    #[test]
    fn test_evaluate_refuses_an_expression_that_is_too_long() {
        let expressions: [fn(usize) -> String; 8] = [
            |length| "-".repeat(length - 1) + "1",
            |length| "not ".repeat((length - 1) / 4) + "1",
            |length| "1".to_string() + &"+1".repeat((length - 1) / 2),
            |length| "1".to_string() + &"*1".repeat((length - 1) / 2),
            |length| "1".to_string() + &"|e".repeat((length - 1) / 2),
            |length| "map".to_string() + &".k".repeat((length - 3) / 2),
            |length| "''".to_string() + &".a()".repeat((length - 2) / 4),
            |length| "1".to_string() + &" if 1 else 1".repeat((length - 1) / 12),
        ];
        for expression in expressions {
            // Given — as little stack as there is when the language server parses
            let longest = expression(MAX_CHARACTERS);
            let longer = expression(MAX_CHARACTERS + 12);
            let work = move || {
                let evaluator = evaluator();
                // It has a value or not, but does not end the process.
                let _ = evaluator.evaluate(&longest);
                evaluator.evaluate(&longer)
            };
            let thread = std::thread::Builder::new().stack_size(1536 * 1024);

            // When
            let refused = thread.spawn(work).expect("a thread").join();

            // Then
            let message = "it has more than 1000 characters".to_string();
            assert_eq!(
                refused.expect("no panic"),
                Err(TemplateErrorKind::Syntax(message))
            );
        }
    }

    #[test]
    fn test_evaluate_names_the_values_that_are_used() {
        // Given
        let evaluator = evaluator();
        let names = |expression: &str| {
            let found = evaluator.evaluate(expression).expect("a value");
            found.names.into_iter().collect::<Vec<_>>()
        };

        // When / Then — neither functions nor the environment
        assert_eq!(names("foo-bar"), ["foo-bar"]);
        assert_eq!(
            names("name ~ map.z ~ range(2) ~ env.docname"),
            ["map", "name"]
        );
        assert_eq!(names("nope|default(1)"), [""; 0]);
    }

    #[test]
    fn test_uses_any_finds_a_name_in_an_expression_or_as_one() {
        // Given
        let evaluator = ExpressionEvaluator::new(&BTreeMap::new(), &PageFacts::default());
        let names = BTreeSet::from(["release", "my-name"]);

        // When
        let used = [
            "release",
            " my-name ",
            "'v' ~ release.upper()",
            "my",
            "'release'",
            "release +",
        ]
        .map(|expression| evaluator.uses_any(expression, &names));

        // Then
        assert_eq!(used, [true, true, true, false, false, false]);
    }
}
