//! Renders the site-wide general index (`genindex.html`): every
//! [`rinx_index::GenIndexEntry`] grouped alphabetically by primary
//! term, with subentries nested underneath and a jump-nav of the headings at the top —
//! mirroring Sphinx's `genindex.html`, using rinx's own template/CSS
//! system rather than literal DOM/CSS parity with Sphinx's theme.

use crate::config::SiteConfig;
use anyhow::Result;
use rinx_index::{GenIndexEntry, GenIndexRedirect, ProjectIndex};
use std::collections::BTreeMap;
use std::fmt::Write as _;

use unicode_normalization::UnicodeNormalization;

/// One resolved link target for a genindex entry.
struct Location {
    doc_path: String,
    anchor: String,
    main: bool,
}

/// A subentry (`single: primary; subentry`) nested under a primary term.
///
/// A `see:`/`seealso:` redirect is one too, reading `see <target>` with no
/// locations at all — Sphinx files it the same way.
struct SubentryGroup {
    display: String,
    locations: Vec<Location>,
}

/// All occurrences of one primary term, split into locations linked directly
/// from the term itself and locations nested under a subentry.
struct PrimaryGroup {
    display: String,
    /// The heading the term is filed under, if it is not its first letter.
    index_key: Option<String>,
    direct: Vec<Location>,
    /// Keyed by lowercased subentry text, so subentries sort case-insensitively.
    subentries: BTreeMap<String, SubentryGroup>,
}

/// Groups raw `genindex_entries` by (lowercased) primary term, and within
/// each primary, by (lowercased) subentry, then files each redirect as a
/// location-less subentry of its own primary. The first-seen casing of each
/// term is kept for display, and so is the first entry's index key or lack of
/// one, as in Sphinx. Main locations precede the others of their term.
fn group_by_primary(
    entries: &[GenIndexEntry],
    redirects: &[GenIndexRedirect],
) -> BTreeMap<String, PrimaryGroup> {
    let mut groups: BTreeMap<String, PrimaryGroup> = BTreeMap::new();
    for entry in entries {
        let group = primary_group(&mut groups, &entry.primary, entry.index_key.as_deref());
        let location = Location {
            doc_path: entry.doc_path.clone(),
            anchor: entry.anchor.clone(),
            main: entry.main,
        };
        match &entry.subentry {
            None => group.direct.push(location),
            Some(sub) => subentry_group(group, sub).locations.push(location),
        }
    }
    for redirect in redirects {
        let group = primary_group(&mut groups, &redirect.primary, None);
        subentry_group(group, &redirect.subentry_text());
    }
    for group in groups.values_mut() {
        group.direct.sort_by_key(|location| !location.main);
        for sub in group.subentries.values_mut() {
            sub.locations.sort_by_key(|location| !location.main);
        }
    }
    groups
}

/// The group for `primary`, created on first sight with its casing and
/// `index_key`.
fn primary_group<'a>(
    groups: &'a mut BTreeMap<String, PrimaryGroup>,
    primary: &str,
    index_key: Option<&str>,
) -> &'a mut PrimaryGroup {
    groups
        .entry(primary.to_lowercase())
        .or_insert_with(|| PrimaryGroup {
            display: primary.to_string(),
            index_key: index_key.map(str::to_string),
            direct: Vec::new(),
            subentries: BTreeMap::new(),
        })
}

/// The subentry `sub` of `group`, created on first sight with its casing.
fn subentry_group<'a>(group: &'a mut PrimaryGroup, sub: &str) -> &'a mut SubentryGroup {
    group
        .subentries
        .entry(sub.to_lowercase())
        .or_insert_with(|| SubentryGroup {
            display: sub.to_string(),
            locations: Vec::new(),
        })
}

/// The heading of the terms starting with neither a letter nor `_`.
const SYMBOLS: &str = "Symbols";

/// One heading of the index with the terms filed under it.
struct Section<'a> {
    heading: String,
    groups: Vec<&'a PrimaryGroup>,
}

