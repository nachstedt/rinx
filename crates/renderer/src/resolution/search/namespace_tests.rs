//! References of every family into other namespaces, as they are written and as the
//! page shows them.

use rinx_ast::Document;
use rinx_index::ProjectIndex;
use rinx_parser::{ParseCtx, parse};

use crate::render;
use crate::test_support::{index_linking_into_python, names_in, namespace};

/// The document at `doc_path` in the namespace `a` that says `source`.
fn document(doc_path: &str, source: &str) -> Document {
    let mut document = parse(doc_path, source, &ParseCtx::default()).document;
    document.namespace = namespace("a");
    document
}

/// What `source`, one reference, becomes in the namespace `a`, after `before`: the
/// page and id it leads to and its text, or what is reported.
fn shown_after(index: &ProjectIndex, doc_path: &str, before: &str, source: &str) -> String {
    let document = document(doc_path, &format!("{before}{source}\n"));
    let output = render(&document, index, doc_path);
    if let Some(broken) = output.broken_links.first() {
        return broken.message();
    }
    let html = &output.html;
    let link = html.split_once("href=\"").map(|(_, rest)| rest);
    let (href, rest) = link.and_then(|it| it.split_once('"')).expect("a link");
    let (_, text) = rest.split_once('>').expect("the end of the tag");
    let (text, _) = text.split_once("</a>").expect("the end of the link");
    let mut shown = String::new();
    let mut in_tag = false;
    for character in text.chars() {
        match character {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if in_tag => {}
            _ => shown.push(character),
        }
    }
    format!("{href} {shown}")
}

fn shown(index: &ProjectIndex, source: &str) -> String {
    shown_after(index, "index.rst", "", source)
}

/// What each family has in `b`, which `a` has nothing of.
const ONLY_IN_B: [(&str, &str, &str, &str); 7] = [
    ("b", "b.rst", "std:label", "the label"),
    ("b", "b.rst", "std:term", "Global Lock"),
    ("b", "b.rst", "py:function", "pkg.run"),
    ("b", "b.rst", "py:module", "pkg"),
    ("b", "b.rst", "c:function", "PyObject_New"),
    ("b", "b.rst", "std:cmdoption", "git-log.--all"),
    ("b", "b.rst", "equation", "euler"),
];

#[test]
fn test_a_prefix_leads_into_a_namespace_and_is_not_shown() {
    // Given
    let index = names_in(&[], &ONLY_IN_B);

    for (source, expected) in [
        (":ref:`b:The Label`", "b.html#the label The Label"),
        (
            ":term:`b:global lock`",
            "b.html#term-Global Lock global lock",
        ),
        (":func:`b:pkg.run`", "b.html#py:function:pkg.run pkg.run()"),
        (":func:`~b:pkg.run`", "b.html#py:function:pkg.run run()"),
        (":func:`go <b:pkg.run>`", "b.html#py:function:pkg.run go"),
        (":mod:`b:pkg`", "b.html#py:module:pkg pkg"),
        (
            ":c:func:`b:PyObject_New`",
            "b.html#c:function:PyObject_New PyObject_New()",
        ),
        (
            ":option:`b:git log --all`",
            "b.html#std:cmdoption:git-log.--all git log --all",
        ),
        (":eq:`b:euler`", "b.html#equation-euler (1)"),
        (":any:`b:pkg.run`", "b.html#py:function:pkg.run pkg.run"),
        (":any:`b:pkg.run()`", "b.html#py:function:pkg.run pkg.run()"),
        (
            ":any:`b:Global Lock`",
            "b.html#term-Global Lock Global Lock",
        ),
        (":any:`b:euler`", "b.html#equation-euler (1)"),
        (
            ":external:func:`pkg.run`",
            "b.html#py:function:pkg.run pkg.run()",
        ),
        (
            ":external+b:func:`pkg.run`",
            "b.html#py:function:pkg.run pkg.run()",
        ),
        (
            ":external:term:`GLOBAL LOCK`",
            "b.html#term-Global Lock GLOBAL LOCK",
        ),
        (
            ":external+b:option:`git log --all`",
            "b.html#std:cmdoption:git-log.--all git log --all",
        ),
        (":external+b:any:`pkg`", "b.html#py:module:pkg pkg"),
    ] {
        // When / Then
        assert_eq!(shown(&index, source), expected, "{source}");
    }
}

