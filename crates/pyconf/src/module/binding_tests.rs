//! How the reader binds a name at the top level: assignments, their targets
//! and their values.

use super::test_support::*;
use crate::position::Position;
use crate::reading::{BoundValue, EntryValue, PartialValue};
use crate::value::ValueKind;

#[test]
fn test_read_module_binds_a_name_to_a_literal() {
    // When
    let reading = read_module("project = 'Python'\nnumfig = True\n");

    // Then
    assert_eq!(literal(&reading, "project"), Some(string("Python")));
    assert_eq!(literal(&reading, "numfig"), Some(ValueKind::Bool(true)));
    assert_eq!(reading.error, None);
}

#[test]
fn test_read_module_records_where_a_name_is_bound() {
    // When
    let reading = read_module("\n\nroot_doc = 'contents'\n");

    // Then
    let binding = reading.binding("root_doc").expect("a binding");
    assert_eq!(binding.target.start, Position { line: 3, column: 1 });
    assert_eq!(binding.target.end, Position { line: 3, column: 9 });
    let BoundValue::Literal(value) = &binding.value else {
        panic!("not a literal");
    };
    assert_eq!(
        value.span.start,
        Position {
            line: 3,
            column: 12
        }
    );
}

#[test]
fn test_read_module_keeps_the_last_top_level_assignment() {
    // When
    let reading = read_module("html_theme = 'alabaster'\nhtml_theme = 'furo'\n");

    // Then
    assert_eq!(literal(&reading, "html_theme"), Some(string("furo")));
}

#[test]
fn test_read_module_forgets_modifications_a_reassignment_replaces() {
    // When
    let reading = read_module("x = []\nx.append(1)\nx = ['a']\n");

    // Then
    assert_eq!(modification_lines(&reading, "x"), Vec::<usize>::new());
}

#[test]
fn test_read_module_binds_a_computed_value_as_unread() {
    // When
    let reading = read_module(
        "import os\nversion = os.getenv('V')\nshort = f'{version}'\nlong = version + '.1'\n",
    );

    // Then
    assert!(is_unread(&reading, "version"));
    assert!(is_unread(&reading, "short"));
    assert!(is_unread(&reading, "long"));
}

#[test]
fn test_read_module_spans_an_unread_value() {
    // When
    let reading = read_module("x = compute(1)\n");

    // Then
    let Some(BoundValue::Unread(span)) = reading.binding("x").map(|binding| &binding.value) else {
        panic!("not unread");
    };
    assert_eq!((span.start.column, span.end.column), (5, 15));
}

#[test]
fn test_read_module_reads_an_annotated_assignment() {
    // When
    let reading = read_module("language: str = 'en'\ntoday: str\n");

    // Then
    assert_eq!(literal(&reading, "language"), Some(string("en")));
    assert!(reading.binding("today").is_none());
}

#[test]
fn test_read_module_binds_every_target_of_a_chained_assignment() {
    // When
    let reading = read_module("a = b = 'x'\n");

    // Then
    assert_eq!(literal(&reading, "a"), Some(string("x")));
    assert_eq!(literal(&reading, "b"), Some(string("x")));
}

#[test]
fn test_read_module_binds_unpacked_names_as_unread() {
    // When
    let reading = read_module("version, release = get_version_info()\n(a, [b, *c]) = 1, (2, 3)\n");

    // Then
    for name in ["version", "release", "a", "b", "c"] {
        assert!(is_unread(&reading, name), "{name}");
    }
}

#[test]
fn test_read_module_does_not_take_a_lambda_default_for_an_assignment() {
    // When
    let reading = read_module("key = lambda item=1: item\n");

    // Then
    assert!(is_unread(&reading, "key"));
    assert!(reading.binding("item").is_none());
}

#[test]
fn test_read_module_ignores_a_keyword_argument() {
    // When
    let reading = read_module("setup(name='x')\n");

    // Then
    assert!(reading.binding("name").is_none());
}

