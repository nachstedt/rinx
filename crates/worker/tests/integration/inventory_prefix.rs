//! References into an inventory by its name in front of the target: what their
//! links show, and that what a message tells the author to write leads there. The
//! same of the names of another namespace of the site.

use rinx_analyzer as analyzer;
use rinx_ast::{InventoryFilter, Namespace};
use rinx_entity::EntitySchema;
use rinx_index::ExternalInventory;
use rinx_inventory::{EntryType, Inventory, InventoryEntry, InventoryName};
use rinx_parser::{self as parser, ParseCtx, ParserConfig};
use rinx_renderer as renderer;
use rinx_renderer::config::SiteConfig;

/// The targets of the inventory `a`, whose addresses are their positions.
/// Many have a character with a meaning in a role or in a link.
const ENTRIES: [(&str, &str); 22] = [
    ("dict", "py:class"),
    ("os.path.join", "py:function"),
    ("a:odd", "py:class"),
    ("Py_TYPE", "c:function"),
    ("abstract base class", "std:term"),
    ("-X", "std:cmdoption"),
    ("git.-C", "std:cmdoption"),
    ("tut/index", "std:doc"),
    ("My label", "std:label"),
    ("toctree:depth", "rst:directive:option"),
    ("vector<int>", "cpp:class"),
    ("operator()", "cpp:function"),
    ("100%", "std:label"),
    ("operator*", "cpp:function"),
    ("operator\"\"_a", "cpp:function"),
    ("p<a>::f(b&&) const", "cpp:function"),
    ("lone)", "std:label"),
    ("b&lt;c", "std:label"),
    ("back\\slash", "std:label"),
    ("star\\*", "std:label"),
    ("x#y", "std:label"),
    ("größe [1]", "std:label"),
];

/// The HTML of the document `input` at `path` in a site with the inventory,
/// which lists no types, and the messages of its broken references.
fn render(path: &str, input: &str, config: &ParserConfig) -> (String, Vec<String>) {
    let schema = EntitySchema::empty();
    let ctx = ParseCtx::default().with_parser_config(config);
    let ast = parser::parse(path, input, &ctx).document;
    let mut index = analyzer::build_project_index(std::slice::from_ref(&ast), path, &schema);
    let entry = |(at, (name, entry_type)): (usize, &(&str, &str))| InventoryEntry {
        name: (*name).to_string(),
        entry_type: EntryType::new(entry_type).expect("a type"),
        priority: 1,
        uri: format!("{at}.html"),
        display_name: None,
    };
    index.external_inventories = vec![ExternalInventory::new(
        InventoryName::new("a").expect("a name"),
        "https://a/".to_string(),
        Inventory {
            project: "A".to_string(),
            version: String::new(),
            entries: ENTRIES.iter().enumerate().map(entry).collect(),
        },
    )];
    let output = renderer::render_with_assets(
        &ast,
        &index,
        path,
        &SiteConfig::default(),
        &renderer::EmbeddedAssets::new(),
        &schema,
        &renderer::EntityTemplates::new(),
    );
    let messages = output
        .broken_links
        .iter()
        .map(renderer::BrokenLink::message);
    (output.html, messages.collect())
}

/// What the first link of `html` into the inventory shows, without markup.
fn shown(html: &str) -> Option<String> {
    let (_, link) = html.split_once("<a class=\"reference external\"")?;
    let (link, _) = link.split_once("</a>")?;
    let pieces = link.split('<').filter_map(|piece| piece.split_once('>'));
    Some(pieces.map(|(_, text)| text).collect())
}

/// The address of `name` in the inventory.
fn address(name: &str) -> String {
    let at = ENTRIES.iter().position(|(listed, _)| *listed == name);
    format!("href=\"https://a/{}.html\"", at.expect("an entry"))
}

