//! Which listings of the inventories a Markdown link means:
//! `inv:key:domain:type#name`.

use std::fmt::{self, Write as _};

use serde::{Deserialize, Serialize};

/// What an `inv:` link asks for. A part that is not written matches everything;
/// in each, a `*` stands for any text and `\*` for a `*`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct InventoryFilter {
    /// The name this site gives the inventory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inventory: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    domain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    object_type: Option<String>,
    name: String,
}

impl InventoryFilter {
    /// The filter of the link `inv:parts#name`, where `parts` are up to three,
    /// with a `:` between them. MyST-Parser ignores further ones too, and an
    /// empty part among others matches nothing.
    #[must_use]
    pub fn new(parts: &str, name: &str) -> Self {
        let mut parts = parts
            .split(':')
            .filter(|_| !parts.is_empty())
            .map(str::to_string);
        Self {
            inventory: parts.next(),
            domain: parts.next(),
            object_type: parts.next(),
            name: name.to_string(),
        }
    }

    /// The filter that finds what `inventory` lists as `entry_type` under
    /// `name`, for a message to propose.
    #[must_use]
    pub fn for_listing(inventory: &str, entry_type: &str, name: &str) -> Self {
        let (domain, object_type) = entry_type.split_once(':').unwrap_or((entry_type, ""));
        Self {
            inventory: Some(escape(inventory, &['#'])),
            domain: Some(escape(domain, &['#'])),
            // Only `rst:directive:option` of Sphinx's types has a second `:`.
            object_type: Some(escape(object_type, &['#', ':'])),
            name: escape(name, &[]),
        }
    }

    /// The destination of the link that asks for this, as it is written in a
    /// Markdown file: with each character encoded that would end it or change
    /// its meaning there.
    #[must_use]
    pub fn destination(&self) -> String {
        let text = self.to_string();
        let mut written = String::with_capacity(text.len());
        for (at, character) in text.char_indices() {
            match character {
                // The `;` of a character reference, as in `&lt;`.
                '&' if text[at..].contains(';') => written.push_str(r"\&"),
                '\\' | '<' | '>' | '(' | ')' | '"' | '`' => percent_encode(character, &mut written),
                _ if character.is_whitespace() || character.is_control() => {
                    percent_encode(character, &mut written);
                }
                _ => written.push(character),
            }
        }
        written
    }

    /// This filter, ready to compare many listings with.
    #[must_use]
    pub fn matcher(&self) -> InventoryMatcher {
        let pattern = |part: &Option<String>| part.as_deref().map(Pattern::new);
        InventoryMatcher {
            inventory: pattern(&self.inventory),
            domain: pattern(&self.domain),
            object_type: pattern(&self.object_type),
            name: Pattern::new(&self.name),
        }
    }
}

impl fmt::Display for InventoryFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("inv")?;
        for part in [&self.inventory, &self.domain, &self.object_type]
            .into_iter()
            .flatten()
        {
            write!(f, ":{part}")?;
        }
        if self.inventory.is_none() {
            f.write_str(":")?;
        }
        write!(f, "#{}", self.name)
    }
}

/// `text` as a pattern that matches just that — but for the characters of
/// `separators`, which cannot be written there, and for `%`, which reaches a
/// filter from no link: any text matches in their place.
fn escape(text: &str, separators: &[char]) -> String {
    let unwritable = |character: char| character == '%' || separators.contains(&character);
    text.replace('*', "\\*").replace(unwritable, "*")
}

/// Adds the percent-encoding of `character` to `written`.
fn percent_encode(character: char, written: &mut String) {
    for byte in character.encode_utf8(&mut [0; 4]).bytes() {
        // Writing to a String never fails.
        let _ = write!(written, "%{byte:02X}");
    }
}

/// An [`InventoryFilter`] whose patterns are read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryMatcher {
    inventory: Option<Pattern>,
    domain: Option<Pattern>,
    object_type: Option<Pattern>,
    name: Pattern,
}