#[test]
fn test_read_module_unbinds_a_name_deleted_at_the_top_level() {
    // When
    let reading = read_module("tmp = 1\nkept = 2\ndel tmp, kept[0]\n");

    // Then
    assert!(reading.binding("tmp").is_none());
    assert_eq!(modification_lines(&reading, "kept"), [3]);
}

#[test]
fn test_read_module_reads_statements_separated_by_semicolons() {
    // When
    let reading = read_module("a = 1; b = 'two'\n");

    // Then
    assert_eq!(literal(&reading, "a"), Some(ValueKind::Int(1)));
    assert_eq!(literal(&reading, "b"), Some(string("two")));
}

#[test]
fn test_read_module_ignores_statements_that_bind_nothing() {
    // When
    let reading =
        read_module("pass\nassert x == 1\nglobal y\nprint(z)\n@decorator\ndef f(): pass\n");

    // Then
    assert_eq!(
        reading.bindings.keys().collect::<Vec<_>>(),
        ["f"],
        "only the function is bound"
    );
}

#[test]
fn test_read_module_keeps_what_it_read_before_a_syntax_error() {
    // When
    let reading = read_module("project = 'P'\nbroken = [1,\nlater = 2\n");

    // Then
    assert_eq!(literal(&reading, "project"), Some(string("P")));
    assert!(reading.binding("broken").is_none());
    assert!(reading.binding("later").is_none());
    assert!(reading.error.is_some());
}

#[test]
fn test_read_module_reads_a_soft_keyword_as_a_name() {
    // When
    let reading = read_module("match = 'x'\ntype = 1\n");

    // Then
    assert_eq!(literal(&reading, "match"), Some(string("x")));
    assert_eq!(literal(&reading, "type"), Some(ValueKind::Int(1)));
}

#[test]
fn test_read_module_keeps_the_literal_keys_of_a_dict_with_computed_values() {
    // When — CPython's `extlinks`, one of whose values names a variable
    let reading = read_module(
        "extlinks = {\n    \"pypi\": (\"https://pypi.org/project/%s/\", \"%s\"),\n    \"source\": (SOURCE_URI, \"%s\"),\n}\n",
    );

    // Then
    assert_eq!(literal(&reading, "extlinks"), None);
    assert_eq!(
        dict_keys(&reading, "extlinks"),
        Some(vec![string("pypi"), string("source")])
    );
}

#[test]
fn test_read_module_keeps_a_dict_keys_once_each() {
    // When
    let reading = read_module("d = {'a': f(1), 'a': f(2), 'b': [x for x in y]}\n");

    // Then
    assert_eq!(
        dict_keys(&reading, "d"),
        Some(vec![string("a"), string("b")])
    );
}

#[test]
fn test_read_module_reads_no_keys_of_what_is_no_plain_dict_display() {
    // Given — a comprehension, a missing value, a dict followed by more, and a
    // call
    for value in [
        "{k: f(k) for k in keys}",
        "{'a': }",
        "{'a': f(), , 'b': 1}",
        "{'a': f()} | other",
        "dict(a=f())",
    ] {
        // When
        let reading = read_module(&format!("d = {value}\n"));

        // Then
        assert!(is_unread(&reading, "d"), "{value}");
    }
}

#[test]
fn test_read_module_reads_a_dict_with_keys_it_does_not_know() {
    // Given — a computed key, one with a colon of its own, and unpacked mappings
    let cases = [
        ("{key: 1, 'b': 2}", vec!["b"], vec![6]),
        ("{'b': f(), f'{x}': 1, **base}", vec!["b"], vec![16, 27]),
        ("{(lambda: 1): 1, 'c': 1}", vec!["c"], vec![6]),
        ("{lambda x: 1: 1, 'c': 1}", vec!["c"], vec![6]),
        ("{**base}", vec![], vec![6]),
    ];

    for (value, keys, unknown) in cases {
        // When
        let reading = read_module(&format!("d = {value}\n"));

        // Then
        let Some(BoundValue::Partial {
            value: PartialValue::Dict(dict),
            ..
        }) = reading.binding("d").map(|it| &it.value)
        else {
            panic!("no dict: {value}");
        };
        let read: Vec<_> = dict.entries.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(read, keys.into_iter().map(Some).collect::<Vec<_>>());
        let places: Vec<_> = dict.unknown.iter().map(|it| it.start.column).collect();
        assert_eq!(places, unknown, "{value}");
    }
}

