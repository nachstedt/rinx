//! What the attributes written behind or above an element say of it.
//!
//! MyST-Parser hands them on in `copy_attributes`, by a list for each kind of
//! element, and leaves out without a word what is not on it. Here that is
//! reported, as is a value that no such attribute takes.
//!
//! Nothing gets on the page but what an element asks for by name. A handler
//! such as `onclick=` or a `style=` therefore never does, whatever its value.

use std::collections::BTreeSet;
use std::fmt;

use rinx_ast::{
    Diagnostic, DiagnosticCode, Named, Span, TargetName, TokenKind, TokenModifier, TokenModifiers,
};
use rinx_markdown::{Attribute, AttributeName, ZeroBasedSpan};

use super::state::MarkdownState;
use crate::context::ParseCtx;
use crate::directives::read_class_names;
use crate::front_matter::excerpt;

/// The attributes of one element, taken out one by one. What is left at its
/// [`finish`](Self::finish) is reported.
pub(super) struct Attributes<'a> {
    /// The classes, each once, in the order they are written in.
    pub(super) classes: Vec<String>,
    id: Option<&'a Attribute>,
    /// What is neither a class nor the id, in the order it is written in.
    others: Vec<&'a Attribute>,
    /// Where the attributes are written.
    place: &'a dyn Fn(ZeroBasedSpan) -> Option<Span>,
    state: &'a MarkdownState,
}

/// Reports all of `attributes`, for which `element` has no use whatever they are.
/// `place` and `state` are as in [`Attributes::new`].
pub(super) fn refuse_attributes<'a>(
    attributes: impl IntoIterator<Item = &'a Attribute>,
    element: &str,
    place: &dyn Fn(ZeroBasedSpan) -> Option<Span>,
    state: &MarkdownState,
) {
    for unused in attributes {
        state.report(unused_attribute(
            unused,
            format_args!("has no effect on {element}"),
            place,
        ));
    }
}

/// `attribute` as a message quotes it: on one line, and cut short when it is long.
pub(crate) fn quoted_attribute(attribute: &Attribute) -> String {
    excerpt(&attribute.to_string().replace('\n', " ")).into_owned()
}

/// The report that `unused` is so for `reason`.
fn unused_attribute(
    unused: &Attribute,
    reason: fmt::Arguments<'_>,
    place: &dyn Fn(ZeroBasedSpan) -> Option<Span>,
) -> Diagnostic {
    Diagnostic::at(
        DiagnosticCode::AttributeUnused,
        format!("`{}` {reason}", quoted_attribute(unused)),
        place(unused.span),
    )
}

impl<'a> Attributes<'a> {
    pub(super) fn new(
        attributes: impl IntoIterator<Item = &'a Attribute>,
        place: &'a dyn Fn(ZeroBasedSpan) -> Option<Span>,
        state: &'a MarkdownState,
    ) -> Self {
        let mut own = Self {
            classes: Vec::new(),
            id: None,
            others: Vec::new(),
            place,
            state,
        };
        let mut known = BTreeSet::new();
        for attribute in attributes {
            match &attribute.name {
                AttributeName::Class => {
                    let classes = attribute.value.split_whitespace();
                    let new = classes.filter(|class| known.insert(*class));
                    own.classes.extend(new.map(str::to_string));
                }
                AttributeName::Id => {
                    if let Some(replaced) = own.id.replace(attribute) {
                        own.report_replaced(replaced);
                    }
                }
                AttributeName::Key(_) => own.others.push(attribute),
            }
        }
        own
    }

    /// Reads the classes as the option of a directive, for an element that
    /// MyST-Parser hands to one. `written` is what `self` was made of; a class in
    /// it that no name is left of is reported.
    pub(super) fn normalize_classes(&mut self, written: &[Attribute]) {
        for attribute in written {
            if attribute.name == AttributeName::Class
                && let (_, Some(problem)) = read_class_names(&attribute.value)
            {
                self.report_value(attribute, &problem);
            }
        }
        self.classes = read_class_names(&self.classes.join(" ")).0;
    }

    /// The name that the id makes a target of, as `(name)=` does.
    pub(super) fn target(&self, ctx: &ParseCtx<'_>) -> Option<Named<TargetName>> {
        let id = self.id.filter(|id| !id.value.trim().is_empty())?;
        let written = (self.place)(id.value_span);
        ctx.record_token(
            TokenKind::Reference,
            TokenModifiers::NONE.with(TokenModifier::Declaration),
            written,
        );
        let name = TargetName::new(&id.value);
        Some(Named::new(name, ctx.record_name(written)))
    }

