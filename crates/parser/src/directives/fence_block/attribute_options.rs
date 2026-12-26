//! Options that a directive has from the attributes above its fence, which
//! `fence_as_directive` allows for: `{#name .class key=value}`.

use std::collections::{BTreeMap, BTreeSet};

use rinx_ast::{Diagnostic, DiagnosticCode};
use rinx_markdown::{Attribute, AttributeName};

use crate::context::ParseCtx;
use crate::directives::options::{OptionLine, ValueJump, ValueLine};
use crate::directives::spec::DirectiveSpec;
use crate::myst::quoted_attribute;

/// An option that attributes set.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct AttributeOption<'a> {
    name: &'a str,
    /// What sets it, of which there is at least one, and more for classes.
    written: Vec<&'a Attribute>,
}

/// An attribute that sets no option.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct UnusedAttribute<'a> {
    attribute: &'a Attribute,
    /// Why it has no effect, to be read after "has no effect".
    reason: String,
}

/// The options that `attributes` set of the directive called `name`, which `spec`
/// is of, and those that set none. The options in `below` are written further
/// down and count more.
pub(super) fn attribute_options<'a>(
    attributes: &[&'a Attribute],
    below: &[OptionLine],
    name: &str,
    spec: &DirectiveSpec<'_>,
) -> (Vec<AttributeOption<'a>>, Vec<UnusedAttribute<'a>>) {
    let mut unused = Vec::new();
    let mut refuse = |attributes: Vec<&'a Attribute>, reason: &str| {
        unused.extend(attributes.into_iter().map(|attribute| UnusedAttribute {
            attribute,
            reason: reason.to_string(),
        }));
    };
    let replaced = ", as another follows that sets the same";
    let mut options: BTreeMap<&str, Vec<&Attribute>> = BTreeMap::new();
    // As in MyST-Parser, an id counts more than a `name=`.
    let is_id = |attribute: &&&Attribute| attribute.name == AttributeName::Id;
    let others = attributes.iter().filter(|attribute| !is_id(attribute));
    for &attribute in others.chain(attributes.iter().filter(is_id)) {
        let written = options
            .entry(spec.canonical_option(option_name(attribute)))
            .or_default();
        if attribute.name != AttributeName::Class {
            refuse(std::mem::take(written), replaced);
        }
        written.push(attribute);
    }
    let below: BTreeSet<&str> = below
        .iter()
        .map(|option| spec.canonical_option(&option.name))
        .collect();
    let mut read = Vec::new();
    for (option, written) in options {
        if below.contains(option) {
            refuse(written, replaced);
        } else if spec.option_spelling(option).is_none() && !spec.accepts_further {
            refuse(written, &format!(" on `{name}`, which has no such option"));
        } else {
            read.push(AttributeOption {
                name: option_name(written[0]),
                written,
            });
        }
    }
    (read, unused)
}

/// The option that `attribute` sets.
fn option_name(attribute: &Attribute) -> &str {
    match &attribute.name {
        AttributeName::Id => "name",
        AttributeName::Class => "class",
        AttributeName::Key(key) => key,
    }
}

/// The words of `line`, each with the characters before it.
fn words_of(line: &str) -> Vec<(usize, &str)> {
    let mut words = Vec::new();
    let mut column = 0;
    for part in line.split(char::is_whitespace) {
        if !part.is_empty() {
            words.push((column, part));
        }
        column += part.chars().count() + 1;
    }
    words
}

impl AttributeOption<'_> {
    /// The option as every reader hands one over, in a block that starts on
    /// `first_line`. Its value is one line, with a space where one ends and
    /// between two classes, each of which is there once.
    pub(super) fn option_line(&self, first_line: usize) -> OptionLine {
        let mut text = String::new();
        let mut starts = Vec::new();
        let mut classes = BTreeSet::new();
        for attribute in &self.written {
            let start = attribute.value_span.start;
            for (index, line) in attribute.value.split('\n').enumerate() {
                let line_index = (start.line + index).saturating_sub(first_line);
                let line_column = if index == 0 { start.column } else { 0 };
                let pieces = if attribute.name == AttributeName::Class {
                    let mut words = words_of(line);
                    words.retain(|(_, class)| classes.insert(*class));
                    words
                } else {
                    vec![(0, line)]
                };
                for (column, piece) in pieces {
                    if !starts.is_empty() {
                        text.push(' ');
                    }
                    starts.push(ValueJump {
                        offset: text.len(),
                        line_index,
                        column: line_column + column,
                    });
                    text.push_str(piece);
                }
            }
        }
        let raw: Vec<String> = {
            let written = self.written.iter();
            written
                .map(|attribute| quoted_attribute(attribute))
                .collect()
        };
        let (first, last) = (self.written[0], self.written[self.written.len() - 1]);
        let start = first.span.start;
        let name_end = match &first.name {
            AttributeName::Key(key) => start.column + key.chars().count(),
            AttributeName::Id | AttributeName::Class => start.column + 1,
        };
        // Without a class in `class=""` there is nothing to start with.
        let (line_index, column) = starts.first().map_or_else(
            || {
                let start = first.value_span.start;
                (start.line.saturating_sub(first_line), start.column)
            },
            |begin| (begin.line_index, begin.column),
        );
        OptionLine {
            name: self.name.to_string(),
            value: text.trim().to_string(),
            raw: raw.join(" "),
            line_index: start.line.saturating_sub(first_line),
            name_columns: start.column..name_end,
            value_lines: vec![ValueLine {
                text,
                line_index,
                column,
                jumps: starts.split_off(starts.len().min(1)),
            }],
            end: (
                last.span.end.line.saturating_sub(first_line),
                last.span.end.column,
            ),
        }
    }
}

