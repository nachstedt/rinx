//! Evaluating one expression, as Jinja does between `{{` and `}}`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use minijinja::value::{Tuple, ValueKind};
use minijinja::{Environment, Expression, Value};
use serde::{Serialize, Serializer};

use crate::error::TemplateErrorKind;
use crate::expression_limits::{MAX_BYTES, MAX_CHARACTERS, expression_environment, with_factors};
use crate::moment::Moment;
use crate::python_text::python_text;
use crate::python_values::{
    PartialItem, PartialMapping, PartialSequence, SequenceKind, Set, noting_guesses,
};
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

    /// The tuple of `items`.
    #[must_use]
    pub fn tuple(items: Vec<Self>) -> Self {
        let items: Vec<_> = items.into_iter().map(|item| item.0).collect();
        Self(Tuple::from(items).into())
    }

    /// The set of `items`, each of which is there once.
    #[must_use]
    pub fn set(items: Vec<Self>) -> Self {
        let items = items.into_iter().map(|item| item.0).collect();
        Self(Value::from_object(Set(items)))
    }

    /// The mapping of `pairs`, some of whose values are not known, and which may
    /// have others besides if `may_have_more` is set. An expression that depends
    /// on what is not known gives [`ExpressionError::Unread`], if the mapping is
    /// the value of a name or lies in another one of which this is said.
    #[must_use]
    pub fn partial_mapping(pairs: Vec<(Self, Option<Self>)>, may_have_more: bool) -> Self {
        let pairs = pairs.into_iter();
        let pairs = pairs.map(|(key, value)| (key.0, value.map(|value| value.0)));
        Self(Value::from_object(PartialMapping::new(
            pairs,
            may_have_more,
        )))
    }

    /// The sequence of `items`, some of which are not known. An expression that
    /// depends on those gives [`ExpressionError::Unread`], as one that depends on
    /// what is not known of a [`Self::partial_mapping`] does.
    #[must_use]
    pub fn partial_sequence(kind: SequenceKind, items: Vec<SequenceItem>) -> Self {
        let items = items.into_iter().map(|item| match item {
            SequenceItem::Known(value) => PartialItem::Known(value.0),
            SequenceItem::Unknown => PartialItem::Unknown,
            SequenceItem::More => PartialItem::More,
        });
        Self(Value::from_object(PartialSequence::new(
            kind,
            items.collect(),
        )))
    }

    /// The value as a configuration file has it, which knows lists alone and says
    /// nothing of what is not known: a tuple and a set as a list, and a mapping
    /// with the values that are known. `None` for a sequence of which an item is
    /// not known: without it, it would be another one.
    #[must_use]
    pub fn as_data(&self) -> Option<Self> {
        if self.0.downcast_object_ref::<PartialSequence>().is_some() {
            return None;
        }
        if let Some(items) = self.items() {
            let items: Option<_> = items.iter().map(Self::as_data).collect();
            return items.map(Self::list);
        }
        let Some(pairs) = self.pairs() else {
            return Some(self.clone());
        };
        let pairs = pairs.iter();
        let known = pairs.filter_map(|(key, value)| Some((key.as_data()?, value.as_data()?)));
        Some(Self::mapping(known.collect()))
    }

    /// Python's `str()` of it, with `…` for each part that is not known, or
    /// `None` when that is too long.
    #[must_use]
    pub fn to_python_text(&self) -> Option<String> {
        self.as_text()
            .map(str::to_string)
            .or_else(|| text_of(&self.0).ok())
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

    /// The items of the list, tuple or set it is, as far as they are known, or
    /// `None` when it is something else.
    #[must_use]
    pub fn items(&self) -> Option<Vec<Self>> {
        if let Some(partial) = self.0.downcast_object_ref::<PartialSequence>() {
            let known = partial.items().iter().filter_map(|item| match item {
                PartialItem::Known(value) => Some(Self(value.clone())),
                PartialItem::Unknown | PartialItem::More => None,
            });
            return Some(known.collect());
        }
        let is_list = matches!(self.0.kind(), ValueKind::Seq | ValueKind::Iterable);
        is_list.then(|| self.0.try_iter().into_iter().flatten().map(Self).collect())
    }

    /// The keys and values of the mapping it is, as far as they are known, or
    /// `None` when it is something else.
    #[must_use]
    pub fn pairs(&self) -> Option<Vec<(Self, Self)>> {
        if self.0.kind() != ValueKind::Map {
            return None;
        }
        if let Some(partial) = self.0.downcast_object_ref::<PartialMapping>() {
            let known = partial
                .pairs()
                .filter_map(|(key, value)| Some((key, value?)));
            return Some(known.map(|(key, value)| (Self(key), Self(value))).collect());
        }
        let keys = self.0.try_iter().into_iter().flatten();
        let pairs = keys.map(|key| {
            let value = self.0.get_item(&key).unwrap_or_default();
            (Self(key), Self(value))
        });
        Some(pairs.collect())
    }
}