#[test]
fn test_read_module_reads_a_dict_within_a_dict_as_far_as_it_can() {
    // Given
    let nested = |depth: usize| format!("x = {}f(){}\n", "{'a': ".repeat(depth), "}".repeat(depth));
    let levels = |source: &str| {
        let reading = read_module(source);
        let Some(BoundValue::Partial {
            value: PartialValue::Dict(dict),
            ..
        }) = reading.binding("x").map(|it| &it.value)
        else {
            panic!("no dict");
        };
        let mut levels = 1;
        let mut dict = dict;
        while let EntryValue::Partial(PartialValue::Dict(inner)) = &dict.entries[0].1 {
            levels += 1;
            dict = inner;
        }
        (levels, dict.entries[0].1.clone())
    };

    // When / Then — no deeper than a literal is read
    assert!(matches!(levels(&nested(3)), (3, EntryValue::Call { .. })));
    assert_eq!(levels(&nested(150)), (100, EntryValue::Unread));
}

#[test]
fn test_read_module_stops_at_brackets_nested_without_end() {
    // Given — targets that nest one unpacking per bracket
    let depth = 100_000;
    let source = format!("a = 1\n{}b{} = 2\n", "(".repeat(depth), ",)".repeat(depth));

    // When
    let reading = read_module(&source);

    // Then — what stands above is read, and the error is reported
    assert_eq!(literal(&reading, "a"), Some(ValueKind::Int(1)));
    assert!(reading.binding("b").is_none());
    assert!(reading.error.is_some());
}

#[test]
fn test_read_module_unpacks_targets_nested_as_deep_as_python_allows() {
    // Given
    let source = format!("{}b{} = 2\n", "(".repeat(200), ",)".repeat(200));

    // When / Then
    assert!(is_unread(&read_module(&source), "b"));
}

#[test]
fn test_read_module_reads_the_entries_of_a_dict_it_can_read() {
    // Given
    let source = "x = {\n    'a': 1,\n    'b': release,\n    'c': datetime.date(2026, (1), 2),\n    \
                  'd': f(), 'e': f(x=1), 'f': f(1)(2), 'g': (f)(1), 'a': (2,), 'h': f((1, 2),),\n    \
                  'i': {'j': release, 'k': 1},\n}\n";

    // When
    let reading = read_module(source);

    // Then
    let Some(BoundValue::Partial {
        value: PartialValue::Dict(dict),
        ..
    }) = reading.binding("x").map(|it| &it.value)
    else {
        panic!("no dict");
    };
    let shown: Vec<String> = dict
        .entries
        .iter()
        .map(|(key, value)| {
            let key = key.as_str().unwrap_or_default();
            match value {
                EntryValue::Literal(value) => format!("{key} {:?}", value.as_sequence().is_some()),
                EntryValue::Call { name, arguments } => {
                    format!("{key} {name} {}", arguments.len())
                }
                EntryValue::Partial(PartialValue::Dict(dict)) => {
                    format!("{key} dict {}", dict.entries.len())
                }
                EntryValue::Partial(PartialValue::Sequence(_)) => format!("{key} sequence"),
                EntryValue::Unread => format!("{key} unread"),
            }
        })
        .collect();
    assert_eq!(
        shown,
        [
            "a true",
            "b unread",
            "c datetime.date 3",
            "d f 0",
            "e unread",
            "f unread",
            "g unread",
            "h f 1",
            "i dict 2",
        ]
    );
}

#[test]
fn test_read_module_reads_a_file_with_a_byte_order_mark() {
    // When
    let reading = read_module("\u{feff}project = 'P'\n");

    // Then
    assert_eq!(literal(&reading, "project"), Some(string("P")));
    let start = reading.binding("project").map(|it| it.target.start);
    assert_eq!(start, Some(Position::START));
}