/// The heading `group` is filed under, Sphinx's `_group_by_func`: its index
/// key as written, or else its first letter, uppercased and without its accent.
fn section_heading(group: &PrimaryGroup) -> String {
    if let Some(key) = &group.index_key {
        return key.clone();
    }
    let letter: String = without_direction_mark(&group.display)
        .nfd()
        .next()
        .map(|first| first.to_uppercase().collect())
        .unwrap_or_default();
    if starts_as_a_word(&letter) {
        letter
    } else {
        SYMBOLS.to_string()
    }
}

/// What the index is ordered by, Sphinx's `_key_func_1`: symbols first, then
/// by index key, or by the term where it has none, then by the term.
fn sort_key(group: &PrimaryGroup) -> (bool, String, String) {
    let written = group.index_key.as_ref().unwrap_or(&group.display);
    let folded: String = without_direction_mark(&written.to_lowercase())
        .nfd()
        .collect();
    (starts_as_a_word(&folded), folded, group.display.clone())
}

/// `text` without a leading right-to-left mark, which is not shown.
fn without_direction_mark(text: &str) -> &str {
    text.strip_prefix('\u{200F}').unwrap_or(text)
}

/// Whether `text` starts with a letter or `_`, which Sphinx files like one.
fn starts_as_a_word(text: &str) -> bool {
    text.starts_with(|first: char| first.is_alphabetic() || first == '_')
}

/// Files the terms under their headings, both in [`sort_key`]'s order.
///
/// A heading stands where its first term does. Sphinx writes it again, with
/// the same `id`, where an index key such as `Kb` sorts into the middle of `K`.
fn group_by_heading(groups: &BTreeMap<String, PrimaryGroup>) -> Vec<Section<'_>> {
    let mut sorted: Vec<&PrimaryGroup> = groups.values().collect();
    sorted.sort_by_cached_key(|group| sort_key(group));

    let mut sections: Vec<Section<'_>> = Vec::new();
    let mut positions: BTreeMap<String, usize> = BTreeMap::new();
    for group in sorted {
        let heading = section_heading(group);
        let position = *positions.entry(heading).or_insert_with_key(|heading| {
            sections.push(Section {
                heading: heading.clone(),
                groups: Vec::new(),
            });
            sections.len() - 1
        });
        sections[position].groups.push(group);
    }
    sections
}

/// Converts a `doc_path` + `anchor` into the href genindex.html — at
/// the site root — uses to link there. No relative-path computation is
/// needed beyond the extension swap, since genindex.html always lives at the
/// site root, so every document's path relative to the root *is* its href.
fn location_href(doc_path: &str, anchor: &str) -> String {
    format!("{}#{anchor}", rinx_index::page_path(doc_path))
}

/// Renders one comma-separated run of location links. Link text is the
/// target document's title (falling back to its path), matching the
/// existing nav-tree title-fallback convention. `main` locations are bolded.
fn render_locations(html: &mut String, locations: &[Location], index: &ProjectIndex) {
    for (i, location) in locations.iter().enumerate() {
        if i > 0 {
            let _ = write!(html, ", ");
        }
        let title = index
            .document_titles
            .get(&location.doc_path)
            .cloned()
            .unwrap_or_else(|| location.doc_path.clone());
        let title_escaped = html_escape::encode_text(&title);
        let href = location_href(&location.doc_path, &location.anchor);
        let href_attr = html_escape::encode_double_quoted_attribute(&href);
        if location.main {
            let _ = write!(
                html,
                "<strong><a href=\"{href_attr}\">{title_escaped}</a></strong>"
            );
        } else {
            let _ = write!(html, "<a href=\"{href_attr}\">{title_escaped}</a>");
        }
    }
}

/// Renders one primary term's `<li>`: its own direct locations, plus a
/// nested `<ul>` of subentries (each with their own locations), if any.
fn render_primary_group(html: &mut String, group: &PrimaryGroup, index: &ProjectIndex) {
    let _ = write!(html, "<li>");
    let display_escaped = html_escape::encode_text(&group.display);
    let _ = write!(html, "{display_escaped}");
    if !group.direct.is_empty() {
        let _ = write!(html, " ");
        render_locations(html, &group.direct, index);
    }
    if !group.subentries.is_empty() {
        let _ = writeln!(html, "<ul>");
        for sub in group.subentries.values() {
            let _ = write!(html, "<li>");
            let sub_escaped = html_escape::encode_text(&sub.display);
            let _ = write!(html, "{sub_escaped}");
            // A redirect has no location, and so nothing after its text.
            if !sub.locations.is_empty() {
                let _ = write!(html, " ");
                render_locations(html, &sub.locations, index);
            }
            let _ = writeln!(html, "</li>");
        }
        let _ = writeln!(html, "</ul>");
    }
    let _ = writeln!(html, "</li>");
}