#[test]
fn test_scope_and_suffix_count_only_without_a_prefix() {
    // Given — each in a namespace of its own
    let index = names_in(
        &["py:function"],
        &[
            ("b", "b.rst", "py:function", "pkg.run"),
            ("c", "c.rst", "py:function", "other.run.stop"),
            ("c", "c.rst", "py:function", "x.stop"),
        ],
    );
    let in_module = ".. py:currentmodule:: pkg\n\n";
    let shown = |before, source| shown_after(&index, "index.rst", before, source);

    // When / Then
    let run = "b.html#py:function:pkg.run run()";
    assert_eq!(shown(in_module, ":func:`run`"), run);
    assert_eq!(shown("", ":func:`.run`"), run);
    let several = shown("", ":func:`.stop`");
    assert!(
        several.contains("matches other.run.stop, x.stop"),
        "{several}"
    );
    for source in [":func:`b:run`", ":func:`b:.run`", ":external:func:`run`"] {
        let message = shown(in_module, source);
        assert!(message.starts_with("broken "), "{source}: {message}");
    }
}

#[test]
fn test_the_own_namespace_is_searched_completely_before_the_others() {
    // Given — `a` has a worse match each time
    let index = names_in(
        &["py", "std"],
        &[
            ("a", "a.rst", "py:function", "pkg.run"),
            ("b", "b.rst", "py:function", "run"),
            ("a", "a.rst", "std:term", "API"),
            ("b", "b.rst", "std:term", "api"),
            ("a", "a.rst", "std:term", "word"),
            ("b", "b.rst", "std:label", "word"),
            ("b", "b.rst", "std:term", "both"),
            ("b", "b.rst", "std:label", "both"),
            ("c", "c.rst", "py:function", "deep.exact"),
            ("b", "b.rst", "py:function", "exact"),
        ],
    );

    // When / Then
    for (source, expected) in [
        (":func:`.run`", "a.html#py:function:pkg.run run()"),
        (":func:`run`", "b.html#py:function:run run()"),
        (":term:`api`", "a.html#term-API api"),
        (":any:`word`", "a.html#term-word word"),
        (
            ":any:`both`",
            "broken ambiguous any reference 'both' (could be :std:ref:`b:both` or :std:term:`b:both`)",
        ),
        // Exact before a suffix, in whatever namespace.
        (":func:`.exact`", "b.html#py:function:exact exact()"),
    ] {
        assert_eq!(shown(&index, source), expected, "{source}");
    }
    assert_eq!(shown(&index, ":std:ref:`b:both`"), "b.html#both both");
    assert_eq!(shown(&index, ":std:term:`b:both`"), "b.html#term-both both");
}

#[test]
fn test_a_listed_type_is_contested_across_namespaces_and_another_type_is_not() {
    // Given
    let index = names_in(
        &["py:function", "std:term", "std:cmdoption"],
        &[
            ("a", "a.rst", "py:function", "f"),
            ("b", "b.rst", "py:function", "f"),
            ("a", "a.rst", "py:class", "C"),
            ("b", "b.rst", "py:class", "C"),
            ("a", "a.rst", "std:term", "t"),
            ("b", "b.rst", "std:term", "t"),
            ("a", "a.rst", "std:cmdoption", "-x"),
            ("b", "b.rst", "std:cmdoption", "-x"),
            ("a", "a.rst", "equation", "e"),
            ("b", "b.rst", "equation", "e"),
        ],
    );

    // When / Then
    for (source, expected) in [
        (
            ":func:`f`",
            "broken ambiguous target 'f' (defined in a.rst and b.rst)",
        ),
        (":func:`a:f`", "a.html#py:function:f f()"),
        (":func:`b:f`", "b.html#py:function:f f()"),
        (
            ":any:`f`",
            "broken ambiguous target 'f' (defined in a.rst and b.rst)",
        ),
        (":class:`C`", "a.html#py:class:C C"),
        (
            ":term:`t`",
            "broken ambiguous target 't' (defined in a.rst and b.rst)",
        ),
        (
            ":option:`-x`",
            "broken ambiguous target '-x' (defined in a.rst and b.rst)",
        ),
        (":option:`b:-x`", "b.html#std:cmdoption:-x -x"),
        (":eq:`e`", "a.html#equation-e (1)"),
    ] {
        assert_eq!(shown(&index, source), expected, "{source}");
    }
}