    /// Takes out the attribute that is called one of `names`, the last if there
    /// are several.
    pub(super) fn take(&mut self, names: &[&str]) -> Option<&'a Attribute> {
        let is_named = |attribute: &&Attribute| match &attribute.name {
            AttributeName::Key(key) => names.contains(&key.as_str()),
            AttributeName::Id | AttributeName::Class => false,
        };
        let (mut found, others) = std::mem::take(&mut self.others)
            .into_iter()
            .partition::<Vec<_>, _>(is_named);
        self.others = others;
        let last = found.pop();
        for replaced in found {
            self.report_replaced(replaced);
        }
        last
    }

    /// The same, as `read` reads the value. One it reads nothing in is
    /// reported, `takes` saying what it could be.
    pub(super) fn read<T>(
        &mut self,
        names: &[&str],
        takes: &str,
        read: impl FnOnce(&str) -> Option<T>,
    ) -> Option<T> {
        let attribute = self.take(names)?;
        let value = read(&attribute.value);
        if value.is_none() {
            self.report_value(attribute, &format!("it takes {takes}"));
        }
        value
    }

    /// Reports that the value of `attribute` is wrong in the way `message` says.
    pub(super) fn report_value(&self, attribute: &Attribute, message: &str) {
        self.state.report(Diagnostic::at(
            DiagnosticCode::AttributeInvalidValue,
            format!("`{}`: {message}", quoted_attribute(attribute)),
            (self.place)(attribute.span),
        ));
    }

    /// Reports the attributes that `element` had no use for.
    pub(super) fn finish(self, element: &str) {
        for unused in &self.others {
            self.report_unused(unused, format_args!("has no effect on {element}"));
        }
    }

    /// Reports an attribute that another behind it replaces. That one is not
    /// named, as it may be long and replace many.
    fn report_replaced(&self, replaced: &Attribute) {
        self.report_unused(
            replaced,
            format_args!("has no effect, as another follows that sets the same"),
        );
    }

    fn report_unused(&self, unused: &Attribute, reason: fmt::Arguments<'_>) {
        self.state
            .report(unused_attribute(unused, reason, self.place));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_markdown::ZeroBasedPosition;

    /// The attribute `name` with `value`, written at `column`.
    fn attribute(name: AttributeName, value: &str, column: usize) -> Attribute {
        let place = ZeroBasedPosition { line: 0, column };
        let span = ZeroBasedSpan {
            start: place,
            end: place,
        };
        Attribute {
            name,
            value: value.to_string(),
            span,
            value_span: span,
        }
    }

    fn key(name: &str, value: &str, column: usize) -> Attribute {
        attribute(AttributeName::Key(name.to_string()), value, column)
    }

    /// What `use_them` makes of `attributes`, and the messages reported.
    fn used<T>(
        attributes: &[Attribute],
        use_them: impl FnOnce(Attributes<'_>) -> T,
    ) -> (T, Vec<String>) {
        let state = MarkdownState::default();
        let result = use_them(Attributes::new(attributes, &|_| None, &state));
        let messages = state.take_reports().into_iter().map(|found| found.message);
        (result, messages.collect())
    }

    #[test]
    fn test_new_has_each_class_once_and_the_last_id() {
        // Given
        let written = [
            attribute(AttributeName::Class, "a", 0),
            attribute(AttributeName::Id, "b", 1),
            attribute(AttributeName::Class, "c  a\tD", 2),
            attribute(AttributeName::Id, "E f", 3),
        ];

        // When
        let (read, reported) = used(&written, |own| {
            let target = own.target(&ParseCtx::default());
            (own.classes, target.map(|name| name.value().clone()))
        });

        // Then
        let classes = ["a", "c", "D"].map(String::from).to_vec();
        assert_eq!(read, (classes, Some(TargetName::new("e f"))));
        assert_eq!(
            reported,
            ["`#b` has no effect, as another follows that sets the same"]
        );
    }

    #[test]
    fn test_normalize_classes_reports_what_is_no_name() {
        // Given
        let written = [
            attribute(AttributeName::Class, "A_b", 0),
            key("k", "[1]", 1),
            attribute(AttributeName::Class, "[1] c", 2),
        ];

        // When
        let (classes, reported) = used(&written, |mut own| {
            own.normalize_classes(&written);
            own.classes
        });

        // Then
        assert_eq!(classes, ["a-b", "c"]);
        assert_eq!(reported.len(), 1);
        assert!(reported[0].ends_with(": no class name can be made of '[1]'"));
    }

    #[test]
    fn test_target_is_none_without_a_name() {
        // Given
        let blank = [attribute(AttributeName::Id, " ", 0)];

        // When
        let (none, _) = used(&[], |own| own.target(&ParseCtx::default()).is_none());
        let (still_none, _) = used(&blank, |own| own.target(&ParseCtx::default()).is_none());

        // Then
        assert!(none && still_none);
    }

    #[test]
    fn test_take_has_the_last_of_the_names_and_leaves_the_rest() {
        // Given
        let written = [key("a", "1", 0), key("x", "2", 1), key("b", "3", 2)];

        // When
        let (taken, reported) = used(&written, |mut own| {
            let taken = own.take(&["a", "b"]).map(|found| found.value.clone());
            let again = own.take(&["a", "b"]).is_some();
            own.finish("a test");
            (taken, again)
        });

        // Then
        assert_eq!(taken, (Some("3".to_string()), false));
        assert_eq!(
            reported,
            [
                "`a=1` has no effect, as another follows that sets the same",
                "`x=2` has no effect on a test",
            ]
        );
    }

    #[test]
    fn test_quoted_attribute_is_one_short_line() {
        // Given
        let cases = [
            ("a\nb", "k=a b".to_string()),
            (&"é".repeat(70), format!("k={}…", "é".repeat(58))),
        ];

        for (value, expected) in cases {
            // When
            let quoted = quoted_attribute(&key("k", value, 0));

            // Then
            assert_eq!(quoted, expected);
        }
    }

    #[test]
    fn test_read_reports_a_value_that_is_none() {
        // Given
        let written = [key("a", "1", 0), key("b", "x", 1)];
        let number = |text: &str| text.parse::<u8>().ok();

        // When
        let (read, reported) = used(&written, |mut own| {
            ["a", "b", "c"].map(|name| own.read(&[name], "a number", number))
        });

        // Then
        assert_eq!(read, [Some(1), None, None]);
        assert_eq!(reported, ["`b=x`: it takes a number"]);
    }
}
