use std::borrow::Cow;

use crate::expr::{Affix, CompareOp, Expr, Operand};
use crate::field_name::FieldName;
use crate::value::{FieldValue, Literal};

/// Whatever a filter is being evaluated against.
///
/// The seam that keeps this crate independent of the index it filters: the
/// renderer implements this over an entity record, and nothing here learns
/// what an entity is. A field the subject does not have is
/// [`FieldValue::Missing`], never an error — one table may span types that
/// declare different attributes, so a filter naming one of them must simply
/// not match the others.
pub trait FilterSubject {
    /// What `name` is worth on this subject, borrowed if the subject holds it.
    fn field(&self, name: &FieldName) -> Cow<'_, FieldValue>;
}

impl Expr {
    /// Whether `subject` satisfies this expression.
    ///
    /// Total: every operator has an answer for every value, including
    /// [`FieldValue::Missing`], so evaluation cannot fail once parsing has
    /// succeeded.
    pub fn matches(&self, subject: &impl FilterSubject) -> bool {
        match self {
            Self::And(left, right) => left.matches(subject) && right.matches(subject),
            Self::Or(left, right) => left.matches(subject) || right.matches(subject),
            Self::Not(inner) => !inner.matches(subject),
            Self::Compare { left, op, right } => {
                let equal = operands_are_equal(left, right, subject);
                match op {
                    CompareOp::Eq => equal,
                    CompareOp::Ne => !equal,
                }
            }
            Self::Contains {
                needle,
                haystack,
                negated,
            } => {
                let found = haystack_contains(needle, haystack, subject);
                found != *negated
            }
            Self::TextAffix { field, affix, text } => {
                has_affix(&subject.field(field), *affix, text)
            }
            Self::IsNone { field, negated } => {
                let missing = *subject.field(field) == FieldValue::Missing;
                missing != *negated
            }
            Self::Truthy(operand) => resolve(operand, subject).is_truthy(),
        }
    }
}

/// An operand's value: a field's, or the constant itself lifted into one.
fn resolve<'a>(operand: &Operand, subject: &'a impl FilterSubject) -> Cow<'a, FieldValue> {
    match operand {
        Operand::Field(name) => subject.field(name),
        Operand::Literal(literal) => Cow::Owned(match literal {
            Literal::Text(text) => FieldValue::Text(text.clone()),
            Literal::Int(number) => FieldValue::Int(*number),
            Literal::Bool(flag) => FieldValue::Bool(*flag),
        }),
    }
}

/// Whether two operands are equal.
///
/// A missing field equals nothing, including another missing field: two
/// entities that both lack a `status` are not thereby "the same status". That
/// is Python's rule for `None == None` inverted deliberately — there, `None`
/// is a value; here it is an absence, and `status == owner` should not match
/// every entity that has neither.
fn operands_are_equal(left: &Operand, right: &Operand, subject: &impl FilterSubject) -> bool {
    match (left, right) {
        (Operand::Field(field), Operand::Literal(literal))
        | (Operand::Literal(literal), Operand::Field(field)) => {
            subject.field(field).equals(literal)
        }
        (Operand::Literal(left), Operand::Literal(right)) => left == right,
        (Operand::Field(left), Operand::Field(right)) => {
            let left = subject.field(left);
            *left != FieldValue::Missing && left == subject.field(right)
        }
    }
}

/// Whether `value` starts or ends with `text`.
///
/// Measured through [`FieldValue::as_text`], the same view
/// [`FieldValue::contains`] takes, so `"F" in id` and `id.startswith("F")`
/// agree about what a non-text field is worth. A list has no text form and a
/// missing value has none, so both are `false` — an entity that lacks the
/// field simply does not match, which is this language's rule everywhere.
fn has_affix(value: &FieldValue, affix: Affix, text: &str) -> bool {
    value.as_text().is_some_and(|value| match affix {
        Affix::Prefix => value.starts_with(text),
        Affix::Suffix => value.ends_with(text),
    })
}

/// Whether `haystack` contains `needle`.
fn haystack_contains(needle: &Operand, haystack: &Operand, subject: &impl FilterSubject) -> bool {
    // The usual needle, read where it stands: this runs once for every entity.
    if let Operand::Literal(Literal::Text(text)) = needle {
        return resolve(haystack, subject).contains(text);
    }
    resolve(needle, subject)
        .as_text()
        .is_some_and(|text| resolve(haystack, subject).contains(&text))
}

#[cfg(test)]
mod tests;