impl InventoryMatcher {
    /// Whether the inventory called `name` is meant.
    #[must_use]
    pub fn matches_inventory(&self, name: &str) -> bool {
        matches_part(self.inventory.as_ref(), name)
    }

    /// Whether listings of `entry_type`, such as `py:function`, are meant. Its
    /// domain ends at the first `:`.
    #[must_use]
    pub fn matches_type(&self, entry_type: &str) -> bool {
        let (domain, object_type) = entry_type.split_once(':').unwrap_or((entry_type, ""));
        matches_part(self.domain.as_ref(), domain)
            && matches_part(self.object_type.as_ref(), object_type)
    }

    /// The one inventory this asks for, or `None` when it may be any or there is
    /// a wildcard in its name.
    #[must_use]
    pub fn literal_inventory(&self) -> Option<&str> {
        self.inventory.as_ref()?.literal()
    }

    /// The one name this asks for, or `None` when a wildcard stands in it.
    #[must_use]
    pub fn literal_name(&self) -> Option<&str> {
        self.name.literal()
    }

    /// Whether a listing called `name` is meant.
    #[must_use]
    pub fn matches_name(&self, name: &str) -> bool {
        self.name.matches(name)
    }
}

/// Whether `pattern`, if there is one, matches `text`.
fn matches_part(pattern: Option<&Pattern>, text: &str) -> bool {
    pattern.is_none_or(|pattern| pattern.matches(text))
}

/// A text with wildcards: the pieces between them, the `*` of `\*` among them.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pattern {
    /// Never empty: a text without a wildcard is one piece.
    pieces: Vec<String>,
}

impl Pattern {
    /// The pattern written as `written`.
    fn new(written: &str) -> Self {
        let mut pieces = vec![];
        let mut piece = String::new();
        let mut rest = written.chars().peekable();
        while let Some(character) = rest.next() {
            match character {
                '\\' if rest.next_if_eq(&'*').is_some() => piece.push('*'),
                '*' => pieces.push(std::mem::take(&mut piece)),
                _ => piece.push(character),
            }
        }
        pieces.push(piece);
        Self { pieces }
    }

    /// The only text this matches, or `None` when there is a wildcard.
    fn literal(&self) -> Option<&str> {
        match self.pieces.as_slice() {
            [only] => Some(only),
            _ => None,
        }
    }

