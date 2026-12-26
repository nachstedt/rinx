//! Links read with `url_schemes` and `links_external_new_tab`.

use rinx_ast::{HyperlinkTarget, InlineNode, LinkAttributes, Node};

use super::test_support::{parse_with, places, text};

/// What a link shows, leads to and has.
type Found = (Vec<InlineNode>, String, LinkAttributes);

/// The links to an address in `source`, one paragraph read with `settings`, and
/// what is reported.
fn links(settings: &str, source: &str) -> (Vec<Found>, Vec<&'static str>) {
    let parsed = parse_with(settings, source);
    let document = parsed.document;
    let mut links = Vec::new();
    rinx_ast::walk_nodes(&document.nodes, &mut |node| {
        let Node::Paragraph { content, .. } = node else {
            return;
        };
        for node in content {
            if let InlineNode::Hyperlink {
                text,
                target:
                    HyperlinkTarget::Uri {
                        uri, attributes, ..
                    }
                    | HyperlinkTarget::Autolink {
                        uri, attributes, ..
                    },
                ..
            } = node
            {
                let attributes = attributes.as_deref().cloned().unwrap_or_default();
                links.push((text.clone(), uri.as_str().to_string(), attributes));
            }
        }
    });
    let reported = places(&document.diagnostics);
    (links, reported.into_iter().map(|(code, ..)| code).collect())
}

/// A wiki, and issues which have a title and classes.
const SCHEMES: &str = "enable_extensions = [\"attrs_inline\"]\n[myst.url_schemes]\n\
    wiki = \"https://w.org/{{path}}#{{fragment}}\"\n\
    [myst.url_schemes.gh]\nurl = \"https://gh.com/{{netloc}}{{path}}\"\n\
    title = \"Issue {{ fragment }}\"\nclasses = [\"a\", \"b\"]\n";

#[test]
fn test_a_template_makes_the_address() {
    // Given / When
    let (links, reported) = links(SCHEMES, "[*t*](wiki:A%20b#c) <wiki:é> [u](https://a.org)\n");

    // Then — `https` is no longer among the schemes, so it names a file
    let addresses: Vec<&str> = links.iter().map(|(_, uri, _)| uri.as_str()).collect();
    assert_eq!(
        addresses,
        ["https://w.org/A%20b#c", "https://w.org/%C3%A9#"]
    );
    assert_eq!(links[0].0, [InlineNode::Emphasis(vec![text("t")])]);
    assert_eq!(links[1].0, [text("wiki:é")]);
    assert_eq!(reported, <[&str; 0]>::default());
}

#[test]
fn test_a_title_is_shown_where_the_author_wrote_no_text() {
    // Given / When
    let (links, _) = links(SCHEMES, "[t](gh:o#1) <gh://o/r#2>{.c} [](gh:o#3)\n");

    // Then
    let shown = links.iter().map(|(shown, ..)| shown.clone());
    let expected = ["t", "Issue 2", "Issue 3"].map(|shown| vec![text(shown)]);
    assert_eq!(shown.collect::<Vec<_>>(), expected);
    assert_eq!(links[1].1, "https://gh.com/o/r");
    assert_eq!(links[0].2.classes, ["a", "b"]);
    assert_eq!(links[1].2.classes, ["c", "a", "b"]);
}

#[test]
fn test_a_listed_scheme_comes_before_those_of_myst_parser() {
    // Given
    let source = "[a](inv:b) [c](project:d.md) [e](inv:f){.external}\n";

    // When
    let (links, _) = links(
        "enable_extensions = [\"attrs_inline\"]\nurl_schemes = { inv = \"x:{{path}}\" }\n",
        source,
    );

    // Then — a link with the class `external` leads where it says
    let addresses: Vec<&str> = links.iter().map(|(_, uri, _)| uri.as_str()).collect();
    assert_eq!(addresses, ["x:b", "inv:f"]);
}

