//! Completing the keys at the top of a page, and the values of its settings.

use std::ops::Range;

use lsp_types::{CompletionItem, CompletionItemKind, CompletionTextEdit, TextEdit};
use rinx_parser::{page_myst_setting_items, page_myst_setting_names, page_myst_setting_values};

/// The keys of front matter that say something to rinx, and what.
const KEYS: [(&str, &str); 4] = [
    (
        "myst",
        "How this page is read: the settings of the [myst] table.",
    ),
    ("orphan", "Whether the page may stand in no toctree."),
    ("no-search", "Leaves the page out of the search."),
    ("title", "The title, a heading with `title_to_header`."),
];

/// What a word being typed in front matter is one of.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    /// The keys of the page.
    Page,
    /// The settings under `myst`.
    Settings,
    /// The values of the setting of this name.
    Value(String),
    /// The items of the setting of this name, a list.
    Items(String),
}

impl Place {
    /// Whether what is typed is a key, which a `:` follows.
    const fn is_key(&self) -> bool {
        matches!(self, Self::Page | Self::Settings)
    }
}

/// A word being typed in front matter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontMatterContext {
    place: Place,
    /// The characters a completion replaces, as 0-based character indices on
    /// the line.
    pub replace: Range<usize>,
    /// Whether the `:` behind a key is written.
    is_closed: bool,
    /// The names written beside it.
    written: Vec<String>,
}

/// The name that the cursor at character index `cursor` is typing on `line`, one
/// of `within`, the lines of the front matter in `lines`.
///
/// YAML with an unfinished key is none, so the keys above it are read off their
/// indentation.
#[must_use]
pub fn front_matter_at(
    lines: &[&str],
    within: &Range<usize>,
    line: usize,
    cursor: usize,
) -> Option<FrontMatterContext> {
    let chars: Vec<char> = lines.get(line)?.chars().collect();
    let cursor = cursor.min(chars.len());
    let is_part = |c: &char| c.is_alphanumeric() || matches!(c, '_' | '-');
    let is_outside = |c: &char| !is_part(c);
    let start = chars[..cursor].iter().rposition(is_outside);
    let mut start = start.map_or(0, |at| at + 1);
    let end = cursor + chars[cursor..].iter().take_while(|c| is_part(c)).count();
    let before: String = chars[..start].iter().collect();
    let content = &lines[within.start..within.end.min(lines.len())];
    let at = line.checked_sub(within.start)?;
    let parents = parents(content, at, indent(lines[line]));
    let parents: Vec<&str> = parents.iter().map(String::as_str).collect();

    let setting = key_of(&before);
    // YAML has a value only behind a blank.
    let value = before.split_once(':').map_or("", |(_, value)| value);
    let is_value = value.starts_with(' ') && value.trim().is_empty();
    let is_flow_list = value.trim_start().starts_with('[') && !value.contains(']');
    let is_block_list = before.trim() == "-" && before.ends_with(' ');
    let place = match parents.as_slice() {
        ["myst"] if is_flow_list => Place::Items(setting?),
        ["myst"] if is_value => Place::Value(setting?),
        ["myst", setting] if is_block_list => Place::Items((*setting).to_string()),
        [] if before.trim().is_empty() => Place::Page,
        ["myst"] if before.trim().is_empty() => Place::Settings,
        _ => return None,
    };
    let written = match place {
        Place::Items(_) if is_flow_list => {
            let others = [&chars[..start], &chars[end..]];
            let words = others.iter().flat_map(|part| part.split(is_outside));
            words.map(|word| word.iter().collect()).collect()
        }
        Place::Items(_) => siblings(content, at)
            .filter_map(|text| text.trim().strip_prefix("- "))
            .map(|name| name.trim().to_string())
            .collect(),
        Place::Page | Place::Settings => siblings(content, at).filter_map(key_of).collect(),
        Place::Value(_) => Vec::new(),
    };
    // A blank page of YAML has the cursor in the indentation of its key.
    if place.is_key() {
        start = start.min(cursor);
    }
    Some(FrontMatterContext {
        place,
        replace: start..end,
        is_closed: chars[end..].iter().find(|c| !c.is_whitespace()) == Some(&':'),
        written,
    })
}