/// One part of a [`TemplateValue::partial_sequence`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SequenceItem {
    /// An item with its value.
    Known(TemplateValue),
    /// One item whose value is not known.
    Unknown,
    /// Any number of items that are not known.
    More,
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

/// What is known of the names whose values are not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnreadValues {
    /// The names that have a value.
    pub names: BTreeSet<String>,
    /// Whether any other name may have one.
    pub may_have_more: bool,
}

impl UnreadValues {
    /// Whether `name`, which has no known value, may have one.
    fn may_have(&self, name: &str) -> bool {
        self.names.contains(name) || (self.may_have_more && !FUNCTIONS.contains(&name))
    }
}

/// Why an expression has no text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpressionError {
    /// It depends on a value that is there and not known ([`UnreadValues`]), so
    /// it need not be wrong.
    Unread,
    /// Something is wrong with it.
    Invalid(TemplateErrorKind),
}

impl From<TemplateErrorKind> for ExpressionError {
    fn from(error: TemplateErrorKind) -> Self {
        Self::Invalid(error)
    }
}

/// Evaluates the expressions of one page.
#[derive(Debug)]
pub struct ExpressionEvaluator {
    environment: Environment<'static>,
    /// All that an expression can name, by name.
    values: BTreeMap<String, Value>,
    /// The same as one value.
    context: Value,
    /// What the names besides these may be.
    unread: UnreadValues,
    /// Whether the last expression asked for a part of a value that is not
    /// known.
    is_guessed: Arc<AtomicBool>,
}

impl ExpressionEvaluator {
    /// For a page about which `page` is known, whose expressions may use
    /// `values`. One called `env` is hidden by Sphinx's environment. A name in
    /// `unread` has one of `values` if it is there too.
    #[must_use]
    pub fn new(
        values: &BTreeMap<String, TemplateValue>,
        unread: UnreadValues,
        page: &PageFacts,
    ) -> Self {
        let is_guessed = Arc::default();
        let mut values: BTreeMap<_, _> = values
            .iter()
            .map(|(name, value)| (name.clone(), noting_guesses(&value.0, &is_guessed)))
            .collect();
        values.insert(ENVIRONMENT.to_string(), page_environment(page));
        Self {
            environment: expression_environment(),
            context: Value::from_pairs(values.iter().map(|(name, value)| (&**name, value.clone()))),
            values,
            unread,
            is_guessed,
        }
    }

    /// The value of `expression`, which is written between `{{` and `}}`.
    ///
    /// The name of a value stands for that value whatever characters it has,
    /// as in MyST-Parser: `foo-bar` is no subtraction then.
    ///
    /// # Errors
    ///
    /// That it depends on what is not known, or what is wrong with it:
    /// [`Syntax`](TemplateErrorKind::Syntax),
    /// [`Undefined`](TemplateErrorKind::Undefined) or
    /// [`Render`](TemplateErrorKind::Render).
    pub fn evaluate(&self, expression: &str) -> Result<EvaluatedExpression, ExpressionError> {
        self.is_guessed.store(false, Ordering::Relaxed);
        let evaluated = self.evaluate_known(expression.trim());
        if self.is_guessed.load(Ordering::Relaxed) {
            return Err(ExpressionError::Unread);
        }
        evaluated
    }

