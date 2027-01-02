//! Tests for what a rename rewrites and refuses.

use super::*;

fn label(name: &str) -> Renamed {
    Renamed::of(Some(&DefinitionKey::Label(TargetName::new(name)))).expect("a label")
}

fn entity(id: &str) -> Renamed {
    Renamed::of(Some(&DefinitionKey::Entity(EntityId::new(id).unwrap()))).expect("an entity")
}

fn at(line: u32, column: u32) -> Position {
    Position::new(line, column)
}

/// What `use_name_place` finds written in `text` for a use spanning the
/// whole of its first line.
fn name_in(form: &UseForm, text: &str) -> Option<String> {
    let width = u32::try_from(text.lines().next()?.chars().count()).ok()?;
    use_name_place(form, text, at(1, 1), at(1, width + 1)).map(|place| place.written)
}

#[test]
fn test_of_admits_labels_equations_and_entities_only() {
    // Given
    let name = TargetName::new("x");

    // When / Then
    assert!(Renamed::of(Some(&DefinitionKey::Label(name.clone()))).is_ok());
    assert!(Renamed::of(Some(&DefinitionKey::Equation(name.clone()))).is_ok());
    assert_eq!(Renamed::of(None), Err(RenameRefusal::Document));
    assert_eq!(
        Renamed::of(Some(&DefinitionKey::Term(rinx_ast::TermName::new("x")))),
        Err(RenameRefusal::Term)
    );
}

#[test]
fn test_is_named_by_normalizes_a_label_and_reads_an_entity_as_its_label_too() {
    // When / Then
    assert!(label("getting started").is_named_by("Getting  Started"));
    assert!(!label("install").is_named_by("setup"));
    assert!(entity("REQ_1").is_named_by("REQ_1"));
    assert!(entity("REQ_1").is_named_by("req_1"));
    assert!(!entity("REQ_1").is_named_by("REQ_2"));
}

#[test]
fn test_has_id_knows_what_a_page_calls_a_label_or_an_entity() {
    // When / Then
    assert!(label("My Label").has_id("my-label"));
    assert!(!label("My Label").has_id("my label"));
    assert!(entity("REQ_1").has_id(&rinx_ast::entity_anchor("REQ_1")));
    assert!(!entity("REQ_1").has_id("REQ_1"));
}

#[test]
fn test_check_new_name_trims_and_keys_the_new_name() {
    // When
    let checked = label("install").check_new_name("  Setup Guide ");

    // Then
    assert_eq!(
        checked,
        Ok((
            "Setup Guide".to_string(),
            Renamed::Label(TargetName::new("setup guide"))
        ))
    );
}

#[test]
fn test_check_new_name_refuses_what_cannot_stand_where_the_name_does() {
    // When / Then
    for refused in ["", "a`b", "a <b>", "a\\b", "~a", "!a", "two\nlines"] {
        assert!(
            matches!(
                label("install").check_new_name(refused),
                Err(RenameRefusal::InvalidName { .. })
            ),
            "{refused:?}"
        );
    }
    assert!(matches!(
        entity("REQ_1").check_new_name("not an id"),
        Err(RenameRefusal::InvalidName { .. })
    ));
}

#[test]
fn test_use_name_place_finds_a_role_s_target() {
    // When / Then — bare, titled, marked, and across a line break
    assert_eq!(
        name_in(&UseForm::Role, ":ref:`install`"),
        Some("install".to_string())
    );
    assert_eq!(
        name_in(&UseForm::Role, ":ref:`Mise en place < install >`"),
        Some("install".to_string())
    );
    assert_eq!(
        name_in(&UseForm::Role, ":any:`~fig-a`"),
        Some("fig-a".to_string())
    );
    let wrapped = "See :ref:`the\n   guide <install>` now.\n";
    let place = use_name_place(&UseForm::Role, wrapped, at(1, 5), at(2, 20)).expect("a place");
    assert_eq!(
        (place.start, place.end, place.written.as_str()),
        (at(2, 11), at(2, 18), "install")
    );
}