impl UnusedAttribute<'_> {
    /// The report of it. `ctx` is the context its place counts in.
    pub(super) fn diagnostic(&self, ctx: &ParseCtx<'_>) -> Diagnostic {
        let Self { attribute, reason } = self;
        let start = ctx.position(attribute.span.start.line, attribute.span.start.column);
        let end = ctx.position(attribute.span.end.line, attribute.span.end.column);
        Diagnostic::at(
            DiagnosticCode::AttributeUnused,
            format!("`{}` has no effect{reason}", quoted_attribute(attribute)),
            start.zip(end).map(|(start, end)| start.to(end)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::directives::spec::directive_spec;
    use rinx_ast::Domain;
    use rinx_markdown::{BlockKind, Feature, Options};

    /// What `use_them` makes of the attributes that `text` starts with.
    fn with_attributes<T>(text: &str, use_them: impl FnOnce(&[&Attribute]) -> T) -> T {
        let mut options = Options::myst(9);
        options.syntax = options.syntax.with(Feature::BlockAttributes);
        let blocks = rinx_markdown::parse(text, &options).blocks;
        let attributes = blocks.iter().filter_map(|block| match &block.kind {
            BlockKind::Attributes(group) => Some(group),
            _ => None,
        });
        use_them(&attributes.flatten().collect::<Vec<_>>())
    }

    /// The options of a figure that `text` sets, each as `name=value`, and what
    /// has no effect. An `alt` is written in the fence.
    fn options(text: &str) -> (Vec<String>, Vec<String>) {
        with_attributes(text, |attributes| {
            let spec = directive_spec("figure", Domain::Py).expect("a directive");
            let mut alt = OptionLine {
                name: "alt".to_string(),
                value: String::new(),
                raw: String::new(),
                line_index: 1,
                name_columns: 0..5,
                value_lines: Vec::new(),
                end: (1, 5),
            };
            alt.move_down(1);
            let (read, unused) = attribute_options(attributes, &[alt], "figure", spec);
            let read = read.iter().map(|option| {
                let line = option.option_line(0);
                format!("{}={}", line.name, line.value)
            });
            let unused = unused.iter();
            let unused = unused.map(|unused| format!("{}{}", unused.attribute, unused.reason));
            (read.collect(), unused.collect())
        })
    }

    #[test]
    fn test_attribute_options_gives_the_id_and_the_classes_their_names() {
        assert_eq!(
            options("{.a #b width=3em}\n{.c}\n"),
            (
                ["class=a c", "name=b", "width=3em"]
                    .map(str::to_string)
                    .to_vec(),
                vec![]
            )
        );
    }

    #[test]
    fn test_attribute_options_says_what_has_no_effect() {
        // Given
        let another = ", as another follows that sets the same";

        // When
        let (read, unused) = options("{#a name=b width=1em}\n{width=2em alt=c d=e}\n");

        // Then
        assert_eq!(read, ["name=a", "width=2em"]);
        assert_eq!(
            unused,
            [
                format!("width=1em{another}"),
                format!("name=b{another}"),
                format!("alt=c{another}"),
                "d=e on `figure`, which has no such option".to_string(),
            ]
        );
    }

    #[test]
    fn test_attribute_options_knows_an_option_by_each_of_its_spellings() {
        with_attributes("{max-items=3}\n", |attributes| {
            // Given — the same option in the fence, spelled otherwise
            let spec = directive_spec("entity-sequence", Domain::Py).expect("a directive");
            let below = OptionLine {
                name: "max_items".to_string(),
                value: "4".to_string(),
                raw: String::new(),
                line_index: 1,
                name_columns: 0..9,
                value_lines: Vec::new(),
                end: (1, 9),
            };

            // When
            let (read, unused) = attribute_options(attributes, &[below], "entity-sequence", spec);

            // Then
            assert_eq!(read, []);
            assert_eq!(unused.len(), 1);
            assert!(unused[0].reason.contains("another follows"));
        });
        with_attributes("{max_items=3 Max-Items=4}\n", |attributes| {
            // When
            let spec = directive_spec("entity-sequence", Domain::Py).expect("a directive");
            let (read, unused) = attribute_options(attributes, &[], "entity-sequence", spec);

            // Then
            assert_eq!((read.len(), unused.len()), (1, 1));
            assert_eq!(read[0].name, "Max-Items");
        });
    }

    #[test]
    fn test_words_of_counts_characters() {
        assert_eq!(words_of("ä  b"), [(0, "ä"), (3, "b")]);
        assert_eq!(words_of(" "), []);
    }

    #[test]
    fn test_option_line_has_each_class_once() {
        // Given / When
        let (read, unused) = options("{.a .a class=\"b a  c\"}\n");

        // Then
        assert_eq!((read, unused), (vec!["class=a b c".to_string()], vec![]));
        assert_eq!(options("{class=\"\"}\n").0, ["class="]);
    }

    #[test]
    fn test_option_line_knows_where_its_parts_stand() {
        // Given
        let text = "{.a width=\"3em\"}\n{.b}\n";

        with_attributes(text, |attributes| {
            let option = |name, written: Vec<usize>| AttributeOption {
                name,
                written: written.iter().map(|&index| attributes[index]).collect(),
            };

            // When
            let classes = option("class", vec![0, 2]).option_line(0);
            let width = option("width", vec![1]).option_line(0);

            // Then
            assert_eq!((classes.name_columns.clone(), classes.end), (1..2, (1, 3)));
            let jump = ValueJump {
                offset: 2,
                line_index: 1,
                column: 2,
            };
            assert_eq!(classes.value_lines[0].jumps, [jump]);
            assert_eq!((width.name_columns.clone(), width.end), (4..9, (0, 15)));
            assert_eq!(width.value_start(), Some((0, 11)));
        });
    }
}
