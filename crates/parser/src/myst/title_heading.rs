//! The `title` in front matter as the first heading of the page
//! (`title_to_header`).

use rinx_ast::Node;
use rinx_markdown::{Text, ZeroBasedPosition};

use super::blocks::{Lowering, parse_markdown_blocks};
use super::front_matter::place_in;
use crate::context::ParseCtx;
use crate::front_matter::{YamlMapping, YamlNode, YamlValue};

/// The key in front matter that holds the title.
pub(super) const TITLE_KEY: &str = "title";

/// What makes a title of the text behind it.
const MARKER: &str = "# ";

impl Lowering<'_, '_> {
    /// The heading that the title in `mapping` makes, whose text is `text` and
    /// which is written in `content`. A title of several lines has paragraphs
    /// below the heading, as in MyST-Parser, which reads it as Markdown too.
    pub(super) fn title_heading(
        &mut self,
        text: &str,
        mapping: &YamlMapping,
        content: &Text,
        ctx: &ParseCtx<'_>,
    ) -> Vec<Node> {
        let mut pairs = mapping.pairs().iter();
        let is_title =
            |key: &YamlValue| matches!(key, YamlValue::Text(name) if **name == *TITLE_KEY);
        let Some((_, title)) = pairs.find(|(key, _)| is_title(&key.value)) else {
            return Vec::new();
        };
        if is_false(&title.value) {
            return Vec::new();
        }
        let ctx = if let Some(at) = place_of_title(text, title, content) {
            ctx.nested(at.line, at.column.saturating_sub(MARKER.len()))
        } else {
            // Its text is written otherwise than it reads.
            let at = place_in(content, title.start).unwrap_or(title.start);
            ctx.pinned(at.line, at.column)
        };
        let text = format!("{MARKER}{text}");
        let lines: Vec<&str> = text.split('\n').collect();
        parse_markdown_blocks(&lines, self.section_levels, self.diagnostics, &ctx)
    }
}

/// Whether Python takes `value` for `False` in a condition.
fn is_false(value: &YamlValue) -> bool {
    match value {
        YamlValue::Null => true,
        YamlValue::Bool(flag) => !flag,
        YamlValue::Int(number) => number == "0",
        YamlValue::Float(number) => *number == 0.0,
        YamlValue::Text(text) => text.is_empty(),
        YamlValue::List(items) | YamlValue::Set(items) => items.items().is_empty(),
        YamlValue::Mapping(mapping) => mapping.pairs().is_empty(),
        YamlValue::Date(_) | YamlValue::DateTime(_) | YamlValue::Recursive => false,
    }
}