#[test]
fn test_use_name_place_finds_a_named_reference_s_name() {
    // Given
    let named = UseForm::Named(TargetName::new("install"));

    // When / Then
    assert_eq!(name_in(&named, "install_"), Some("install".to_string()));
    assert_eq!(name_in(&named, "`Install`_"), Some("Install".to_string()));
    assert_eq!(
        name_in(&named, "`the guide <install_>`_"),
        Some("install".to_string())
    );
    assert_eq!(
        name_in(&named, ".. _docs: install_"),
        Some("install".to_string())
    );
    assert_eq!(
        name_in(&named, ".. _docs: `the guide`_"),
        Some("the guide".to_string())
    );
    assert_eq!(
        name_in(&named, "`the guide <install_>`__"),
        Some("install".to_string())
    );
    assert_eq!(
        name_in(&named, ".. __: install_"),
        Some("install".to_string())
    );
    assert_eq!(
        name_in(&named, "__ `the guide`_"),
        Some("the guide".to_string())
    );
    assert_eq!(name_in(&named, "`site <https://example.org>`_"), None);
}

#[test]
fn test_use_name_place_finds_the_alias_of_a_target_whose_name_holds_a_colon() {
    // Given
    let named = UseForm::Named(TargetName::new("install"));

    // When / Then
    assert_eq!(
        name_in(&named, ".. _py:docs: install_"),
        Some("install".to_string())
    );
    assert_eq!(
        name_in(&named, ".. _`py: docs`: install_"),
        Some("install".to_string())
    );
}

#[test]
fn test_a_bare_reference_gains_backquotes_for_a_name_that_needs_them() {
    // Given
    let named = UseForm::Named(TargetName::new("install"));
    let bare = use_name_place(&named, "install_", at(1, 1), at(1, 9)).expect("a place");
    let quoted = use_name_place(&named, "`install`_", at(1, 1), at(1, 11)).expect("a place");

    // When / Then
    assert_eq!(bare.replacement("setup-guide"), "setup-guide");
    assert_eq!(bare.replacement("setup guide"), "`setup guide`");
    assert_eq!(bare.replacement("größe"), "größe");
    // A vowel sign is a combining mark, which ends a docutils name
    assert_eq!(bare.replacement("\u{939}\u{93e}"), "`\u{939}\u{93e}`");
    assert_eq!(quoted.replacement("setup guide"), "setup guide");
}

#[test]
fn test_use_name_place_finds_a_listed_id_and_an_exact_name() {
    // Given
    let text = ".. req:: Two\n   :links: REQ_0, REQ_1\n";

    // When
    let relation = use_name_place(&UseForm::ListedId, text, at(2, 19), at(2, 24));
    let exact = use_name_place(&UseForm::Name, "REQ_1", at(1, 1), at(1, 6));

    // Then
    assert_eq!(
        relation.map(|place| (place.start, place.end)),
        Some((at(2, 19), at(2, 24)))
    );
    assert_eq!(exact.map(|place| place.written), Some("REQ_1".to_string()));
}

#[test]
fn test_use_name_place_is_none_for_a_toctree_entry_or_an_anonymous_reference() {
    // When / Then
    assert_eq!(name_in(&UseForm::Anonymous, "`the guide`__"), None);
    assert_eq!(name_in(&UseForm::TocEntry, "setup"), None);
}

#[test]
fn test_definition_name_place_is_the_range_the_parser_recorded() {
    // When
    let place = definition_name_place(
        "Intro\n\n.. _install:\n",
        NameRange {
            start: at(3, 5),
            end: at(3, 12),
        },
    );

    // Then
    assert_eq!(
        place.map(|place| place.written),
        Some("install".to_string())
    );
}

#[test]
fn test_refusals_say_what_to_do() {
    // When / Then
    assert_eq!(
        RenameRefusal::Document.to_string(),
        "a document is renamed by renaming its file"
    );
    assert_eq!(
        RenameRefusal::Stale {
            path: PathBuf::from("/w/a.rst"),
            line: 3,
            name: "install".to_string(),
        }
        .to_string(),
        "line 3 of /w/a.rst no longer reads as 'install'; save it and try again"
    );
    assert_eq!(
        RenameRefusal::Unplaced {
            path: PathBuf::from("/w/a.md"),
            line: 3,
            name: "install".to_string(),
        }
        .to_string(),
        "'install' is in what line 3 of /w/a.md writes in HTML or inserts by a substitution, \
         which a rename does not edit; change it there by hand first"
    );
}

