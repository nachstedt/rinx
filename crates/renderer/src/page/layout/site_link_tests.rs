//! Links to what the site writes besides its documents: the search, the general
//! and the module index, and the version switcher.

use super::*;

#[test]
fn test_site_root_always_ends_in_a_slash() {
    // Given / When / Then
    assert_eq!(site_root("index.rst"), "./");
    assert_eq!(site_root("team_a/index.rst"), "../");
    assert_eq!(site_root("examples/team_b/index.rst"), "../../");
}

#[test]
fn test_search_context_leads_to_the_site_root_files() {
    // Given
    let context = search_context("team_a/index.rst");

    // When
    let value = |name| context.get_attr(name).unwrap().to_string();

    // Then
    assert_eq!(value("script"), "../search.js");
    assert_eq!(value("root"), "../");
    assert_eq!(value("page_href"), "../search.html");
}

/// A template showing what it is given of the search.
const SEARCH_TEMPLATE: &str = "{% if search is defined %}{{ search.script }} {{ search.root }} {{ search.page_href }}{% endif %}";

fn search_shown(index: &ProjectIndex) -> String {
    let config = SiteConfig::default();
    let meta = PageMeta {
        doc_path: "guide/a.rst",
        source_path: "guide/a.rst",
        ..PageMeta::default()
    }
    .with_navigation(index, &config);
    render_page("", SEARCH_TEMPLATE, &config, &meta).unwrap()
}

#[test]
fn test_render_page_gives_the_template_the_search_unescaped() {
    // Given
    let index = ProjectIndex {
        search: true,
        ..ProjectIndex::default()
    };

    // When / Then
    assert_eq!(search_shown(&index), "../search.js ../ ../search.html");
}

#[test]
fn test_render_page_leaves_search_undefined_without_one() {
    // Given / When / Then
    assert_eq!(search_shown(&ProjectIndex::default()), "");
}

#[test]
fn test_render_page_injects_genindex_href_when_has_genindex_true() {
    // Given a document one directory deep
    let template =
        "{% if genindex_href %}<a href=\"{{ genindex_href }}\">Index</a>{% endif %}{{ body }}";
    let config = SiteConfig::default();

    // When
    let result = render_page(
        "body",
        template,
        &config,
        &PageMeta {
            css_path: "default.css",
            doc_path: "team_a/index.rst",
            has_genindex: true,
            ..PageMeta::default()
        },
    )
    .unwrap();

    // Then
    assert!(result.contains("<a href=\"../genindex.html\">Index</a>"));
}

#[test]
fn test_render_page_omits_genindex_href_when_has_genindex_false() {
    // Given
    let template =
        "{% if genindex_href %}<a href=\"{{ genindex_href }}\">Index</a>{% endif %}{{ body }}";
    let config = SiteConfig::default();

    // When
    let result = render_page(
        "body",
        template,
        &config,
        &PageMeta {
            css_path: "default.css",
            ..PageMeta::default()
        },
    )
    .unwrap();

    // Then
    assert!(!result.contains("Index</a>"));
}

#[test]
fn test_render_page_injects_modindex_href_when_has_modindex_true() {
    // Given a document one directory deep
    let template = "{% if modindex_href %}<a href=\"{{ modindex_href }}\">Modules</a>{% endif %}";
    let config = SiteConfig::default();

    // When
    let result = render_page(
        "body",
        template,
        &config,
        &PageMeta {
            css_path: "default.css",
            doc_path: "team_a/index.rst",
            has_modindex: true,
            ..PageMeta::default()
        },
    )
    .unwrap();

    // Then
    assert_eq!(result, "<a href=\"../py-modindex.html\">Modules</a>");
}

#[test]
fn test_render_page_omits_modindex_href_when_has_modindex_false() {
    // Given — a site that did not enable the module index
    let template = "{% if modindex_href %}<a href=\"{{ modindex_href }}\">Modules</a>{% endif %}";
    let config = SiteConfig::default();

    // When
    let result = render_page(
        "body",
        template,
        &config,
        &PageMeta {
            css_path: "default.css",
            has_genindex: true,
            ..PageMeta::default()
        },
    )
    .unwrap();

    // Then
    assert_eq!(result, "");
}

