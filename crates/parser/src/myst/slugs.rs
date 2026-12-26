//! The slugs of headings, by which links name them: a port of MyST-Parser's
//! `slugs.py`.

use std::collections::{HashMap, HashSet};

use rinx_ast::section_slug;
use rinx_markdown::{Inline, InlineKind};
use unicode_general_category::{GeneralCategory, get_general_category};

use crate::inline::is_name_char;

/// How a heading's text becomes its slug: MyST-Parser's `SLUG_PRESETS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SlugPreset {
    /// As docutils makes the id of a section, so that a heading has the same
    /// anchor in either format.
    Docutils,
    /// As GitHub does.
    #[default]
    Github,
    /// As GitLab does.
    Gitlab,
}

impl SlugPreset {
    /// Every preset, in the order of their names.
    pub const ALL: [Self; 3] = [Self::Docutils, Self::Github, Self::Gitlab];

    /// The name a configuration has for it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Docutils => "docutils",
            Self::Github => "github",
            Self::Gitlab => "gitlab",
        }
    }

    /// The preset called `name`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|preset| preset.name() == name)
    }

    /// The slug of a heading whose text is `title`, empty when nothing of it is
    /// left.
    #[must_use]
    pub fn slug(self, title: &str) -> String {
        match self {
            Self::Docutils => section_slug(title),
            Self::Github => github_slug(title),
            Self::Gitlab => gitlab_slug(title),
        }
    }
}

/// `github_slugify`. Whitespace at an end is not stripped there either.
fn github_slug(title: &str) -> String {
    let is_kept = |c: &char| is_word_char(*c) || *c == '-' || ('\u{4e00}'..='\u{9fff}').contains(c);
    let lowered = title.to_lowercase().replace(' ', "-");
    lowered.chars().filter(is_kept).collect()
}

/// `gitlab_slugify`.
fn gitlab_slug(title: &str) -> String {
    let mut slug = String::with_capacity(title.len());
    for character in title.trim().to_lowercase().chars() {
        if matches!(character, '-' | ' ') {
            if !slug.ends_with('-') {
                slug.push('-');
            }
        } else if is_word_char(character) {
            slug.push(character);
        }
    }
    let is_digit = |c| get_general_category(c) == GeneralCategory::DecimalNumber;
    if !slug.is_empty() && slug.chars().all(is_digit) {
        slug.insert_str(0, "anchor-");
    }
    slug
}

/// Whether Python's `\w` matches `character`.
fn is_word_char(character: char) -> bool {
    character == '_' || is_name_char(character)
}

/// The slugs one document has given out.
///
/// They are kept apart from the ids of the page: a link finds a heading by its
/// slug whether or not an element has that id.
#[derive(Debug, Default)]
pub(super) struct SlugNumbers {
    used: HashSet<String>,
    /// The next number to try for each slug, or many headings of one text would
    /// take quadratic time.
    next: HashMap<String, usize>,
}

impl SlugNumbers {
    /// `slug` while no heading has it, else with the first free of `-1`, `-2`
    /// and so on. An empty one stays empty: its heading has no slug.
    pub(super) fn number(&mut self, slug: String) -> String {
        if slug.is_empty() || self.used.insert(slug.clone()) {
            return slug;
        }
        let Self { used, next } = self;
        let number = next.entry(slug.clone()).or_insert(1);
        loop {
            let numbered = format!("{slug}-{number}");
            *number += 1;
            if used.insert(numbered.clone()) {
                return numbered;
            }
        }
    }
}

/// The text of a heading a slug is made of: `compute_unique_slug`'s. Emphasis
/// and links count with what they hold, but math, roles, images and HTML do not,
/// nor does a line ending.
pub(super) fn slug_text(markup: &[Inline]) -> String {
    let mut text = String::new();
    push_slug_text(markup, &mut text);
    text
}