    /// Whether this matches the whole of `text`.
    ///
    /// Takes each piece where it occurs first, which leaves the most for the
    /// next ones, so nothing is tried twice.
    fn matches(&self, text: &str) -> bool {
        let Some((first, others)) = self.pieces.split_first() else {
            return false;
        };
        let Some((last, middle)) = others.split_last() else {
            return first == text;
        };
        let Some(mut rest) = text.strip_prefix(first.as_str()) else {
            return false;
        };
        for piece in middle {
            let Some((_, after)) = rest.split_once(piece.as_str()) else {
                return false;
            };
            rest = after;
        }
        rest.ends_with(last.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_filter_is_shown_as_it_is_written() {
        // Given
        let cases = [
            ("", "a", "inv:#a"),
            ("key", "a", "inv:key#a"),
            ("key:py", "a*", "inv:key:py#a*"),
            ("*:std:label", r"\*", r"inv:*:std:label#\*"),
            ("k:d:t:more", "a", "inv:k:d:t#a"),
        ];

        // When / Then
        for (parts, name, shown) in cases {
            assert_eq!(InventoryFilter::new(parts, name).to_string(), shown);
        }
    }

    #[test]
    fn test_a_part_that_is_not_written_matches_everything() {
        // Given
        let anything = InventoryFilter::new("", "f").matcher();
        let any_type = InventoryFilter::new("key", "f").matcher();
        let nothing = InventoryFilter::new(":std", "f").matcher();

        // When / Then
        assert!(anything.matches_inventory("key") && anything.matches_type("py:function"));
        assert!(any_type.matches_inventory("key") && any_type.matches_type("py:function"));
        assert!(!any_type.matches_inventory("key2"));
        assert!(!nothing.matches_inventory("key"));
    }

    #[test]
    fn test_a_type_is_split_at_its_first_colon() {
        // Given
        let filter = InventoryFilter::new("*:rst:directive:option", "x").matcher();
        let wildcard = InventoryFilter::new("*:rst:directive*", "x").matcher();

        // When / Then
        assert!(filter.matches_type("rst:directive"));
        assert!(!filter.matches_type("rst:directive:option"));
        assert!(wildcard.matches_type("rst:directive:option"));
        assert!(!wildcard.matches_type("py:directive"));
    }

    #[test]
    fn test_a_proposed_filter_finds_exactly_its_listing() {
        // Given
        let filter = InventoryFilter::for_listing("key", "c:member", "a*b");

        // When / Then
        assert_eq!(filter.to_string(), r"inv:key:c:member#a\*b");
        assert_eq!(filter.matcher().literal_name(), Some("a*b"));
        assert!(filter.matcher().matches_name("a*b"));
        assert!(!filter.matcher().matches_name("aXb"));
    }

    #[test]
    fn test_the_destination_for_a_listing_can_be_written_in_a_link() {
        // Given
        let listings = [
            ("c:member", "a*b", "inv:key:c:member#a%5C*b"),
            ("std:label", "My (é)", "inv:key:std:label#My%20%28é%29"),
            ("std:label", "a&lt;", r"inv:key:std:label#a\&lt;"),
            ("std:label", "a&b", "inv:key:std:label#a&b"),
            (
                "rst:directive:option",
                "a:b",
                "inv:key:rst:directive*option#a:b",
            ),
        ];

        for (entry_type, name, expected) in listings {
            // When
            let filter = InventoryFilter::for_listing("key", entry_type, name);

            // Then
            assert_eq!(filter.destination(), expected);
            let matcher = filter.matcher();
            assert!(matcher.matches_type(entry_type) && matcher.matches_name(name));
        }
    }

    #[test]
    fn test_a_listing_is_asked_for_with_a_wildcard_for_what_no_link_can_write() {
        // Given / When
        let filter = InventoryFilter::for_listing("k#y", "std:label", "100%");

        // Then
        assert_eq!(filter.destination(), "inv:k*y:std:label#100*");
        assert!(filter.matcher().matches_inventory("k#y"));
        assert!(filter.matcher().matches_name("100%"));
    }

    #[test]
    fn test_literal_name_is_none_with_a_wildcard() {
        // Given
        let cases = [("a", Some("a")), (r"a\*", Some("a*")), ("a*", None)];

        // When / Then
        for (written, literal) in cases {
            let matcher = InventoryFilter::new("", written).matcher();
            assert_eq!(matcher.literal_name(), literal, "{written}");
        }
    }

    #[test]
    fn test_literal_inventory_is_none_when_it_may_be_several() {
        for (parts, inventory) in [
            ("py", Some("py")),
            ("py:std", Some("py")),
            ("p*", None),
            ("", None),
            ("*", None),
        ] {
            // Given
            let matcher = InventoryFilter::new(parts, "a").matcher();

            // When / Then
            assert_eq!(matcher.literal_inventory(), inventory, "{parts}");
        }
    }

    #[test]
    fn test_a_pattern_matches_the_whole_text() {
        // Given
        let cases = [
            ("abc", "abc", true),
            ("abc", "abcd", false),
            ("", "", true),
            ("", "a", false),
            ("*", "", true),
            ("*", "any", true),
            ("a*", "abc", true),
            ("a*", "ba", false),
            ("*c", "abc", true),
            ("*c", "abcb", false),
            ("a*b*c", "aXbXbXc", true),
            ("a*b*c", "aXcXb", false),
            ("a*a", "a", false),
            ("*ab*ab", "ab", false),
            ("a**b", "ab", true),
            (r"\*", "*", true),
            (r"\*", "a", false),
            (r"a\b*", r"a\bc", true),
        ];

        // When / Then
        for (written, text, matches) in cases {
            assert_eq!(
                Pattern::new(written).matches(text),
                matches,
                "{written} on {text}"
            );
        }
    }
}