/// What `message` says to write instead, in the order it says it.
fn advised(message: &str) -> Vec<&str> {
    let advice = message.split("write '").skip(1);
    advice
        .map(|it| it.split_once('\'').expect("the end of the advice").0)
        .collect()
}

#[test]
fn test_the_advice_for_a_missing_prefix_leads_there_when_it_is_followed() {
    // Given
    let index = names_in(&[], &ONLY_IN_B);

    for (role, target, entry_type) in [
        ("ref", "the label", "std:label"),
        ("term", "global lock", "std:term"),
        ("func", ".run", "py:function"),
        ("any", "run", "py:function"),
        ("mod", "pkg", "py:module"),
        ("c:func", "PyObject_New", "c:function"),
        ("option", "git log --all", "std:cmdoption"),
        ("any", "git log --all", "std:cmdoption"),
        ("eq", "euler", ""),
        ("any", "euler", ""),
    ] {
        // When
        let source = format!(":{role}:`{target}`");
        let message = shown(&index, &source);
        let in_markdown = shown_after(&index, "index.md", "", &format!("{{{role}}}`{target}`"));

        // Then
        assert_eq!(message, in_markdown, "the same in both formats");
        let advice = advised(&message);
        assert_eq!(advice.len(), 1, "{message}");
        let found = shown(&index, &format!(":{role}:`{}`", advice[0]));
        assert!(found.starts_with("b.html#"), "{source}: {message}: {found}");
        if entry_type.is_empty() {
            assert!(message.contains("the namespace 'b' has it as an equation: write"));
            assert!(!message.contains("unprefixed_types"), "{message}");
            continue;
        }
        let allow = format!("add '{entry_type}' to unprefixed_types");
        assert!(message.contains(&allow), "{message}");
        let listing = names_in(&[entry_type], &ONLY_IN_B);
        let found = shown(&listing, &source);
        assert!(found.starts_with("b.html#"), "{source}: {found}");
    }
}

#[test]
fn test_the_advice_for_a_markdown_link_leads_there_when_it_is_followed() {
    // Given
    let index = names_in(&[], &ONLY_IN_B);
    let shown = |source: &str| shown_after(&index, "index.md", "", source);

    for (destination, advice, text) in [
        ("<#the label>", "inv:b:std:label#the%20label", "the label"),
        (
            "<#global lock>",
            "inv:b:std:term#Global%20Lock",
            "Global Lock",
        ),
        ("#pkg.run", "#b:pkg.run", "pkg.run"),
        ("#run", "#b:pkg.run", "pkg.run"),
        (
            "<#git log --all>",
            "inv:b:std:cmdoption#git-log.--all",
            "git-log.--all",
        ),
        ("#euler", "#b:euler", "(1)"),
    ] {
        // When
        let message = shown(&format!("[]({destination})"));

        // Then
        assert_eq!(advised(&message), [advice], "{message}");
        let found = shown(&format!("[]({advice})"));
        assert!(found.starts_with("b.html#"), "{message}: {found}");
        assert!(found.ends_with(&format!(" {text}")), "{found}");
    }
}