#[test]
fn test_with_navigation_links_the_module_index_only_when_the_index_says_so() {
    // Given
    let enabled = ProjectIndex {
        domain_indices: [rinx_index::DomainIndex::PyModindex].into(),
        ..ProjectIndex::default()
    };
    let config = SiteConfig::default();

    // When
    let with = PageMeta::default().with_navigation(&enabled, &config);
    let without = PageMeta::default().with_navigation(&ProjectIndex::default(), &config);

    // Then
    assert!(with.has_modindex);
    assert!(!without.has_modindex);
}

fn config_with_switcher(json_url: &str) -> SiteConfig {
    SiteConfig {
        version_switcher: Some(crate::config::VersionSwitcher {
            json_url: crate::config::SwitcherUrl::parse(json_url).unwrap(),
        }),
        ..SiteConfig::default()
    }
}

#[test]
fn test_tabs_context_points_at_the_script_relative_to_the_page() {
    // Given
    let script = |doc_path| {
        let context = tabs_context(doc_path);
        context.get_attr("script").unwrap().to_string()
    };

    // When / Then
    assert_eq!(script("index.rst"), "tabs.js");
    assert_eq!(script("docs/guide/intro.rst"), "../../tabs.js");
}

#[test]
fn test_render_page_defines_tabs_only_for_a_page_with_tabs() {
    // Given
    let template = "{% if tabs is defined %}{{ tabs.script }}{% endif %}";
    let shown = |synced_tab_sets| {
        let meta = PageMeta {
            synced_tab_sets,
            ..PageMeta::default()
        };
        render_page("", template, &SiteConfig::default(), &meta).unwrap()
    };

    // When / Then
    assert_eq!(shown(0), "");
    assert_eq!(shown(1), "tabs.js");
}

#[test]
fn test_version_switcher_context_is_absent_without_config() {
    // Given
    let config = SiteConfig::default();

    // When
    let context = version_switcher_context(&config, "index.rst");

    // Then
    assert!(context.is_none());
}

#[test]
fn test_version_switcher_context_points_at_the_script_relative_to_the_page() {
    // Given — a page two directories below the site root
    let config = config_with_switcher("/versions.json");

    // When
    let context = version_switcher_context(&config, "docs/guide/intro.rst").unwrap();

    // Then
    assert_eq!(
        context.get_attr("script").unwrap().as_str(),
        Some("../../version_switcher.js")
    );
    assert_eq!(
        context.get_attr("json_url").unwrap().as_str(),
        Some("/versions.json")
    );
}

#[test]
fn test_render_page_exposes_the_version_switcher_to_the_template() {
    // Given
    let template = r#"{% if version_switcher %}<script src="{{ version_switcher.script }}" data-url="{{ version_switcher.json_url }}"></script>{% endif %}"#;
    let config = config_with_switcher("https://example.org/versions.json");

    // When
    let result = render_page(
        "body",
        template,
        &config,
        &PageMeta {
            doc_path: "team/index.rst",
            ..PageMeta::default()
        },
    )
    .unwrap();

    // Then — the URL is escaped as attribute text, which the browser
    // decodes back to what was configured
    assert_eq!(
        result,
        r#"<script src="../version_switcher.js" data-url="https:&#x2f;&#x2f;example.org&#x2f;versions.json"></script>"#
    );
}

#[test]
fn test_render_page_mentions_no_switcher_without_config() {
    // Given — the default template's own guard
    let template = "{% if version_switcher %}switcher{% endif %}{{ body }}";

    // When
    let result = render_page(
        "body",
        template,
        &SiteConfig::default(),
        &PageMeta::default(),
    )
    .unwrap();

    // Then
    assert_eq!(result, "body");
}
