//! The texts that an error block quotes, compared by what they say.
//!
//! What a directive nobody knows holds is kept as text, so markup in it is
//! spelled as its format does: a `.. note::` in one result is a fence in the
//! other. Two such texts are therefore read, each in its own format, and equal
//! when they give the same. That is for the comparison alone. The nodes are
//! dropped, and nothing in the texts is reported.

use std::collections::VecDeque;

use rinx_ast::SourceFormat;
use serde_json::{Map, Value};

use crate::blocks::parse_blocks;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::directives::fence_block::split_fence_options;
use crate::directives::rst_block::split_field_options;
use crate::document_roles::DocumentRoles;
use crate::myst::MarkdownState;
use crate::nesting::limit_inline_texts;
use crate::section_levels::SectionLevels;

use super::comparable_result;
use super::difference::{Difference, difference_of_field, first_difference};

/// The first place where the results `rst` and `myst` differ, or `None` when
/// they are equal. What an error block quotes comes after all else.
///
/// `ctx` is that of the example.
pub(super) fn difference_of_results(
    mut rst: Value,
    mut myst: Value,
    ctx: &ParseCtx<'_>,
) -> Option<Difference> {
    // A list instead of a recursion, as what is quoted may quote again.
    let mut quoted = VecDeque::new();
    take_quoted_texts(&mut rst, &mut myst, 1, &mut quoted);
    let found = first_difference(&rst, &myst);
    if found.is_some() {
        return found;
    }
    while let Some(texts) = quoted.pop_front() {
        if !texts.say_the_same(ctx, &mut quoted) {
            return Some(texts.difference());
        }
    }
    None
}

/// Two different texts that error blocks at the same place of both results
/// quote.
#[derive(Debug, PartialEq, Eq)]
struct QuotedTexts {
    /// What of the directive they are: `argument`, `body` or the name of an
    /// option.
    part: String,
    rst: String,
    myst: String,
    /// How many error blocks they stand in.
    level: usize,
}

/// Moves the texts that error blocks at the same place of `rst` and `myst`
/// quote to `quoted`, at any depth. Equal ones stay.
fn take_quoted_texts(
    rst: &mut Value,
    myst: &mut Value,
    level: usize,
    quoted: &mut VecDeque<QuotedTexts>,
) {
    match (rst, myst) {
        (Value::Array(rst), Value::Array(myst)) => {
            for (rst, myst) in rst.iter_mut().zip(myst) {
                take_quoted_texts(rst, myst, level, quoted);
            }
        }
        (Value::Object(rst), Value::Object(myst)) => {
            for kind in ["Unknown", "Malformed"] {
                if let (Some(Value::Object(rst)), Some(Value::Object(myst))) =
                    (rst.get_mut(kind), myst.get_mut(kind))
                    && rst.get("name") == myst.get("name")
                {
                    quoted.extend(["argument", "body"].into_iter().filter_map(|part| {
                        let (rst, myst) = take_different_texts(rst, myst, part)?;
                        Some(QuotedTexts {
                            part: part.to_string(),
                            rst,
                            myst,
                            level,
                        })
                    }));
                }
            }
            for (name, rst) in rst {
                if let Some(myst) = myst.get_mut(name) {
                    take_quoted_texts(rst, myst, level, quoted);
                }
            }
        }
        _ => {}
    }
}

/// Takes the texts of the field `name` out of both nodes if they differ.
fn take_different_texts(
    rst: &mut Map<String, Value>,
    myst: &mut Map<String, Value>,
    name: &str,
) -> Option<(String, String)> {
    let texts = match (rst.get(name)?, myst.get(name)?) {
        (Value::String(rst), Value::String(myst)) if rst != myst => (rst.clone(), myst.clone()),
        _ => return None,
    };
    rst.remove(name);
    myst.remove(name);
    Some(texts)
}

impl QuotedTexts {
    /// Whether both give the same nodes, if what these quote in turn, which is
    /// added to `quoted`, says the same too.
    fn say_the_same(&self, ctx: &ParseCtx<'_>, quoted: &mut VecDeque<Self>) -> bool {
        let (rst, myst) = if self.part == "body" {
            let (rst_options, rst) = split_field_options(&self.rst);
            let (myst_options, myst) = split_fence_options(&self.myst);
            let names = |options: &[(String, String)]| -> Vec<String> {
                options.iter().map(|(name, _)| name.clone()).collect()
            };
            if names(&rst_options) != names(&myst_options) {
                return false;
            }
            let values = rst_options.into_iter().zip(myst_options);
            quoted.extend(values.filter(|(rst, myst)| rst != myst).map(
                |((name, rst), (_, myst))| Self {
                    part: name,
                    rst,
                    myst,
                    level: self.level,
                },
            ));
            (rst, myst)
        } else {
            (self.rst.clone(), self.myst.clone())
        };
        if rst == myst {
            return true;
        }
        let mut rst = read_quoted_text(&rst, SourceFormat::Rst, self.level, ctx);
        let mut myst = read_quoted_text(&myst, SourceFormat::Markdown, self.level, ctx);
        take_quoted_texts(&mut rst, &mut myst, self.level + 1, quoted);
        rst == myst
    }

