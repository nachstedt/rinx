//! What every page shows: its body, its metadata and its sidebar, escaped.

use super::test_support::uncaptioned;
use super::*;

#[test]
fn test_css_relative_path_returns_filename_for_root_document() {
    // Given a document at the root level
    let doc_path = "index.rst";

    // When
    let result = css_relative_path(doc_path, "default.css");

    // Then
    assert_eq!(result, "default.css");
}

#[test]
fn test_css_relative_path_returns_parent_prefix_for_nested_document() {
    // Given a document one directory deep
    let doc_path = "team_a/index.rst";

    // When
    let result = css_relative_path(doc_path, "default.css");

    // Then
    assert_eq!(result, "../default.css");
}

#[test]
fn test_css_relative_path_returns_double_parent_for_deeply_nested_document() {
    // Given a document two directories deep
    let doc_path = "examples/team_b/index.rst";

    // When
    let result = css_relative_path(doc_path, "default.css");

    // Then
    assert_eq!(result, "../../default.css");
}

#[test]
fn test_render_page_renders_body_into_template() {
    // Given
    let template = "<html><body>{{ body }}</body></html>";
    let config = SiteConfig::default();
    let body = "<h1>Title</h1>\n";

    // When
    let result = render_page(
        body,
        template,
        &config,
        &PageMeta {
            css_path: "default.css",
            page_title: "Title",
            ..PageMeta::default()
        },
    )
    .unwrap();

    // Then
    assert!(result.contains("<h1>Title</h1>"));
    assert!(result.starts_with("<html>"));
}

#[test]
fn test_render_page_injects_project_name() {
    // Given
    let template = "<title>{{ project }}</title>{{ body }}";
    let config = SiteConfig {
        project: "MyProject".to_string(),
        ..SiteConfig::default()
    };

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
    assert!(result.contains("<title>MyProject</title>"));
}