#[test]
fn test_a_template_leads_to_no_script_whatever_it_is_made_of() {
    // Given — templates, and an address each
    let cases = [
        ("javascript:{{path}}", "ab:alert(1)"),
        ("JavaScript:{{path}}", "ab:b"),
        ("{{path}}", "ab:javascript:b"),
        ("{{path}}", "ab:java%73cript:b"),
        ("{{path}}", "ab:vbscript:b"),
        ("{{path}}", "ab:data:text/html,b"),
        ("{{path}}", "ab:file:///etc"),
        ("java{{path}}", "ab:script:b"),
        ("{{fragment}}:{{path}}", "ab:b#javascript"),
        ("{{fragment}}", "ab:#data:image/svg+xml;b"),
    ];

    for (template, address) in cases {
        for source in [format!("[t]({address})\n"), format!("<{address}>\n")] {
            // When
            let (links, reported) = links(
                &format!("url_schemes = {{ ab = \"{template}\" }}\n"),
                &source,
            );

            // Then
            assert_eq!(links, [], "{template}: {source}");
            assert_eq!(
                reported,
                ["link.refused-destination"],
                "{template}: {source}"
            );
        }
    }
}

#[test]
fn test_what_a_browser_would_drop_from_a_scheme_is_encoded() {
    // Given — a tab, a space and a control character
    for template in [
        "java\\tscript:{{path}}",
        " javascript:{{path}}",
        "\\u0001javascript:{{path}}",
    ] {
        // When
        let (links, _) = links(
            &format!("url_schemes = {{ a = \"{template}\" }}\n"),
            "[t](a:b)\n",
        );

        // Then
        let is_harmless = |uri: &str| {
            uri.split(':')
                .next()
                .is_some_and(|scheme| scheme.contains('%'))
        };
        assert!(
            links.iter().all(|(_, uri, _)| is_harmless(uri)),
            "{links:?}"
        );
    }
}

#[test]
fn test_a_page_may_not_blow_up_an_address() {
    // Given — what gives 20 MB
    let template = "{{path}}".repeat(1000);
    let source = format!("[t](a:{})\n", "b".repeat(20_000));

    // When
    let (links, reported) = links(
        &format!("url_schemes = {{ a = \"{template}\" }}\n"),
        &source,
    );

    // Then
    assert_eq!((links, reported), (vec![], vec!["link.total-exceeded"]));
}

#[test]
fn test_a_page_may_not_blow_up_classes() {
    // Given — what gives 20 MB
    let class = "c".repeat(20_000);
    let settings = format!("url_schemes = {{ a = {{ classes = [\"{class}\"] }} }}\n");

    // When
    let (links, reported) = links(&settings, &"[t](a:b)\n".repeat(1000));

    // Then — those that fit are links, and all others reported
    assert!(!links.is_empty() && !reported.is_empty());
    assert_eq!(links.len() + reported.len(), 1000);
    assert!(reported.iter().all(|code| *code == "link.total-exceeded"));
}

#[test]
fn test_a_title_that_a_template_gives_is_typeset() {
    // Given — of an address between angle brackets, which itself is not
    let settings = "enable_extensions = [\"smartquotes\"]\n\
                    url_schemes = { ab = { title = \"it's {{path}}\" }, cd = {} }\n";

    // When
    let (links, _) = links(settings, "<ab:x> <cd:it's>\n");

    // Then
    let shown: Vec<_> = links.into_iter().map(|(shown, ..)| shown).collect();
    assert_eq!(shown, [vec![text("it’s x")], vec![text("cd:it's")]]);
}

#[test]
fn test_an_address_is_opened_in_a_tab_of_its_own() {
    // Given
    let settings = "enable_extensions = [\"attrs_inline\"]\nlinks_external_new_tab = true\n";
    let source =
        "[a](https://b.org) <https://b.org>{target=_self} [a](https://b.org){rel=c} [d](e.md)\n";

    // When
    let (links, _) = links(settings, source);

    // Then
    let found: Vec<_> = links
        .iter()
        .map(|(.., has)| [&has.target, &has.rel].map(|value| value.as_deref().unwrap_or_default()))
        .collect();
    let rel = "noreferrer noopener";
    assert_eq!(found, [["_blank", rel], ["_self", rel], ["_blank", "c"]]);
}