    /// The texts themselves, as the difference.
    fn difference(&self) -> Difference {
        let [rst, myst] = [&self.rst, &self.myst].map(|text| Value::String(text.clone()));
        difference_of_field(&self.part, Some(&rst), Some(&myst))
    }
}

/// What `text`, written in `format` inside `level` error blocks, gives when it
/// is read by itself, as a value to compare.
fn read_quoted_text(text: &str, format: SourceFormat, level: usize, ctx: &ParseCtx<'_>) -> Value {
    let roles = DocumentRoles::default();
    let markdown = MarkdownState::default();
    let ctx = ctx.for_quoted_text(format, level, &roles, &markdown);
    let lines: Vec<&str> = text.lines().collect();
    let mut unreported = Diagnostics::default();
    let mut nodes = parse_blocks(&lines, &mut SectionLevels::default(), &mut unreported, &ctx);
    limit_inline_texts(&mut nodes, &mut unreported);
    comparable_result(nodes, format)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn texts(part: &str, rst: &str, myst: &str) -> QuotedTexts {
        QuotedTexts {
            part: part.to_string(),
            rst: rst.to_string(),
            myst: myst.to_string(),
            level: 1,
        }
    }

    #[test]
    fn test_different_texts_are_taken_from_blocks_of_one_name() {
        // Given
        let block = |kind: &str, name: &str, body: &str| json!([{"a": {kind: {"name": name, "argument": "c", "body": body}}}]);
        let mut rst = block("Unknown", "x", "1");
        let mut myst = block("Unknown", "x", "2");
        let mut other_name = block("Unknown", "y", "2");
        let mut other_kind = block("Malformed", "x", "2");

        // When
        let mut quoted = VecDeque::new();
        take_quoted_texts(&mut rst.clone(), &mut other_name, 1, &mut quoted);
        take_quoted_texts(&mut rst.clone(), &mut other_kind, 1, &mut quoted);
        let of_others = quoted.len();
        take_quoted_texts(&mut rst, &mut myst, 1, &mut quoted);

        // Then
        assert_eq!(of_others, 0);
        assert_eq!(quoted, [texts("body", "1", "2")]);
        assert_eq!(
            rst,
            json!([{"a": {"Unknown": {"name": "x", "argument": "c"}}}])
        );
        assert_eq!(rst, myst);
    }

    #[test]
    fn test_take_different_texts_leaves_equal_ones() {
        // Given
        let fields = |text: &str| Map::from_iter([("body".to_string(), json!(text))]);
        let (mut rst, mut same, mut other) = (fields("a"), fields("a"), fields("b"));

        // When / Then
        assert_eq!(take_different_texts(&mut rst, &mut same, "body"), None);
        assert_eq!(take_different_texts(&mut rst, &mut other, "argument"), None);
        assert_eq!(rst.len(), 1);
        assert_eq!(
            take_different_texts(&mut rst, &mut other, "body"),
            Some(("a".to_string(), "b".to_string()))
        );
        assert!(rst.is_empty() && other.is_empty());
    }

    #[test]
    fn test_options_are_no_content_and_compared_one_by_one() {
        // Given
        let ctx = ParseCtx::default();
        let options = texts(
            "body",
            ":a: b\n:c: :d:`e`\n\n*f*",
            ":a: 'b'\n:c: '{d}`e`'\n*f*",
        );
        let other_name = texts("body", ":a: b", ":c: b");

        // When
        let mut quoted = VecDeque::new();
        let same = options.say_the_same(&ctx, &mut quoted);

        // Then
        assert!(same);
        assert_eq!(quoted, [texts("c", ":d:`e`", "{d}`e`")]);
        assert!(quoted[0].say_the_same(&ctx, &mut VecDeque::new()));
        assert!(!other_name.say_the_same(&ctx, &mut quoted));
    }

    #[test]
    fn test_a_difference_quotes_both_texts() {
        // Given / When
        let difference = texts("body", "a", "b").difference();

        // Then
        assert_eq!(difference.first, "`body` \"a\"");
        assert_eq!(difference.second, "`body` \"b\"");
    }

    #[test]
    fn test_read_quoted_text_reads_each_format() {
        // Given
        let ctx = ParseCtx::default();
        let read = |text, format| read_quoted_text(text, format, 1, &ctx);

        // When / Then
        let rst = read(".. note:: :nope:`a`", SourceFormat::Rst);
        assert_eq!(
            rst,
            read("```{note}\n{nope}`a`\n```", SourceFormat::Markdown)
        );
        assert_ne!(
            rst,
            read("```{note}\n{nope}`b`\n```", SourceFormat::Markdown)
        );
    }
}