    /// The same, but for what `expression` asks for within a value.
    fn evaluate_known(&self, expression: &str) -> Result<EvaluatedExpression, ExpressionError> {
        if expression == ENVIRONMENT {
            let message = "`env` holds what is known about the page and is no text";
            return Err(TemplateErrorKind::Render(message.to_string()).into());
        }
        if let Some(value) = self.values.get(expression) {
            let names = BTreeSet::from([expression.to_string()]);
            return Ok(EvaluatedExpression {
                text: text_of(value)?,
                names,
            });
        }
        // It need not be a name as Jinja has them.
        if self.unread.names.contains(expression) {
            return Err(ExpressionError::Unread);
        }
        let compiled = self.compile(expression)?;
        let undeclared = |nested| -> BTreeSet<String> {
            let names = compiled.undeclared_variables(nested);
            names.into_iter().collect()
        };
        let names = undeclared(false);
        let is_unread =
            |name: &String| !self.values.contains_key(name) && self.unread.may_have(name);
        if names.iter().any(is_unread) {
            return Err(ExpressionError::Unread);
        }
        let undefined = || {
            let paths = undeclared(true);
            TemplateErrorKind::Undefined(self.what_is_undefined(&names, &paths))
        };
        let value = match compiled.eval(self.context.clone()) {
            Ok(value) if value.is_undefined() => return Err(undefined().into()),
            Ok(value) => value,
            Err(error) => {
                return Err(match kind_of(&error) {
                    TemplateErrorKind::Undefined(_) => undefined(),
                    kind => kind,
                }
                .into());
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
            ("pair", TemplateValue::tuple(vec![text("a"), text("b")])),
            ("set", TemplateValue::set(vec![text("b"), text("a")])),
            ("day", day.into()),
            ("env", text("hidden")),
        ];
        let page = PageFacts {
            docname: "a/b".to_string(),
            metadata: BTreeMap::from([("author".to_string(), "me".to_string())]),
        };
        let values = values.map(|(name, value)| (name.to_string(), value));
        ExpressionEvaluator::new(&values.into(), UnreadValues::default(), &page)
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
            ("pair", "('a', 'b')"),
            ("pair[1]", "b"),
            ("set", "{'b', 'a'}"),
            ("set|sort|join('-') ~ set|length", "a-b2"),
            ("'a' in set", "True"),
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
                Err(ExpressionError::Invalid(
                    TemplateErrorKind::Undefined(message)
                    | TemplateErrorKind::Syntax(message)
                    | TemplateErrorKind::Render(message),
                )) => message,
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
                Err(TemplateErrorKind::Syntax(message).into())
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
    fn test_evaluate_refuses_what_depends_on_a_name_without_a_known_value() {
        // Given
        let names = ["release", "my-name", "known"].map(str::to_string);
        let values = BTreeMap::from([("known".to_string(), "x".into())]);
        let evaluator = |may_have_more| {
            let unread = UnreadValues {
                names: names.clone().into(),
                may_have_more,
            };
            ExpressionEvaluator::new(&values, unread, &PageFacts::default())
        };
        let refusals = |may_have_more| {
            [
                "release",
                " my-name ",
                "'v' ~ release.upper()",
                "release|default('x')",
                "'a' if release is defined else 'b'",
                "other",
                "other|default('x')",
                "known ~ range(2) ~ env.docname",
                "'release'",
                "release +",
            ]
            .map(|expression| {
                evaluator(may_have_more).evaluate(expression).err() == Some(ExpressionError::Unread)
            })
        };

        // When / Then
        let (yes, no) = (true, false);
        assert_eq!(
            refusals(false),
            [yes, yes, yes, yes, yes, no, no, no, no, no]
        );
        assert_eq!(
            refusals(true),
            [yes, yes, yes, yes, yes, yes, yes, no, no, no]
        );
    }

    #[test]
    fn test_evaluate_refuses_what_depends_on_a_part_that_is_not_known() {
        // Given — tables within a table, one of which may have other keys
        let one = || Some(TemplateValue::integer("1"));
        let more = TemplateValue::partial_mapping(vec![("a".into(), one())], true);
        let pairs = vec![
            ("a".into(), one()),
            ("v".into(), None),
            ("more".into(), Some(more)),
        ];
        let values = BTreeMap::from([(
            "t".to_string(),
            TemplateValue::partial_mapping(pairs, false),
        )]);
        let evaluator =
            ExpressionEvaluator::new(&values, UnreadValues::default(), &PageFacts::default());

        for (expression, expected) in [
            ("t.a", Some("1")),
            ("t['a'] + 1", Some("2")),
            ("t.more.a", Some("1")),
            ("t|length", Some("3")),
            ("t|list", Some("['a', 'v', 'more']")),
            ("t", None),
            ("t.v", None),
            ("t.v|default('x')", None),
            ("'a' if t.v else 'b'", None),
            ("t|string|length", None),
            ("t.more", None),
            ("t.more.b", None),
            ("t.more|length", None),
            ("'b' in t.more", None),
            ("t.more == {'a': 1}", None),
        ] {
            // When
            let found = evaluator.evaluate(expression);

            // Then
            match expected {
                Some(text) => assert_eq!(found.map(|it| it.text).as_deref(), Ok(text)),
                None => assert_eq!(found, Err(ExpressionError::Unread), "{expression}"),
            }
        }
        // A key that is known not to be there is a mistake.
        assert!(matches!(
            evaluator.evaluate("t.b"),
            Err(ExpressionError::Invalid(TemplateErrorKind::Undefined(_)))
        ));
    }

    #[test]
    fn test_a_value_is_shown_and_written_as_far_as_it_is_known() {
        // Given
        let inner = TemplateValue::partial_mapping(vec![("b".into(), None)], true);
        let pair = TemplateValue::tuple(vec!["x".into(), TemplateValue::set(vec!["y".into()])]);
        let pairs = vec![
            ("a".into(), Some(pair)),
            ("v".into(), None),
            ("in".into(), Some(inner)),
        ];
        let value = TemplateValue::partial_mapping(pairs, false);
        let open = TemplateValue::partial_mapping(vec![], true);

        // When / Then
        assert_eq!(
            value.to_python_text().as_deref(),
            Some("{'a': ('x', {'y'}), 'v': …, 'in': {'b': …, …}}")
        );
        assert_eq!(open.to_python_text().as_deref(), Some("{…}"));
        let list = |item: &str| TemplateValue::list(vec![item.into()]);
        let data = TemplateValue::mapping(vec![
            ("a".into(), TemplateValue::list(vec!["x".into(), list("y")])),
            ("in".into(), TemplateValue::mapping(vec![])),
        ]);
        assert_eq!(value.as_data(), Some(data));
        assert_eq!(
            TemplateValue::from("a").to_python_text().as_deref(),
            Some("a")
        );
    }

    #[test]
    fn test_evaluate_refuses_what_depends_on_an_item_that_is_not_known() {
        // Given
        use SequenceItem::{Known, More, Unknown};
        let known = |text: &str| Known(text.into());
        let partial = TemplateValue::partial_sequence;
        let within = partial(SequenceKind::List, vec![known("x"), Unknown]);
        let values = [
            (
                "l",
                partial(
                    SequenceKind::List,
                    vec![known("a"), Unknown, known("c"), Known(within)],
                ),
            ),
            ("m", partial(SequenceKind::List, vec![known("a"), More])),
            ("t", partial(SequenceKind::Tuple, vec![known("a"), Unknown])),
            ("s", partial(SequenceKind::Set, vec![known("a"), Unknown])),
        ];
        let values = values.map(|(name, value)| (name.to_string(), value));
        let evaluator = ExpressionEvaluator::new(
            &values.into(),
            UnreadValues::default(),
            &PageFacts::default(),
        );

        for (expression, expected) in [
            ("l[0]", Some("a")),
            ("l[2]", Some("c")),
            ("l[-2]", Some("c")),
            ("l|first", Some("a")),
            ("l|length", Some("4")),
            ("'a' in l", Some("True")),
            ("l[3][0]", Some("x")),
            ("l", None),
            ("l[1]", None),
            ("l[1]|default('x')", None),
            ("l[3][1]", None),
            ("l[3]", None),
            ("l|join", None),
            ("l + ['b']", None),
            ("'b' in l", None),
            ("l == ['a']", None),
            ("m[0]", Some("a")),
            ("m[1]", None),
            ("m[-1]", None),
            ("m|length", None),
            ("t[0]", Some("a")),
            ("t[:1]", None),
            ("t", None),
            ("s", None),
            ("s|length", None),
        ] {
            // When
            let found = evaluator.evaluate(expression);

            // Then
            match expected {
                Some(text) => {
                    assert_eq!(found.map(|it| it.text).as_deref(), Ok(text), "{expression}");
                }
                None => assert_eq!(found, Err(ExpressionError::Unread), "{expression}"),
            }
        }
        // An index that is known not to be there is a mistake.
        assert!(matches!(
            evaluator.evaluate("l[4]"),
            Err(ExpressionError::Invalid(TemplateErrorKind::Undefined(_)))
        ));
    }

    #[test]
    fn test_a_sequence_is_shown_as_far_as_it_is_known_and_is_no_data() {
        // Given
        let items = vec![
            SequenceItem::Known("a".into()),
            SequenceItem::Unknown,
            SequenceItem::More,
        ];
        let partial = |kind| TemplateValue::partial_sequence(kind, items.clone());
        let list = partial(SequenceKind::List);
        let pairs = vec![
            ("k".into(), Some(list.clone())),
            ("n".into(), Some(true.into())),
        ];

        // When / Then
        for (kind, text) in [
            (SequenceKind::List, "['a', …, …]"),
            (SequenceKind::Tuple, "('a', …, …)"),
            (SequenceKind::Set, "{'a', …, …}"),
        ] {
            assert_eq!(partial(kind).to_python_text().as_deref(), Some(text));
        }
        assert_eq!(list.items(), Some(vec!["a".into()]));
        assert_eq!(list.as_data(), None);
        assert_eq!(TemplateValue::list(vec![list]).as_data(), None);
        assert_eq!(
            TemplateValue::partial_mapping(pairs, false).as_data(),
            Some(TemplateValue::mapping(vec![("n".into(), true.into())]))
        );
    }
}