/// Renders one section: its heading and its primary terms.
fn render_section(html: &mut String, section: &Section<'_>, index: &ProjectIndex) {
    let id = html_escape::encode_double_quoted_attribute(&section.heading);
    let heading = html_escape::encode_text(&section.heading);
    let _ = writeln!(html, "<h2 id=\"{id}\">{heading}</h2>");
    let _ = writeln!(html, "<ul>");
    for group in &section.groups {
        render_primary_group(html, group, index);
    }
    let _ = writeln!(html, "</ul>");
}

/// Renders the jump-nav linking to each section.
fn render_jump_nav(html: &mut String, sections: &[Section<'_>]) {
    let _ = write!(html, "<p class=\"genindex-jumpnav\">");
    for (i, section) in sections.iter().enumerate() {
        if i > 0 {
            let _ = write!(html, " | ");
        }
        let id = html_escape::encode_double_quoted_attribute(&section.heading);
        let heading = html_escape::encode_text(&section.heading);
        let _ = write!(html, "<a href=\"#{id}\">{heading}</a>");
    }
    let _ = writeln!(html, "</p>");
}

/// Renders the full `genindex.html` page: the alphabetized index body
/// wrapped in the site's page chrome via [`crate::render_page`].
///
/// # Errors
///
/// Returns an error if the template cannot be parsed or rendered.
pub fn render_genindex(
    index: &ProjectIndex,
    config: &SiteConfig,
    template_str: &str,
) -> Result<String> {
    let groups = group_by_primary(&index.genindex_entries, &index.genindex_redirects);
    let sections = group_by_heading(&groups);

    let mut body = String::new();
    if !sections.is_empty() {
        render_jump_nav(&mut body, &sections);
    }
    for section in &sections {
        render_section(&mut body, section, index);
    }

    let has_genindex = index.has_genindex_entries();
    let css_path = crate::css_relative_path("genindex.html", "default.css");
    crate::render_page(
        &body,
        template_str,
        config,
        // The general index is not a document, so it has no place in the
        // reading order and gets no prev/next links; it still shows the same
        // sidebar as every other page.
        &crate::PageMeta {
            css_path: &css_path,
            page_title: "Index",
            doc_path: "genindex.html",
            source_path: "genindex.html",
            has_genindex,
            ..crate::PageMeta::default()
        }
        .with_navigation(index, config),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(
        primary: &str,
        subentry: Option<&str>,
        main: bool,
        doc_path: &str,
        anchor: &str,
    ) -> GenIndexEntry {
        GenIndexEntry {
            primary: primary.to_string(),
            subentry: subentry.map(str::to_string),
            index_key: None,
            main,
            doc_path: doc_path.to_string(),
            anchor: anchor.to_string(),
        }
    }

    #[test]
    fn test_group_by_primary_groups_direct_entries_case_insensitively() {
        // Given
        let entries = vec![
            entry("Python", None, false, "a.rst", "id-0"),
            entry("python", None, false, "b.rst", "id-0"),
        ];

        // When
        let groups = group_by_primary(&entries, &[]);

        // Then
        assert_eq!(groups.len(), 1);
        let group = groups.get("python").unwrap();
        assert_eq!(group.display, "Python");
        assert_eq!(group.direct.len(), 2);
    }

    #[test]
    fn test_group_by_primary_nests_subentries() {
        // Given
        let entries = vec![entry("execution", Some("context"), false, "a.rst", "id-0")];

        // When
        let groups = group_by_primary(&entries, &[]);

        // Then
        let group = groups.get("execution").unwrap();
        assert!(group.direct.is_empty());
        assert_eq!(group.subentries.len(), 1);
        assert_eq!(group.subentries.get("context").unwrap().display, "context");
    }

    fn redirect(
        primary: &str,
        kind: rinx_index::GenIndexRedirectKind,
        target: &str,
    ) -> GenIndexRedirect {
        GenIndexRedirect {
            primary: primary.to_string(),
            kind,
            target: target.to_string(),
        }
    }

    #[test]
    fn test_group_by_primary_files_a_redirect_as_a_location_less_subentry() {
        // Given — a linked term and a redirect from the same primary
        let entries = vec![entry("goto", None, false, "a.rst", "index-0")];
        let redirects = vec![redirect(
            "Goto",
            rinx_index::GenIndexRedirectKind::See,
            "jump",
        )];

        // When
        let groups = group_by_primary(&entries, &redirects);

        // Then
        let group = groups.get("goto").unwrap();
        assert_eq!(group.direct.len(), 1);
        let sub = group.subentries.get("see jump").unwrap();
        assert_eq!(sub.display, "see jump");
        assert!(sub.locations.is_empty());
    }

    #[test]
    fn test_group_by_primary_creates_a_primary_for_a_redirect_alone() {
        // Given
        let redirects = vec![redirect(
            "goto",
            rinx_index::GenIndexRedirectKind::SeeAlso,
            "jump",
        )];

        // When
        let groups = group_by_primary(&[], &redirects);

        // Then
        let group = groups.get("goto").unwrap();
        assert!(group.direct.is_empty());
        assert!(group.subentries.contains_key("see also jump"));
    }

    #[test]
    fn test_primary_group_keeps_the_first_seen_casing_and_index_key() {
        // Given
        let mut groups = BTreeMap::new();

        // When
        primary_group(&mut groups, "Python", None);
        primary_group(&mut groups, "python", Some("k"));

        // Then
        assert_eq!(groups.len(), 1);
        assert_eq!(groups["python"].display, "Python");
        assert_eq!(groups["python"].index_key, None);
    }

    #[test]
    fn test_subentry_group_keeps_the_first_seen_casing() {
        // Given
        let mut groups = BTreeMap::new();
        let group = primary_group(&mut groups, "Python", None);

        // When
        subentry_group(group, "Interpreter");
        subentry_group(group, "interpreter");

        // Then
        assert_eq!(group.subentries.len(), 1);
        assert_eq!(group.subentries["interpreter"].display, "Interpreter");
    }

    #[test]
    fn test_render_genindex_renders_a_redirect_as_unlinked_text() {
        // Given — only a redirect
        let mut index = ProjectIndex::default();
        index.genindex_redirects.push(redirect(
            "goto",
            rinx_index::GenIndexRedirectKind::See,
            "jump",
        ));
        let template = "{{ body }}";

        // When
        let html = render_genindex(&index, &SiteConfig::default(), template).unwrap();

        // Then
        assert!(html.contains("<h2 id=\"G\">G</h2>"), "{html}");
        assert!(html.contains("<li>goto<ul>\n<li>see jump</li>"), "{html}");
        assert!(!html.contains(".html#"), "{html}");
    }

    /// The group of `primary`, filed under `index_key`.
    fn group(primary: &str, index_key: Option<&str>) -> PrimaryGroup {
        PrimaryGroup {
            display: primary.to_string(),
            index_key: index_key.map(str::to_string),
            direct: Vec::new(),
            subentries: BTreeMap::new(),
        }
    }

    #[test]
    fn test_group_by_primary_puts_main_locations_first() {
        // Given
        let entries = vec![
            entry("a", None, false, "a.rst", "id-0"),
            entry("a", None, true, "b.rst", "id-1"),
            entry("a", Some("b"), false, "a.rst", "id-2"),
            entry("a", Some("b"), true, "b.rst", "id-3"),
        ];

        // When
        let groups = group_by_primary(&entries, &[]);

        // Then
        let anchors = |locations: &[Location]| -> Vec<String> {
            locations.iter().map(|l| l.anchor.clone()).collect()
        };
        assert_eq!(anchors(&groups["a"].direct), ["id-1", "id-0"]);
        assert_eq!(
            anchors(&groups["a"].subentries["b"].locations),
            ["id-3", "id-2"]
        );
    }

    #[test]
    fn test_section_heading_is_the_first_letter_or_the_index_key() {
        // Given / When / Then — as Sphinx's `_group_by_func` has them
        for (primary, index_key, heading) in [
            ("python", None, "P"),
            ("Python", None, "P"),
            ("élan", None, "E"),
            ("\u{200F}עברית", None, "ע"),
            ("环境", None, "环"),
            ("__init__", None, "_"),
            ("3.14", None, "Symbols"),
            ("; (semicolon)", None, "Symbols"),
            ("python", Some("k"), "k"),
            ("3.14", Some("Numbers"), "Numbers"),
        ] {
            assert_eq!(
                section_heading(&group(primary, index_key)),
                heading,
                "{primary}"
            );
        }
    }

    #[test]
    fn test_sort_key_folds_the_index_key_or_the_term() {
        // Given / When / Then
        assert_eq!(
            sort_key(&group("\u{200F}Élan", None)),
            (true, "e\u{301}lan".to_string(), "\u{200F}Élan".to_string())
        );
        assert_eq!(
            sort_key(&group("Elan", Some("1"))),
            (false, "1".to_string(), "Elan".to_string())
        );
    }

    #[test]
    fn test_without_direction_mark_strips_one_leading_mark() {
        // Given / When / Then
        assert_eq!(without_direction_mark("\u{200F}a"), "a");
        assert_eq!(without_direction_mark("a"), "a");
    }

    #[test]
    fn test_starts_as_a_word_takes_letters_and_the_underscore() {
        // Given / When / Then
        for (text, expected) in [
            ("a", true),
            ("か", true),
            ("_", true),
            ("1", false),
            ("", false),
        ] {
            assert_eq!(starts_as_a_word(text), expected, "{text}");
        }
    }

    #[test]
    fn test_group_by_heading_writes_each_heading_once_in_order() {
        // Given — `Kb` sorts between the two words under `K`
        let groups: BTreeMap<String, PrimaryGroup> = [
            group("kite", None),
            group("kangaroo", None),
            group("x", Some("Kb")),
            group("élan", None),
            group("zoo", None),
            group("3.14", None),
        ]
        .into_iter()
        .map(|group| (group.display.clone(), group))
        .collect();

        // When
        let sections = group_by_heading(&groups);

        // Then
        let filed: Vec<(&str, Vec<&str>)> = sections
            .iter()
            .map(|section| {
                let terms = section.groups.iter().map(|g| g.display.as_str());
                (section.heading.as_str(), terms.collect())
            })
            .collect();
        assert_eq!(
            filed,
            [
                ("Symbols", vec!["3.14"]),
                ("E", vec!["élan"]),
                ("K", vec!["kangaroo", "kite"]),
                ("Kb", vec!["x"]),
                ("Z", vec!["zoo"]),
            ]
        );
    }

    #[test]
    fn test_render_genindex_escapes_an_index_key() {
        // Given
        let mut index = ProjectIndex::default();
        index.genindex_entries.push(GenIndexEntry {
            index_key: Some("\"a\" <b>".to_string()),
            ..entry("x", None, true, "a.rst", "term-x")
        });

        // When
        let html = render_genindex(&index, &SiteConfig::default(), "{{ body }}").unwrap();

        // Then
        assert!(
            html.contains("<h2 id=\"&quot;a&quot; &lt;b&gt;\">\"a\" &lt;b&gt;</h2>"),
            "{html}"
        );
        assert!(
            html.contains("<a href=\"#&quot;a&quot; &lt;b&gt;\">"),
            "{html}"
        );
    }

    #[test]
    fn test_location_href_swaps_the_source_extension_for_html() {
        // Given / When / Then
        assert_eq!(location_href("usage.md", "id-0"), "usage.html#id-0");
        assert_eq!(
            location_href("api.rst", "py:function:foo"),
            "api.html#py:function:foo"
        );
    }

    #[test]
    fn test_location_href_preserves_nested_path() {
        // Given / When / Then
        assert_eq!(
            location_href("team_a/index.rst", "id-0"),
            "team_a/index.html#id-0"
        );
    }

    #[test]
    fn test_render_genindex_renders_valid_shell_for_empty_index() {
        // Given
        let index = ProjectIndex::default();
        let config = SiteConfig::default();
        let template = "<html><body>{{ body }}</body></html>";

        // When
        let html = render_genindex(&index, &config, template).unwrap();

        // Then
        assert!(html.contains("<html>"));
        assert!(!html.contains("<h2"));
    }

    #[test]
    fn test_render_genindex_renders_single_term() {
        // Given
        let mut index = ProjectIndex::default();
        index
            .genindex_entries
            .push(entry("execution", None, false, "guide.rst", "index-0"));
        index
            .document_titles
            .insert("guide.rst".to_string(), "Guide".to_string());
        let config = SiteConfig::default();
        let template = "{{ body }}";

        // When
        let html = render_genindex(&index, &config, template).unwrap();

        // Then
        assert!(html.contains("<h2 id=\"E\">E</h2>"));
        assert!(html.contains("execution"));
        assert!(html.contains("<a href=\"guide.html#index-0\">Guide</a>"));
    }

    #[test]
    fn test_render_genindex_renders_subentry_with_two_locations() {
        // Given
        let mut index = ProjectIndex::default();
        index
            .genindex_entries
            .push(entry("Python", Some("interpreter"), false, "a.rst", "id-0"));
        index
            .genindex_entries
            .push(entry("Python", Some("interpreter"), false, "b.rst", "id-0"));
        let config = SiteConfig::default();
        let template = "{{ body }}";

        // When
        let html = render_genindex(&index, &config, template).unwrap();

        // Then — two links, comma-separated, nested under the primary
        assert!(html.contains("interpreter"));
        assert!(html.contains("a.html#id-0"));
        assert!(html.contains("b.html#id-0"));
        assert!(html.contains("</a>, <a"));
    }

    #[test]
    fn test_render_genindex_symbol_leading_term_sorts_before_letters() {
        // Given
        let mut index = ProjectIndex::default();
        index
            .genindex_entries
            .push(entry("Python", None, false, "a.rst", "id-0"));
        index
            .genindex_entries
            .push(entry("3.14", None, false, "a.rst", "id-1"));
        let config = SiteConfig::default();
        let template = "{{ body }}";

        // When
        let html = render_genindex(&index, &config, template).unwrap();

        // Then
        let symbols_pos = html.find("Symbols").unwrap();
        let p_pos = html.find("<h2 id=\"P\">").unwrap();
        assert!(symbols_pos < p_pos);
    }

    #[test]
    fn test_render_genindex_main_entry_renders_as_strong() {
        // Given
        let mut index = ProjectIndex::default();
        index
            .genindex_entries
            .push(entry("Python", None, true, "a.rst", "id-0"));
        let config = SiteConfig::default();
        let template = "{{ body }}";

        // When
        let html = render_genindex(&index, &config, template).unwrap();

        // Then
        assert!(html.contains("<strong><a href=\"a.html#id-0\">"));
    }

    #[test]
    fn test_render_genindex_includes_jump_nav_only_when_entries_present() {
        // Given
        let empty_index = ProjectIndex::default();
        let mut populated_index = ProjectIndex::default();
        populated_index
            .genindex_entries
            .push(entry("Python", None, false, "a.rst", "id-0"));
        let config = SiteConfig::default();
        let template = "{{ body }}";

        // When
        let empty_html = render_genindex(&empty_index, &config, template).unwrap();
        let populated_html = render_genindex(&populated_index, &config, template).unwrap();

        // Then
        assert!(!empty_html.contains("genindex-jumpnav"));
        assert!(populated_html.contains("genindex-jumpnav"));
    }

    #[test]
    fn test_render_genindex_links_the_module_index_when_the_site_writes_one() {
        // Given
        let enabled = ProjectIndex {
            domain_indices: [rinx_index::DomainIndex::PyModindex].into(),
            ..ProjectIndex::default()
        };
        let template =
            "{% if modindex_href %}<a href=\"{{ modindex_href }}\">Modules</a>{% endif %}";

        // When
        let with = render_genindex(&enabled, &SiteConfig::default(), template).unwrap();
        let without =
            render_genindex(&ProjectIndex::default(), &SiteConfig::default(), template).unwrap();

        // Then
        assert_eq!(with, "<a href=\"py-modindex.html\">Modules</a>");
        assert_eq!(without, "");
    }
}