#[test]
fn test_the_advice_names_every_namespace_with_what_it_has() {
    // Given
    let index = names_in(
        &[],
        &[
            ("b", "b.rst", "py:function", "x"),
            ("b", "b.rst", "std:term", "x"),
            ("c", "c.rst", "std:label", "x"),
            ("", "d.rst", "py:function", "y"),
            ("", "d.rst", "equation", "z"),
            ("", "d.rst", "py:function", "w"),
            ("c", "c.rst", "py:function", "w"),
            ("b", "b.rst", "std:term", "half"),
            ("c", "c.rst", "std:term", "half"),
            ("c", "c2.rst", "std:term", "half"),
        ],
    );

    // When / Then
    for (source, expected) in [
        (
            ":any:`x`",
            "broken any reference 'x' (the namespace 'b' has it as std:term and py:function and \
             the namespace 'c' has it as std:label: write :std:term:`b:x` or :py:func:`b:x`, or \
             write 'c:x')",
        ),
        (
            ":func:`y`",
            "broken domain object 'y' (referenced as py:function; the namespace without a name has \
             it as py:function: write it with the role 'external:py:func', or add 'py:function' \
             to unprefixed_types in rinx.toml)",
        ),
        (
            ":eq:`z`",
            "broken equation 'z' (the namespace without a name has it as an equation: \
             give its library a 'namespace', to write in front of it)",
        ),
        // To list the type would not help: `c` has it twice.
        (
            ":term:`half`",
            "broken term 'half' (the namespace 'b' has it as std:term: write 'b:half')",
        ),
        // `:external:` would search both.
        (
            ":func:`w`",
            "broken domain object 'w' (referenced as py:function; the namespace without a name and \
             the namespace 'c' have it as py:function: give its library a 'namespace', to write \
             in front of it, or write 'c:w')",
        ),
    ] {
        assert_eq!(shown(&index, source), expected, "{source}");
    }
    assert_eq!(
        shown(&index, ":external:py:func:`y`"),
        "d.html#py:function:y y()"
    );
    assert_eq!(shown(&index, ":std:term:`b:x`"), "b.html#term-x x");
    assert_eq!(shown(&index, ":py:func:`b:x`"), "b.html#py:function:x x()");
    let in_markdown = shown_after(&index, "index.md", "", "[](#x)");
    assert_eq!(
        advised(&in_markdown),
        ["inv:b:std:term#x", "#c:x"],
        "{in_markdown}"
    );
    assert!(
        in_markdown.contains("or 'inv:b:py:function#x'"),
        "{in_markdown}"
    );
}

#[test]
fn test_the_advice_for_a_namespace_without_a_name_is_a_role_for_each_thing() {
    // Given
    let index = names_in(
        &[],
        &[
            ("", "d.rst", "std:term", "both"),
            ("", "d.rst", "py:function", "both"),
            ("", "d.rst", "std:term", "plain"),
            ("", "d.rst", "equation", "plain"),
            ("", "d.rst", "std:term", "named"),
            ("", "d.rst", "equation by name", "named"),
        ],
    );

    // When / Then
    for (source, expected) in [
        (
            ":any:`both`",
            "broken any reference 'both' (the namespace without a name has it as std:term and \
             py:function: write :external:std:term:`both` or :external:py:func:`both`)",
        ),
        // No role leads to that equation.
        (
            ":any:`plain`",
            "broken any reference 'plain' (the namespace without a name has it as std:term and \
             an equation: give its library a 'namespace', to write in front of it)",
        ),
        (
            ":any:`named`",
            "broken any reference 'named' (the namespace without a name has it as std:term and \
             std:label: write :external:std:term:`named` or :external:std:ref:`named`)",
        ),
    ] {
        assert_eq!(shown(&index, source), expected, "{source}");
    }
    for (advice, anchor) in [
        (":external:std:term:`both`", "term-both"),
        (":external:py:func:`both`", "py:function:both"),
        (":external:std:term:`named`", "term-named"),
        (":external:std:ref:`named`", "named"),
    ] {
        let found = shown(&index, advice);
        assert!(found.starts_with(&format!("d.html#{anchor} ")), "{found}");
    }
    let in_markdown = shown_after(&index, "index.md", "", "[](#named)");
    assert!(
        in_markdown.contains("{external:std:ref}`named`"),
        "{in_markdown}"
    );
}

#[test]
fn test_an_inventory_comes_after_every_namespace() {
    // Given
    let mut index = names_in(
        &["py", "std"],
        &[
            ("b", "b.rst", "py:class", "dict"),
            ("b", "b.rst", "std:term", "bytecode"),
        ],
    );
    index.external_inventories = index_linking_into_python().external_inventories;

    // When / Then
    for (source, expected) in [
        (":class:`dict`", "b.html#py:class:dict dict"),
        (":term:`bytecode`", "b.html#term-bytecode bytecode"),
        (
            ":class:`python:dict`",
            "https://docs.python.org/3/library/stdtypes.html#dict dict",
        ),
        (
            ":exc:`ValueError`",
            "https://docs.python.org/3/library/exceptions.html#ValueError ValueError",
        ),
    ] {
        assert_eq!(shown(&index, source), expected, "{source}");
    }
}