/// How far `line` is indented.
fn indent(line: &str) -> usize {
    line.chars().take_while(|&c| c == ' ').count()
}

/// The key that `line` starts with.
fn key_of(line: &str) -> Option<String> {
    let (key, _) = line.split_once(':')?;
    let key = key.trim();
    (!key.is_empty() && !key.contains(char::is_whitespace)).then(|| key.to_string())
}

/// The keys that line `at` of `content`, indented by `indented`, stands under,
/// the outermost first.
fn parents(content: &[&str], at: usize, indented: usize) -> Vec<String> {
    let mut found = Vec::new();
    // The items of a list may stand as far left as the key above them.
    let is_item = content[at].trim_start().starts_with('-');
    let mut limit = indented + usize::from(is_item);
    for line in content[..at].iter().rev() {
        let own = indent(line);
        let is_key = !line.trim().is_empty() && !line.trim_start().starts_with(['-', '#']);
        if is_key && own < limit {
            limit = own;
            found.extend(key_of(line));
        }
    }
    found.reverse();
    found
}

/// The lines of `content` that are as far in as line `at`, and under the same
/// key, but for that line.
fn siblings<'l>(content: &'l [&'l str], at: usize) -> impl Iterator<Item = &'l str> {
    let indented = indent(content[at]);
    let is_within = move |line: &&&str| line.trim().is_empty() || indent(line) >= indented;
    let above = content[..at].iter().rev().take_while(is_within);
    let below = content[at + 1..].iter().take_while(is_within);
    let is_beside = move |line: &&str| !line.trim().is_empty() && indent(line) == indented;
    above.chain(below).copied().filter(is_beside)
}

/// The items completing `context`, each written over `range`.
#[must_use]
pub fn front_matter_items(
    context: &FrontMatterContext,
    range: lsp_types::Range,
) -> Vec<CompletionItem> {
    let undocumented = |name: &str| (name.to_string(), None);
    let names: Vec<(String, Option<&str>)> = match &context.place {
        Place::Page => KEYS
            .iter()
            .map(|(key, doc)| ((*key).to_string(), Some(*doc)))
            .collect(),
        Place::Settings => page_myst_setting_names().map(undocumented).collect(),
        Place::Value(setting) => page_myst_setting_values(setting)
            .into_iter()
            .map(|value| (value, None))
            .collect(),
        Place::Items(setting) => page_myst_setting_items(setting)
            .into_iter()
            .map(undocumented)
            .collect(),
    };
    names
        .into_iter()
        .filter(|(name, _)| context.written.iter().all(|written| written != name))
        .map(|(name, doc)| {
            let is_key = context.place.is_key() && !context.is_closed;
            let after = match name.as_str() {
                _ if !is_key => "",
                "myst" => ":",
                _ => ": ",
            };
            CompletionItem {
                kind: Some(if context.place.is_key() {
                    CompletionItemKind::PROPERTY
                } else {
                    CompletionItemKind::VALUE
                }),
                detail: doc.map(str::to_string),
                text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                    range,
                    new_text: format!("{name}{after}"),
                })),
                label: name,
                ..CompletionItem::default()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is written for each item at the `¦` of `marked`, front matter without
    /// its dashes.
    fn offered(marked: &str) -> Vec<String> {
        let line = marked[..marked.find('¦').expect("a cursor")]
            .matches('\n')
            .count();
        let text = marked.replacen('¦', "", 1);
        let cursor = marked.lines().nth(line).unwrap();
        let cursor = cursor.chars().position(|c| c == '¦').unwrap();
        let lines: Vec<&str> = text.split('\n').collect();
        front_matter_at(&lines, &(0..lines.len()), line, cursor)
            .map(|context| front_matter_items(&context, lsp_types::Range::default()))
            .unwrap_or_default()
            .into_iter()
            .map(|item| match item.text_edit {
                Some(CompletionTextEdit::Edit(edit)) => edit.new_text,
                other => panic!("no plain edit: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn test_the_keys_of_a_page_are_offered_but_those_it_has() {
        // When / Then
        assert_eq!(
            offered("title: a\nor¦\n"),
            ["myst:", "orphan: ", "no-search: "]
        );
        assert_eq!(
            offered("or¦: true"),
            ["myst", "orphan", "no-search", "title"]
        );
        assert_eq!(
            offered("title : a\nor¦ : true"),
            ["myst", "orphan", "no-search"]
        );
    }

    #[test]
    fn test_the_settings_are_offered_under_myst() {
        // When
        let settings = offered("myst:\n  heading_anchors: 2\n  ¦\n  title_to_header: true\n");

        // Then
        assert!(settings.contains(&"enable_extensions: ".to_string()));
        for written in ["heading_anchors: ", "title_to_header: ", "orphan: "] {
            assert!(!settings.contains(&written.to_string()), "{written}");
        }
    }

    #[test]
    fn test_the_extensions_are_offered_in_either_list() {
        // Given
        let lists = [
            "myst:\n  enable_extensions: [deflist, ¦]",
            "myst:\n  enable_extensions: [\"deflist\", \"co¦\"]",
            "myst:\n  enable_extensions:\n    - deflist\n    - co¦",
            "myst:\n  enable_extensions:\n  - ¦\n  - deflist",
            "myst:\n  enable_extensions : [deflist, ¦]",
            "myst:\n  enable_extensions :\n  - deflist\n  - ¦",
        ];

        for list in lists {
            // When
            let extensions = offered(list);

            // Then
            assert!(extensions.contains(&"colon_fence".to_string()), "{list}");
            assert!(!extensions.contains(&"deflist".to_string()), "{list}");
        }
    }

    #[test]
    fn test_the_fixed_values_of_a_setting_are_offered() {
        // Given
        let flags = ["true", "false"].as_slice();
        let cases = [
            ("myst:\n  title_to_header: ¦", flags),
            ("myst:\n  title_to_header: tr¦ue  # yes", flags),
            ("myst:\n  all_links_external:   f¦\n  a: 1", flags),
            (
                "myst:\n  heading_anchors: ¦",
                &["0", "1", "2", "3", "4", "5", "6", "7"],
            ),
            ("myst :\n  title_to_header : ¦", flags),
            // One a page cannot set, those that are open, and one that is a list.
            ("myst:\n  heading_slug_func: ¦", &[]),
            ("myst:\n  number_code_blocks: ¦", &[]),
            ("myst:\n  enable_extensions: ¦", &[]),
            // Where a value would be none, or no value of the setting.
            ("myst:\n  title_to_header:¦", &[]),
            ("myst:\n  title_to_header: 'tr¦'", &[]),
            ("myst:\n  title_to_header: true ¦", &[]),
            ("title_to_header: ¦", &[]),
        ];

        for (marked, values) in cases {
            // When / Then
            assert_eq!(offered(marked), values, "{marked}");
        }
    }

    #[test]
    fn test_the_rules_that_can_be_disabled_are_offered_in_either_list() {
        for list in [
            "myst:\n  disable_syntax: [table, ¦]",
            "myst:\n  disable_syntax:\n  - table\n  - h¦",
        ] {
            // When
            let rules = offered(list);

            // Then
            assert!(rules.contains(&"html_block".to_string()), "{list}");
            assert!(!rules.contains(&"table".to_string()), "{list}");
            assert!(!rules.contains(&"deflist: ".to_string()), "{list}");
        }
    }

    #[test]
    fn test_a_setting_a_page_cannot_have_is_not_offered() {
        // When
        let settings = offered("myst:\n  h¦");

        // Then
        assert!(settings.contains(&"heading_anchors: ".to_string()));
        assert!(!settings.contains(&"heading_slug_func: ".to_string()));
    }

    #[test]
    fn test_nothing_is_offered_where_the_page_says_something_itself() {
        // Given
        let places = [
            "title: or¦",
            "myst:\n  substitutions:\n    a¦",
            "myst:\n  enable_extensions: [a] ¦",
            "other:\n  a¦",
            "- a¦",
        ];

        for place in places {
            // When / Then
            assert_eq!(offered(place), Vec::<String>::new(), "{place}");
        }
    }
}
