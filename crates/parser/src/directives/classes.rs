//! Reading the names of a class option, which every `:class:`-like option
//! holds, `.. role::` gives and an element of HTML in Markdown has.
//!
//! Classes that `MyST-Parser` takes from attributes in braces do not come here:
//! it keeps those as written.

use rinx_ast::section_slug;

/// One class name as docutils' `make_id` spells it, so that `Foo_Bar` becomes
/// `foo-bar`, or `None` when nothing is left, which docutils refuses.
pub(in crate::directives) fn normalize_class_name(name: &str) -> Option<String> {
    Some(section_slug(name)).filter(|normalized| !normalized.is_empty())
}

/// The names in `value` as docutils' `class_option` spells them, and what is
/// wrong with those that no class name can be made of, if there are any.
///
/// docutils refuses the whole directive for one such name. Here only that name
/// is lost.
pub(crate) fn read_class_names(value: &str) -> (Vec<String>, Option<String>) {
    let mut names = Vec::new();
    let mut refused = Vec::new();
    for written in value.split_whitespace() {
        match normalize_class_name(written) {
            Some(name) => names.push(name),
            None => refused.push(format!("'{written}'")),
        }
    }
    let problem = (!refused.is_empty())
        .then(|| format!("no class name can be made of {}", refused.join(", ")));
    (names, problem)
}

/// The names in the `:class:` of sphinx-needs' `needtable`, which keeps them as
/// written and lets commas and semicolons stand between them
/// (`get_option_list`).
pub(in crate::directives) fn split_needtable_classes(value: &str) -> Vec<String> {
    value
        .split([',', ';'])
        .flat_map(str::split_whitespace)
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_class_name_is_docutils_make_id() {
        for (written, expected) in [
            ("Foo_Bar", Some("foo-bar")),
            ("a..__b", Some("a-b")),
            ("-12abc-", Some("abc")),
            ("Café", Some("cafe")),
            ("straße", Some("strasze")),
            ("123", None),
            ("--", None),
            ("漢字", None),
        ] {
            // When
            let normalized = normalize_class_name(written);

            // Then
            assert_eq!(normalized.as_deref(), expected, "{written}");
        }
    }

    #[test]
    fn test_read_class_names_names_every_one_it_refuses() {
        // Given / When
        let (names, problem) = read_class_names(" A_b [1]\tC  12 ");

        // Then
        assert_eq!(names, ["a-b", "c"]);
        assert_eq!(
            problem.as_deref(),
            Some("no class name can be made of '[1]', '12'")
        );
    }

    #[test]
    fn test_read_class_names_of_nothing_has_no_problem() {
        // Given / When / Then
        assert_eq!(read_class_names(" "), (Vec::new(), None));
    }

    #[test]
    fn test_split_needtable_classes_keeps_names_as_written() {
        // Given / When / Then
        assert_eq!(
            split_needtable_classes("Foo_Bar,[1]; x  Y"),
            ["Foo_Bar", "[1]", "x", "Y"]
        );
    }
}