/// The name in the destination `written` of a link, and what it is replaced by
/// when it is renamed to `new`.
fn in_destination(written: &str, new: &str) -> Option<(String, String)> {
    let end = u32::try_from(written.chars().count() + 1).expect("a column");
    let place = use_name_place(&UseForm::Link(None), written, at(1, 1), at(1, end))?;
    let replaced = with_new_name(written, &[&place], new);
    Some((place.written, replaced))
}

#[test]
fn test_use_name_place_finds_the_name_in_a_link_s_destination() {
    // Given — each destination with the name in it, and with `a b)` for that
    let cases = [
        ("#install", "install", "#a%20b%29"),
        ("<#in stall>", "in stall", "<#a b)>"),
        ("project:#in%20stall", "in stall", "project:#a%20b%29"),
        ("b.md#in\\_stall", "in_stall", "b.md#a%20b%29"),
        ("install", "install", "#a%20b%29"),
        ("<install>", "install", "<#a b)>"),
    ];

    for (written, name, renamed) in cases {
        // When / Then
        let expected = Some((name.to_string(), renamed.to_string()));
        assert_eq!(in_destination(written, "a b)"), expected, "{written}");
    }
    // A namespace may be what it searches, but one with a wildcard names nothing.
    for (written, renamed) in [("inv:#a", "inv:#b"), ("inv:ext#a", "inv:ext#b")] {
        let found = in_destination(written, "b");
        assert_eq!(found, Some(("a".to_string(), renamed.to_string())));
    }
    assert_eq!(in_destination("inv:ext#a*", "b"), None);
}

#[test]
fn test_with_new_name_replaces_names_on_several_lines() {
    // Given — two names on the second line, behind characters of several bytes
    let text = "a\n\u{1f600}\u{e9} x_ :ref:`x`\n";
    let bare = use_name_place(
        &UseForm::Named(TargetName::new("x")),
        text,
        at(2, 4),
        at(2, 6),
    );
    let role = use_name_place(&UseForm::Role, text, at(2, 7), at(2, 15));
    let (bare, role) = (bare.expect("a name"), role.expect("a name"));

    // When
    let renamed = with_new_name(text, &[&bare, &role], "y z");

    // Then
    assert_eq!(renamed, "a\n\u{1f600}\u{e9} `y z`_ :ref:`y z`\n");
}

#[test]
fn test_reads_as_before_compares_the_markup_that_was_found() {
    // Given
    let syntax = |text: &str| {
        let ctx = rinx_parser::ParseCtx::with_domain(rinx_ast::Domain::Py);
        rinx_parser::parse("a.md", text, &ctx).source_map.syntax
    };
    let before = syntax("{ref}`a` and {ref}`b`");

    // When / Then
    assert!(reads_as_before(
        &before,
        &syntax("{ref}`a b` and\n{ref}`b`")
    ));
    assert!(!reads_as_before(&before, &syntax("{ref}`a`` and {ref}`b`")));
}

#[test]
fn test_behind_prefix_is_the_place_of_the_name_alone() {
    // Given
    let place = |form, text: &str| {
        let end = at(1, u32::try_from(text.chars().count()).unwrap() + 1);
        use_name_place(form, text, at(1, 1), end).unwrap()
    };
    let role = ":ref:`x <ext:a:b>`";
    let bare = "ext:a";
    let encoded = "#%65xt:a";
    let link = UseForm::Link(None);

    // When
    let in_role = place(&UseForm::Role, role).behind_prefix("ext", role);
    let in_link = place(&link, bare).behind_prefix("ext", bare).unwrap();
    let in_encoded = place(&link, encoded);

    // Then
    let in_role = in_role.unwrap();
    assert_eq!(in_role.written, "a:b");
    assert_eq!((in_role.start, in_role.end), (at(1, 14), at(1, 17)));
    assert_eq!(in_link.replacement("new"), "new");
    assert_eq!(in_encoded.written, "ext:a");
    assert_eq!(in_encoded.behind_prefix("ext", encoded), None);
    assert_eq!(place(&link, bare).behind_prefix("other", bare), None);
}