#[test]
fn test_a_name_that_differs_in_case_is_suggested_where_it_needs_no_prefix() {
    // Given
    let definitions = [
        ("b", "b.rst", "c:function", "PyObject_New"),
        ("b", "b.rst", "std:cmdoption", "-X"),
    ];
    let messages = |listed: &[&str]| {
        let index = names_in(listed, &definitions);
        [":c:func:`pyobject_new`", ":option:`-x`"].map(|source| shown(&index, source))
    };

    // When / Then
    let [function, option] = messages(&["c", "std"]);
    assert!(function.contains("PyObject_New"), "{function}");
    assert!(option.contains("-X"), "{option}");
    let [function, option] = messages(&[]);
    assert!(!function.contains("PyObject_New"), "{function}");
    assert!(!option.contains("-X"), "{option}");
}

#[test]
fn test_the_tooltip_of_a_module_is_that_of_its_namespace() {
    // Given
    let index = names_in(
        &[],
        &[
            ("a", "a.rst", "py:module", "pkg"),
            ("b", "b.rst", "py:module", "pkg"),
        ],
    );

    // When / Then
    for (doc_path, source, of) in [
        ("index.rst", ":mod:`pkg`", "a"),
        ("index.rst", ":mod:`b:pkg`", "b"),
        ("index.rst", ":any:`b:pkg`", "b"),
        ("index.md", "[](#b:pkg)", "b"),
    ] {
        let output = render(&document(doc_path, source), &index, doc_path);
        let tooltip = format!("title=\"pkg: the one of {of}\"");
        assert!(output.html.contains(&tooltip), "{source}: {}", output.html);
    }
}

#[test]
fn test_an_inv_link_finds_every_family_of_a_namespace() {
    // Given
    let index = names_in(&[], &ONLY_IN_B);
    let shown = |source: &str| shown_after(&index, "index.md", "", source);

    // When / Then
    for (source, expected) in [
        ("inv:b#pkg.run", "b.html#py:function:pkg.run pkg.run"),
        ("inv:b:py#*", "two"),
        (
            "inv:b:c:function#Py*",
            "b.html#c:function:PyObject_New PyObject_New",
        ),
        (
            "inv:b:std:term#Global*",
            "b.html#term-Global Lock Global Lock",
        ),
        (
            "inv:b:std:cmdoption#*all",
            "b.html#std:cmdoption:git-log.--all git-log.--all",
        ),
        (
            "inv:#PyObject_New",
            "b.html#c:function:PyObject_New PyObject_New",
        ),
    ] {
        let found = shown(&format!("[](<{source}>)"));
        if expected == "two" {
            let candidates = "(could be inv:b:py:module#pkg, inv:b:py:function#pkg.run)";
            assert!(found.ends_with(candidates), "{found}");
        } else {
            assert_eq!(found, expected, "{source}");
        }
    }
    let missed = shown("[](inv:b:std:term#nope)");
    assert!(
        missed.contains("no inventory lists such a name"),
        "{missed}"
    );
}

#[test]
fn test_a_number_reference_finds_no_name_without_a_number() {
    // Given — `b` has the label, but on nothing that has a number
    let index = names_in(&[], &ONLY_IN_B);

    // When
    let message = shown(&index, ":numref:`the label`");

    // Then
    assert!(!message.contains("namespace"), "{message}");
}

#[test]
fn test_the_editor_is_told_of_the_same_definition() {
    // Given
    let index = names_in(&[], &ONLY_IN_B);
    let config = crate::config::SiteConfig::default();
    let schema = rinx_entity::EntitySchema::empty();

    for (source, title) in [
        (":ref:`b:The Label`", "The Label"),
        (":term:`b:global lock`", "Global Lock"),
        (":func:`b:pkg.run`", "pkg.run"),
        (":option:`b:git log --all`", "git-log.--all"),
        (":eq:`b:euler`", "(1)"),
        (":any:`b:pkg.run()`", "pkg.run"),
    ] {
        let document = document("index.rst", source);
        let resolver = crate::ReferenceResolver::new(&document, &index, &config, &schema);
        let Some(rinx_ast::Node::Paragraph {
            content: inlines, ..
        }) = document.nodes.first()
        else {
            panic!("a paragraph");
        };

        // When
        let target = resolver.resolve(&inlines[0]).expect("it resolves");

        // Then
        assert_eq!(target.title, title, "{source}");
        assert!(target.definition.is_some(), "{source}");
    }
}