/// Adds the text of `markup` to `text`.
fn push_slug_text(markup: &[Inline], text: &mut String) {
    for inline in markup {
        match &inline.kind {
            InlineKind::Text(plain) => text.push_str(plain),
            InlineKind::Escaped(character) => text.push(*character),
            InlineKind::Entity(plain) => text.push_str(plain),
            InlineKind::Typeset(sign) => text.push_str(sign),
            InlineKind::Code(code) => text.push_str(&code.content),
            InlineKind::Emphasis(content)
            | InlineKind::Strong(content)
            | InlineKind::Strikethrough(content) => {
                push_slug_text(content, text);
            }
            InlineKind::Span(span) => push_slug_text(&span.content, text),
            InlineKind::Link(link) => push_slug_text(&link.content, text),
            InlineKind::Autolink(autolink) => text.push_str(&autolink.text()),
            InlineKind::Image(_)
            | InlineKind::Math(_)
            | InlineKind::Substitution(_)
            | InlineKind::Role(_)
            | InlineKind::FootnoteReference(_)
            | InlineKind::Html(_)
            | InlineKind::SoftBreak
            | InlineKind::HardBreak => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_markdown::{Feature, LinkDefinitions, Options, Syntax, Text, parse_inline};
    use serde_json::Value;

    /// The rows of the list `name` in MyST-Parser's own test data, each its
    /// field for each of `fields`.
    fn rows<const N: usize>(name: &str, fields: [&str; N]) -> Vec<[Value; N]> {
        let data: Value = serde_json::from_str(include_str!("../../tests/myst/slugs.json"))
            .expect("valid test data");
        let rows = data[name].as_array().expect("a list").iter();
        rows.map(|row| fields.map(|field| row[field].clone()))
            .collect()
    }

    /// `value`, which is a string.
    fn text(value: &Value) -> &str {
        value.as_str().expect("a string")
    }

    #[test]
    fn test_the_slugs_of_each_preset_are_myst_parsers() {
        // Given
        let rows = rows("slugify", ["preset", "input", "expected"]);
        assert!(rows.len() > 20, "{}", rows.len());

        for [preset, input, expected] in &rows {
            // When
            let preset = SlugPreset::from_name(text(preset)).expect("a known preset");
            let slug = preset.slug(text(input));

            // Then
            assert_eq!(slug, text(expected), "{preset:?} of {input}");
        }
    }

    #[test]
    fn test_a_slug_is_numbered_as_in_myst_parser() {
        for [existing, slug, expected] in rows("unique", ["existing", "slug", "expected"]) {
            // Given
            let existing = existing.as_array().expect("a list");
            let mut numbers = SlugNumbers::default();
            numbers
                .used
                .extend(existing.iter().map(|used| text(used).to_string()));

            // When / Then
            assert_eq!(numbers.number(text(&slug).to_string()), text(&expected));
        }
    }

    #[test]
    fn test_a_number_is_free_among_all_slugs() {
        // Given
        let mut numbers = SlugNumbers::default();
        let slugs = ["a", "a", "a-1", "a", "a-1", "", ""];

        // When
        let numbered = slugs.map(|slug| numbers.number(slug.to_string()));

        // Then
        assert_eq!(numbered, ["a", "a-1", "a-1-1", "a-2", "a-1-2", "", ""]);
    }

    #[test]
    fn test_github_keeps_what_python_calls_a_word_character() {
        // Given / When / Then
        assert_eq!(github_slug(" a_b\u{301}\t²-"), "-a_b²-");
        assert_eq!(gitlab_slug("a - ½"), "a-½");
        assert_eq!(gitlab_slug("٣1"), "anchor-٣1");
    }

    #[test]
    fn test_from_name_reads_the_names() {
        // Given / When / Then
        for preset in SlugPreset::ALL {
            assert_eq!(SlugPreset::from_name(preset.name()), Some(preset));
        }
        assert_eq!(SlugPreset::from_name("GitHub"), None);
    }

    #[test]
    fn test_slug_text_is_the_text_and_code_at_any_depth() {
        // Given — what MyST-Parser 5.2.1 makes of the same heading
        let source = "a *b c* [d `e`](https://x.y) <https://z.y> ![f](g.png) &amp; \\* {ref}`h`";

        // When
        let markup = parse_inline(
            &Text::of(source),
            &LinkDefinitions::default(),
            &Options::myst(8),
        );

        // Then
        assert_eq!(slug_text(&markup.nodes), "a b c d e https://z.y  & * ");
    }

    #[test]
    fn test_slug_text_has_the_signs_put_for_characters() {
        // Given
        let options = Options {
            syntax: Syntax::MYST.with(Feature::Replacements),
            ..Options::myst(8)
        };

        // When
        let markup = parse_inline(&Text::of("a...(c)"), &LinkDefinitions::default(), &options);

        // Then
        assert_eq!(slug_text(&markup.nodes), "a…©");
    }
}
