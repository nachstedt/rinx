//! The head and the sidebar the default template draws.

use super::test_support::uncaptioned;
use super::*;

/// The theme's own page template, so the sidebar's folding is tested
/// against the markup that actually ships.
const DEFAULT_TEMPLATE: &str = include_str!("../../../../../templates/default.html");

fn nav_page(title: &str, is_current: bool, children: Vec<ResolvedNavEntry>) -> ResolvedNavEntry {
    let is_ancestor = children.iter().any(ResolvedNavEntry::contains_current);
    ResolvedNavEntry::Page {
        title: title.to_string(),
        href: minijinja::Value::from_safe_string(format!("{title}.html")),
        anchor: None,
        secnumber: None,
        is_current,
        is_ancestor,
        children,
    }
}

/// Renders `nav_groups` through the default template and returns the
/// sidebar's `<nav>` alone.
fn render_default_sidebar(nav_groups: Vec<SidebarGroup>) -> String {
    let page = render_page(
        "body",
        DEFAULT_TEMPLATE,
        &SiteConfig::default(),
        &PageMeta {
            css_path: "default.css",
            nav_groups,
            ..PageMeta::default()
        },
    )
    .unwrap();
    let start = page.find("<nav class=\"sidebar-nav\">").unwrap();
    let end = start + page[start..].find("</nav>").unwrap();
    page[start..end].to_string()
}

#[test]
fn test_default_template_names_the_sites_language() {
    // Given
    let page = |config: &SiteConfig| {
        render_page("body", DEFAULT_TEMPLATE, config, &PageMeta::default()).unwrap()
    };
    let chinese = SiteConfig {
        language: crate::config::SiteLanguage::parse("zh_CN").unwrap(),
        ..SiteConfig::default()
    };

    // When / Then
    assert!(page(&SiteConfig::default()).starts_with("<!DOCTYPE html>\n<html lang=\"en\">\n"));
    assert!(page(&chinese).starts_with("<!DOCTYPE html>\n<html lang=\"zh-CN\">\n"));
}

#[test]
fn test_default_template_loads_the_script_for_tabs_before_the_page_is_shown() {
    // Given
    let page = |synced_tab_sets| {
        let meta = PageMeta {
            doc_path: "guide/setup.rst",
            synced_tab_sets,
            ..PageMeta::default()
        };
        render_page("body", DEFAULT_TEMPLATE, &SiteConfig::default(), &meta).unwrap()
    };
    let script = "<script defer blocking=\"render\" src=\"../tabs.js\"></script>";

    // When / Then
    let head = page(1);
    let head = head.split("</head>").next().unwrap();
    assert_eq!(head.matches(script).count(), 1, "{head}");
    assert!(!page(0).contains("tabs.js"));
}

#[test]
fn test_default_template_loads_the_script_for_tabs_before_the_other_scripts() {
    // Given — deferred scripts run in order, and this one holds back the page.
    let place = |variable: &str| DEFAULT_TEMPLATE.find(variable).expect("a script");

    // When / Then
    assert!(place("{{ tabs.script }}") < place("{{ version_switcher.script }}"));
    assert!(place("{{ tabs.script }}") < place("{{ search.script }}"));
}

#[test]
fn test_default_template_shows_a_caption_above_its_entries() {
    // Given — one toctree with a caption and one without.
    let captioned = SidebarGroup {
        caption: Some("Apples & pears".to_string()),
        entries: vec![nav_page("orchard", false, vec![])],
    };
    let mut nav_groups = uncaptioned(vec![nav_page("intro", false, vec![])]);
    nav_groups.push(captioned);

    // When
    let sidebar = render_default_sidebar(nav_groups);

    // Then
    assert_eq!(sidebar.matches("class=\"caption\"").count(), 1, "{sidebar}");
    let caption = sidebar.find("Apples &amp; pears").expect("the caption");
    assert!(sidebar.find("intro.html").unwrap() < caption, "{sidebar}");
    assert!(caption < sidebar.find("orchard.html").unwrap(), "{sidebar}");
    assert_eq!(sidebar.matches("toctree-l1").count(), 2, "{sidebar}");
}

#[test]
fn test_default_template_unfolds_the_path_to_the_current_page() {
    // Given — the current page sits two levels down.
    let nav_tree = vec![nav_page(
        "guide",
        false,
        vec![nav_page(
            "setup",
            true,
            vec![nav_page("setup-linux", false, vec![])],
        )],
    )];

    // When
    let sidebar = render_default_sidebar(uncaptioned(nav_tree));

    // Then — the ancestor and the current page are both open.
    assert_eq!(sidebar.matches("<details open>").count(), 2, "{sidebar}");
    assert!(!sidebar.contains("<details>"), "{sidebar}");
}

#[test]
fn test_default_template_folds_a_branch_off_the_current_path() {
    // Given
    let nav_tree = vec![
        nav_page("intro", true, vec![]),
        nav_page("guide", false, vec![nav_page("setup", false, vec![])]),
    ];

    // When
    let sidebar = render_default_sidebar(uncaptioned(nav_tree));

    // Then
    assert!(sidebar.contains("<details>"), "{sidebar}");
    assert!(!sidebar.contains("<details open>"), "{sidebar}");
}

#[test]
fn test_default_template_gives_a_leaf_no_toggle() {
    // Given
    let nav_tree = vec![nav_page("intro", false, vec![])];

    // When
    let sidebar = render_default_sidebar(uncaptioned(nav_tree));

    // Then
    assert!(!sidebar.contains("<details"), "{sidebar}");
    assert!(!sidebar.contains("has-children"), "{sidebar}");
}

#[test]
fn test_default_template_keeps_a_branch_link_outside_its_toggle() {
    // Given
    let nav_tree = vec![nav_page(
        "guide",
        false,
        vec![nav_page("setup", false, vec![])],
    )];

    // When
    let sidebar = render_default_sidebar(uncaptioned(nav_tree));

    // Then — the title link comes before the `<details>`, so clicking it
    // navigates rather than folding.
    let link = sidebar.find("<a href=\"guide.html\">").unwrap();
    let details = sidebar.find("<details").unwrap();
    assert!(link < details, "{sidebar}");
}

#[test]
fn test_default_template_numbers_nesting_levels_as_sphinx_does() {
    // Given
    let nav_tree = vec![nav_page(
        "guide",
        false,
        vec![nav_page("setup", false, vec![])],
    )];

    // When
    let sidebar = render_default_sidebar(uncaptioned(nav_tree));

    // Then
    assert!(
        sidebar.contains("class=\"toctree-l1 has-children\""),
        "{sidebar}"
    );
    assert!(sidebar.contains("class=\"toctree-l2\""), "{sidebar}");
}

#[test]
fn test_default_template_has_room_for_a_toctree_a_hundred_levels_deep() {
    // Given
    let page = nav_page("innermost", true, vec![]);
    let nav_tree = (0..100).fold(page, |inner, _| nav_page("guide", false, vec![inner]));

    // When
    let sidebar = render_default_sidebar(uncaptioned(vec![nav_tree]));

    // Then
    assert!(sidebar.contains("innermost.html"));
}