/// Where in the text being lowered `text`, that of `title`, starts, if it is
/// written on one line of `content` as it reads.
fn place_of_title(text: &str, title: &YamlNode, content: &Text) -> Option<ZeroBasedPosition> {
    let line = content.lines().get(title.start.line)?.slice;
    let (from, _) = line.text.char_indices().nth(title.start.column)?;
    let found = from + line.text[from..].find(text)?;
    Some(ZeroBasedPosition {
        line: line.line,
        column: line.column + line.text[..found].chars().count(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::front_matter::{read_yaml, scalar_text};
    use crate::myst::test_support::reported_with;
    use crate::{load_parser_config, parse};
    use rinx_ast::{Position, inline_plain_text};

    /// The headings of a page starting with `front_matter`, each with its
    /// level, slug and line, and the number of other nodes.
    fn page(front_matter: &str) -> (Vec<(u8, String, Option<u32>)>, usize) {
        let config = load_parser_config("[myst]\ntitle_to_header = true\nheading_anchors = 2\n");
        let config = config.expect("valid");
        let ctx = ParseCtx::default().with_parser_config(&config);
        let parsed = parse("a.md", &format!("---\n{front_matter}\n---\n\n## b\n"), &ctx);
        let headings: Vec<_> = parsed
            .document
            .nodes
            .iter()
            .filter_map(|node| match node {
                Node::Heading {
                    level, text, block, ..
                } => {
                    let line = block.and_then(|block| parsed.source_map.block_lines(block));
                    let line = line.map(|span| span.start.line);
                    Some((*level, inline_plain_text(text), line))
                }
                _ => None,
            })
            .collect();
        let others = parsed.document.nodes.len() - headings.len();
        (headings, others)
    }

    #[test]
    fn test_the_title_is_the_first_heading() {
        // Given
        let heading = |level, text: &str, line| (level, text.to_string(), line);

        // When
        let plain = page("a: 1\ntitle: The *title*");
        let folded = page("title: a\n  c");
        let lines = page("title: |\n  a\n\n  c");

        // Then
        let below = |line| heading(2, "b", Some(line));
        assert_eq!(plain, (vec![heading(1, "The title", Some(3)), below(6)], 0));
        assert_eq!(folded, (vec![heading(1, "a c", Some(2)), below(6)], 0));
        assert_eq!(lines, (vec![heading(1, "a", Some(2)), below(8)], 1));
    }

    #[test]
    fn test_there_is_no_heading_without_a_title() {
        for front_matter in ["a: b", "title:", "title: false", "Title: a", "title: ''"] {
            // Given / When
            let (headings, others) = page(front_matter);

            // Then
            assert_eq!((headings.len(), others), (1, 0), "{front_matter}");
        }
    }

    #[test]
    fn test_what_is_wrong_in_a_title_is_reported_at_its_place() {
        // Given
        let settings = "myst:\n  title_to_header: true\n";

        // When
        let found = reported_with(&format!("---\n{settings}title: \"é [a](file:b)\"\n---\n"));

        // Then
        let [(code, position)] = &found[..] else {
            panic!("one report: {found:?}");
        };
        assert_eq!(*code, "link.refused-destination");
        assert_eq!(*position, Some(Position::new(4, 15)));
    }

    #[test]
    fn test_what_is_wrong_in_a_title_written_otherwise_is_reported_where_it_starts() {
        // Given
        let titles = [
            (r#""a \"[b](file:c)\"""#, 4, 8),
            (">\n  a\n\n  b [b](file:c)", 4, 8),
            ("|\n  - a\n\n    [b](file:c)", 4, 8),
            ("\n  a\n  [b](file:c)", 5, 3),
        ];

        for (title, line, column) in titles {
            // When
            let found = reported_with(&format!(
                "---\nmyst:\n  title_to_header: true\ntitle: {title}\n---\n"
            ));

            // Then
            let place = Some(Position::new(line, column));
            assert_eq!(found, [("link.refused-destination", place)], "{title}");
        }
    }

    #[test]
    fn test_a_title_that_stands_for_too_much_is_no_heading() {
        // Given — ten times ten times … a letter
        let levels = (1..10).map(|level| {
            let aliases = vec![format!("*a{}", level - 1); 10].join(", ");
            format!("a{level}: &a{level} [{aliases}]\n")
        });
        let levels: String = levels.collect();
        let settings = "myst: {title_to_header: true}";

        // When
        let found = reported_with(&format!(
            "---\na0: &a0 [x]\n{levels}title: *a9\n{settings}\n---\n"
        ));

        // Then
        let place = Some(Position::new(12, 1));
        assert_eq!(found.last(), Some(&("front-matter.dropped", place)));
    }

    #[test]
    fn test_is_false_is_what_python_takes_for_it() {
        // Given
        let value = |text: &str| read_yaml(text).expect("valid YAML").value;

        // When / Then
        for text in ["~", "false", "0", "0.0", "''", "[]", "{}", "!!set {}"] {
            assert!(is_false(&value(text)), "{text}");
        }
        for text in ["true", "1", "0.5", "a", "[0]", "{a: }", "2000-01-01"] {
            assert!(!is_false(&value(text)), "{text}");
        }
    }

    #[test]
    fn test_place_of_title_is_none_when_it_reads_otherwise() {
        // Given
        let place = |source: &str| {
            let text = Text::of(source);
            let node = read_yaml(source).expect("valid YAML");
            let title = scalar_text(&node.value).expect("a text");
            place_of_title(&title, &node, &text)
        };

        // When / Then
        let at = |line, column| Some(ZeroBasedPosition { line, column });
        assert_eq!(place("'é a' # b"), at(0, 1));
        assert_eq!(place("a\n  b"), None);
        assert_eq!(place("\"a\\tb\""), None);
    }
}