#[test]
fn test_render_page_injects_css_path() {
    // Given
    let template = r#"<link href="{{ css_path }}">{{ body }}"#;
    let config = SiteConfig::default();

    // When
    let result = render_page(
        "body",
        template,
        &config,
        &PageMeta {
            css_path: "../../default.css",
            ..PageMeta::default()
        },
    )
    .unwrap();

    // Then
    assert!(result.contains(r#"<link href="../../default.css">"#));
}

#[test]
fn test_render_page_escapes_html_in_page_title() {
    // Given a page title containing raw HTML
    let template = "<title>{{ page_title }}</title>{{ body }}";
    let config = SiteConfig::default();
    let page_title = "Title <script>alert(1)</script>";

    // When
    let result = render_page(
        "body",
        template,
        &config,
        &PageMeta {
            css_path: "default.css",
            page_title,
            ..PageMeta::default()
        },
    )
    .unwrap();

    // Then
    assert!(!result.contains("<script>"));
    assert!(result.contains("&lt;script&gt;"));
}

#[test]
fn test_render_page_escapes_html_in_project_name() {
    // Given a project name containing raw HTML
    let template = "<title>{{ project }}</title>{{ body }}";
    let config = SiteConfig {
        project: "A & <b>B</b>".to_string(),
        ..SiteConfig::default()
    };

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
    assert!(!result.contains("<b>"));
    assert!(result.contains("A &amp; &lt;b&gt;B&lt;&#x2f;b&gt;"));
}

#[test]
fn test_render_page_escapes_html_in_version() {
    // Given a version string containing raw HTML
    let template = "<p>{{ version }}</p>{{ body }}";
    let config = SiteConfig {
        version: "1.0 <script>".to_string(),
        ..SiteConfig::default()
    };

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
    assert!(!result.contains("<script>"));
    assert!(result.contains("1.0 &lt;script&gt;"));
}

#[test]
fn test_render_page_escapes_html_in_nav_entry_title() {
    // Given a nav entry whose title contains raw HTML
    let template = "{% for entry in nav_tree %}{{ entry.title }}{% endfor %}{{ body }}";
    let config = SiteConfig::default();
    let entries = vec![crate::nav::ResolvedNavEntry::Page {
        title: "Evil <script>alert(1)</script>".to_string(),
        href: minijinja::Value::from_safe_string("evil.html".to_string()),
        anchor: None,
        secnumber: None,
        is_current: false,
        is_ancestor: false,
        children: vec![],
    }];

    // When
    let result = render_page(
        "body",
        template,
        &config,
        &PageMeta {
            css_path: "default.css",
            nav_groups: uncaptioned(entries),
            ..PageMeta::default()
        },
    )
    .unwrap();

    // Then
    assert!(!result.contains("<script>"));
    assert!(result.contains("&lt;script&gt;"));
}

#[test]
fn test_render_page_does_not_escape_body_html() {
    // Given a body containing pre-rendered, trusted HTML
    let template = "<main>{{ body }}</main>";
    let config = SiteConfig::default();
    let body = "<h1>Title</h1>\n<p>A &amp; B</p>\n";

    // When
    let result = render_page(
        body,
        template,
        &config,
        &PageMeta {
            css_path: "default.css",
            ..PageMeta::default()
        },
    )
    .unwrap();

    // Then
    assert!(result.contains("<h1>Title</h1>"));
    assert!(result.contains("<p>A &amp; B</p>"));
}

#[test]
fn test_render_page_does_not_escape_nav_entry_href_slashes() {
    // Given a nested nav entry whose computed href contains slashes
    let template = "{% for entry in nav_tree %}{{ entry.href }}{% endfor %}{{ body }}";
    let config = SiteConfig::default();
    let entries = vec![crate::nav::ResolvedNavEntry::Page {
        title: "Nested".to_string(),
        href: minijinja::Value::from_safe_string("sub/nested.html".to_string()),
        anchor: None,
        secnumber: None,
        is_current: false,
        is_ancestor: false,
        children: vec![],
    }];

    // When
    let result = render_page(
        "body",
        template,
        &config,
        &PageMeta {
            css_path: "default.css",
            nav_groups: uncaptioned(entries),
            ..PageMeta::default()
        },
    )
    .unwrap();

    // Then
    assert!(result.contains("sub/nested.html"));
    assert!(!result.contains("&#x2f;"));
}

#[test]
fn test_render_page_reports_a_key_to_format_that_is_not_ascii() {
    // Given — a key on which MiniJinja's own filter panics
    let template = "{{ '%(é)s'|format(a=1) }}";

    // When
    let result = render_page(
        "body",
        template,
        &SiteConfig::default(),
        &PageMeta::default(),
    );

    // Then
    let error = format!("{:#}", result.unwrap_err());
    assert!(error.contains("page.html"), "{error}");
    assert!(error.contains("the key 'é'"), "{error}");
}

#[test]
fn test_render_page_returns_error_for_invalid_template() {
    // Given
    let template = "{% if unclosed";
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
    );

    // Then
    assert!(result.is_err());
}

#[test]
fn test_render_page_reports_a_template_that_takes_too_much() {
    for source in [
        "<p>\n{{ '%9223372036854775808s'|format(1) }}</p>",
        "<p>\n{% for a in range(9999) %}{% for b in range(9999) %}{% endfor %}{% endfor %}</p>",
    ] {
        // Given / When
        let result = render_page("", source, &SiteConfig::default(), &PageMeta::default());

        // Then
        let message = format!("{:#}", result.expect_err("too much work"));
        assert_eq!(
            message,
            "Failed to render template: it takes too much work or memory (in page.html:2)"
        );
    }
}

#[test]
fn test_render_page_has_room_for_a_page_of_many_megabytes() {
    // Given
    let body = "<p>A long page.</p>\n".repeat(2_000_000);

    // When
    let page = render_page(
        &body,
        "<body>{{ body|safe }}</body>",
        &SiteConfig::default(),
        &PageMeta::default(),
    );

    // Then
    assert!(page.is_ok_and(|page| page.len() > body.len()));
}