/// `role` with `text`, in both formats, as the path and the source of a page.
fn role(role: &str, text: &str) -> [(&'static str, String); 2] {
    [
        ("page.rst", format!(":{role}:`{text}`\n")),
        ("page.md", format!("{{{role}}}`{text}`\n")),
    ]
}

/// What Sphinx 9.0.4 shows for the same references.
#[test]
fn test_a_link_shows_its_target_without_the_prefix() {
    for (name, text, expected) in [
        ("py:class", "a:dict", "dict"),
        ("py:class", "~a:dict", "dict"),
        ("py:func", "~a:os.path.join", "join()"),
        ("py:func", ".a:os.path.join", "os.path.join()"),
        ("py:func", "a:os.path.join()", "os.path.join()"),
        ("c:func", "a:Py_TYPE", "Py_TYPE()"),
        ("term", "a:abstract base class", "abstract base class"),
        ("term", "a:Abstract Base Class", "Abstract Base Class"),
        ("option", "a:-X", "-X"),
        ("any", "a:dict", "dict"),
        // The prefix of a target that has another colon is the first one.
        ("py:class", "a:a:odd", "a:odd"),
        // A title stays, whatever it starts with.
        ("py:class", "a:x <a:dict>", "a:x"),
        ("term", "a:x <a:abstract base class>", "a:x"),
        ("option", "a:x <a:-X>", "a:x"),
        // Found by the role or as written, so nothing is a prefix.
        ("external+a:py:class", "dict", "dict"),
        ("external:py:class", "a:odd", "a:odd"),
    ] {
        for (path, source) in role(name, text) {
            // Given / When
            let (html, broken) = render(path, &source, &ParserConfig::default());

            // Then
            assert_eq!(shown(&html).as_deref(), Some(expected), "{source}");
            assert_eq!(broken, Vec::<String>::new(), "{source}");
        }
    }
}

#[test]
fn test_a_prefix_is_shown_where_there_is_no_link_by_it() {
    for (text, expected) in [
        ("!a:dict", "a:dict"),
        ("a:~os.path.join", "a:~os.path.join"),
        ("a:missing", "a:missing"),
    ] {
        for (path, source) in role("py:class", text) {
            // Given / When
            let (html, _) = render(path, &source, &ParserConfig::default());

            // Then
            assert_eq!(shown(&html), None, "{source}");
            assert!(html.contains(&format!(">{expected}</code>")), "{html}");
        }
    }
}

#[test]
fn test_a_function_loses_its_prefix_without_parentheses_too() {
    // Given
    let config = ParserConfig {
        add_function_parentheses: false,
        ..ParserConfig::default()
    };

    for text in ["a:os.path.join", "a:os.path.join()"] {
        // When
        let (html, _) = render("page.rst", &format!(":py:func:`{text}`\n"), &config);

        // Then
        assert_eq!(shown(&html).as_deref(), Some("os.path.join"), "{text}");
    }
}

/// What the one message of `messages` says to write.
fn told(messages: &[String]) -> &str {
    let [message] = messages else {
        panic!("one message: {messages:?}");
    };
    let (_, rest) = message.split_once(": write '").expect(message);
    let (told, _) = rest.split_once("', or add '").expect(message);
    told
}

/// Asserts that the `:any:` or the link `source` in `path` leads to `name`.
fn assert_leads_to(path: &str, source: &str, name: &str) {
    let (html, broken) = render(path, source, &ParserConfig::default());
    assert!(html.contains(&address(name)), "{source}: {html}");
    assert_eq!(broken, Vec::<String>::new(), "{source}");
}

#[test]
fn test_a_role_leads_there_once_it_has_what_the_message_says() {
    for name in ["dict", "-X", "toctree:depth", "100%", "x#y", "b&lt;c"] {
        for (at, (path, source)) in role("any", name).into_iter().enumerate() {
            // Given
            let (_, messages) = render(path, &source, &ParserConfig::default());

            // When
            let (_, pasted) = &role("any", told(&messages))[at];

            // Then
            assert_leads_to(path, pasted, name);
        }
    }
}

/// A role in `reStructuredText` escapes what `MyST` writes as it is, so the message
/// has just the prefix to add.
#[test]
fn test_a_target_with_escapes_gets_its_prefix_in_front() {
    for (path, name, [before, target]) in [
        ("page.rst", "vector<int>", [":any:`", r"vector\<int>`"]),
        ("page.rst", "vector<int>", [":any:`T <", "vector<int>>`"]),
        ("page.md", "vector<int>", ["{any}`T <", "vector<int>>`"]),
        ("page.rst", r"back\slash", [":any:`", r"back\\slash`"]),
        ("page.md", r"back\slash", ["{any}`", r"back\slash`"]),
    ] {
        // Given
        let source = format!("{before}{target}\n");

        // When
        let (_, messages) = render(path, &source, &ParserConfig::default());

        // Then
        let told = ": write 'a:' in front of the target, or add '";
        assert!(messages[0].contains(told), "{messages:?}");
        assert_leads_to(path, &format!("{before}a:{target}\n"), name);
    }
}

#[test]
fn test_a_markdown_link_leads_there_once_it_has_what_the_message_says() {
    for (name, written) in [
        ("dict", "#dict"),
        ("My label", "<#my label>"),
        ("toctree:depth", "#toctree:depth"),
        ("vector<int>", "#vector%3Cint%3E"),
        ("operator()", "#operator()"),
        ("x#y", "#x#y"),
    ] {
        // Given
        let config = ParserConfig::default();
        let (_, messages) = render("page.md", &format!("[x]({written})\n"), &config);

        // When
        let pasted = format!("[x]({})\n", told(&messages));

        // Then
        assert_leads_to("page.md", &pasted, name);
    }
}

#[test]
fn test_the_destination_proposed_for_any_listing_leads_there() {
    for (name, entry_type) in ENTRIES {
        // Given
        let destination = InventoryFilter::for_listing("a", entry_type, name).destination();

        // When
        let source = format!("[x]({destination})\n");

        // Then
        assert_leads_to("page.md", &source, name);
    }
}

#[test]
fn test_a_page_of_the_inventory_is_named_to_a_bare_doc_role() {
    for target in ["tut/index", "a:tut/index", "T <tut/index>"] {
        for (at, (path, source)) in role("doc", target).into_iter().enumerate() {
            // Given / When
            let config = ParserConfig::default();
            let (_, messages) = render(path, &source, &config);
            let (_, pasted) = &role("external:doc", target)[at];

            // Then
            let hint = "(the inventory 'a' has such a page: write the role as 'external:doc')";
            assert!(messages[0].ends_with(hint), "{messages:?}");
            assert_leads_to(path, pasted, "tut/index");
        }
    }
    for target in ["tut/other", "dict"] {
        let (_, messages) = render(
            "page.rst",
            &format!(":doc:`{target}`\n"),
            &ParserConfig::default(),
        );
        assert_eq!(messages, [format!("broken doc reference '{target}'")]);
    }
}

/// Labels of another namespace, each of a figure, which every role can name.
const LABELS: [&str; 7] = [
    "setup", "My label", "a:odd", "100%", "x#y", "b&lt;c", "lone)",
];

fn namespace(name: &str) -> Namespace {
    Namespace::try_from(name.to_string()).expect("a name")
}

/// Names of every other family.
const OTHERS: &str = "\
.. glossary::

   abstract base class
      A term.

   quite <sure>
      Another.

.. py:module:: pkg

.. py:function:: run()

.. py:class:: Runner

   .. py:method:: stop()

.. c:function:: int Py_Run(void)

.. program:: git log

.. option:: --all

.. option:: -n <number>

.. program:: none

.. math:: a
   :label: euler

.. math:: b
   :label: 50%
";

/// Renders the document `input` at `path`, which is in the namespace `own`, in a site
/// with [`LABELS`] and [`OTHERS`] in each of `namespaces`, in the page named so.
fn render_beside(namespaces: &[Namespace], path: &str, input: &str) -> (String, Vec<String>) {
    let schema = EntitySchema::empty();
    let parsed = |path: &str, input: &str, namespace: &Namespace| {
        let mut document = parser::parse(path, input, &ParseCtx::default()).document;
        document.namespace = namespace.clone();
        document
    };
    let figure = |name: &&str| format!(".. _`{name}`:\n\n.. figure:: a.svg\n\n   About {name}\n\n");
    let figures: String = LABELS.iter().map(figure).collect();
    let defined = format!("{figures}{OTHERS}");
    let mut documents = vec![parsed(path, input, &namespace("own"))];
    documents.extend(namespaces.iter().map(|namespace| {
        let path = format!("in_{}.rst", namespace.name().unwrap_or_default());
        parsed(&path, &defined, namespace)
    }));
    // Only the figures of pages in the navigation have numbers.
    let toctree = ".. toctree::\n   :glob:\n\n   *\n";
    documents.push(parsed("index.rst", toctree, &Namespace::UNNAMED));
    let index = analyzer::build_project_index(&documents, "index.rst", &schema);
    let output = renderer::render_with_assets(
        &documents[0],
        &index,
        path,
        &SiteConfig {
            numfig: true,
            ..SiteConfig::default()
        },
        &renderer::EmbeddedAssets::new(),
        &schema,
        &renderer::EntityTemplates::new(),
    );
    let messages = output
        .broken_links
        .iter()
        .map(renderer::BrokenLink::message);
    (output.html, messages.collect())
}

/// What the one message of `messages` says to write, which ends it if there is
/// nothing to configure instead.
fn told_of_labels(messages: &[String]) -> &str {
    let [message] = messages else {
        panic!("one message: {messages:?}");
    };
    let (_, rest) = message.split_once("write '").expect(message);
    rest.split_once('\'').expect(message).0
}

/// Asserts that `source` in `path` leads to a label of `namespace`.
fn assert_leads_into(namespace: &Namespace, path: &str, source: &str) {
    let (html, broken) = render_beside(std::slice::from_ref(namespace), path, source);
    let page = format!("href=\"in_{}.html#", namespace.name().unwrap_or_default());
    assert!(html.contains(&page), "{source}: {html}");
    assert_eq!(broken, Vec::<String>::new(), "{source}");
}

#[test]
fn test_a_role_leads_to_a_label_of_another_namespace_once_it_has_what_the_message_says() {
    let other = namespace("b");
    for name in ["ref", "any", "numref"] {
        for label in LABELS {
            for (at, (path, source)) in role(name, label).into_iter().enumerate() {
                // Given
                let (_, messages) = render_beside(std::slice::from_ref(&other), path, &source);

                // When
                let (_, pasted) = &role(name, told_of_labels(&messages))[at];

                // Then
                assert_leads_into(&other, path, pasted);
            }
        }
    }
}

#[test]
fn test_a_link_leads_to_a_label_of_another_namespace_once_it_has_what_the_message_says() {
    let other = namespace("b");
    for written in ["#setup", "<#My label>", "#a:odd", "#x#y", "<#lone)>"] {
        // Given
        let source = format!("[x]({written})\n");
        let (_, messages) = render_beside(std::slice::from_ref(&other), "page.md", &source);

        // When
        let pasted = format!("[x]({})\n", told_of_labels(&messages));

        // Then
        assert_leads_into(&other, "page.md", &pasted);
    }
}

/// What names each of [`OTHERS`], as a role and its target.
const REFERENCES_TO_OTHERS: [(&str, &str); 17] = [
    ("term", "Abstract Base Class"),
    ("any", "abstract base class"),
    ("py:mod", "pkg"),
    ("py:func", "pkg.run"),
    ("py:func", ".run"),
    ("any", "run()"),
    ("py:class", ".Runner"),
    ("py:meth", ".Runner.stop"),
    ("any", "stop"),
    ("c:func", "Py_Run"),
    ("any", "Py_Run"),
    ("option", "git log --all"),
    ("option", "git log -n"),
    ("any", "git log --all"),
    ("eq", "euler"),
    ("eq", "50%"),
    ("any", "euler"),
];

#[test]
fn test_a_role_leads_to_any_name_of_another_namespace_once_it_has_what_the_message_says() {
    let other = namespace("b");
    for (name, target) in REFERENCES_TO_OTHERS {
        for (at, (path, source)) in role(name, target).into_iter().enumerate() {
            // Given
            let (_, messages) = render_beside(std::slice::from_ref(&other), path, &source);

            // When
            let (_, pasted) = &role(name, told_of_labels(&messages))[at];

            // Then
            assert_leads_into(&other, path, pasted);
        }
    }
}

#[test]
fn test_a_link_leads_to_any_name_of_another_namespace_once_it_has_what_the_message_says() {
    let other = namespace("b");
    for written in [
        "<#abstract base class>",
        "<#quite \\<sure\\>>",
        "#pkg",
        "#pkg.run",
        "#stop",
        "#Py_Run",
        "<#git log --all>",
        "#euler",
    ] {
        // Given
        let source = format!("[x]({written})\n");
        let (_, messages) = render_beside(std::slice::from_ref(&other), "page.md", &source);

        // When
        let told = told_of_labels(&messages);
        let pasted = if told.starts_with('{') {
            format!("{told}\n")
        } else {
            format!("[x]({told})\n")
        };

        // Then
        assert_leads_into(&other, "page.md", &pasted);
    }
}

#[test]
fn test_a_role_leads_to_any_name_without_a_namespace_once_it_is_what_the_message_says() {
    for (name, target) in REFERENCES_TO_OTHERS {
        for (path, source) in role(name, target) {
            // Given
            let (_, messages) = render_beside(&[Namespace::UNNAMED], path, &source);
            let [message] = messages.as_slice() else {
                panic!("one message: {messages:?}");
            };
            if name == "eq" || target == "euler" {
                let only = "give its library a 'namespace'";
                assert!(message.contains(only), "{message}");
                continue;
            }

            // When
            let (before, told) = message.split_once("the role '").expect(message);
            let (told, _) = told.split_once('\'').expect(message);
            let named = before
                .strip_suffix("' with ")
                .and_then(|it| it.rsplit_once('\''));
            let named = named.map_or(target, |(_, named)| named);

            // Then
            let at = usize::from(path == "page.md");
            let (_, pasted) = &role(told, named)[at];
            assert_leads_into(&Namespace::UNNAMED, path, pasted);
        }
    }
}

/// Nothing can stand before the colon for a namespace without a name.
#[test]
fn test_a_role_leads_to_a_label_without_a_namespace_once_it_is_what_the_message_says() {
    for (path, source, before, after) in [
        ("page.rst", ":ref:`setup`\n", ":", ":`setup`\n"),
        ("page.md", "{ref}`setup`\n", "{", "}`setup`\n"),
        ("page.rst", ":any:`setup`\n", ":", ":`setup`\n"),
        ("page.md", "{any}`setup`\n", "{", "}`setup`\n"),
    ] {
        // Given
        let (_, messages) = render_beside(&[Namespace::UNNAMED], path, source);
        let [message] = messages.as_slice() else {
            panic!("one message: {messages:?}");
        };

        // When
        let (_, role) = message.split_once("the role '").expect(message);
        let (role, _) = role.split_once('\'').expect(message);

        // Then
        assert_leads_into(&Namespace::UNNAMED, path, &format!("{before}{role}{after}"));
    }

    let (_, messages) = render_beside(&[Namespace::UNNAMED], "page.md", "[x](#setup)\n");
    let pasted = format!("{}\n", told_of_labels(&messages));
    assert_leads_into(&Namespace::UNNAMED, "page.md", &pasted);
}

#[test]
fn test_a_prefix_is_proposed_only_for_a_label_that_is_there() {
    let other = namespace("b");
    for (path, source) in role("ref", "nowhere") {
        let (_, messages) = render_beside(std::slice::from_ref(&other), path, &source);
        assert_eq!(messages, ["broken ref 'nowhere'"]);
    }
}
