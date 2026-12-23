//! Which directive a name that is none was probably meant for.
//!
//! The rule: written in lower case and without everything that is no letter,
//! digit or `:`, both names are the same. So a blank, `_` or stray character
//! for a `-` and a character too many are forgiven — `code block`,
//! `code_block`, `note-` and `py: function` — while a wrong,
//! missing or swapped letter is not: prose ending in `::` must not come near
//! a directive by accident. A name differing in letter case alone is no
//! mistake but that directive (see [`super::marker::directive_spelling`]),
//! unless a schema declares several names differing so.

use std::collections::BTreeSet;

use crate::context::ParseCtx;

use super::marker::is_known_directive;
use super::spec::{directive_specs, domain_directive_specs};

/// The directives `written`, which names none, was probably meant for, in
/// name order: those known where `ctx` stands that differ from it as the
/// module describes.
///
/// None for a text that starts with anything but a letter: that is other
/// markup, or markup someone commented out (`.. .. index::`, `.. # note::`).
pub(in crate::directives) fn probably_meant(written: &str, ctx: &ParseCtx<'_>) -> Vec<String> {
    if !written.starts_with(char::is_alphabetic) {
        return Vec::new();
    }
    let letters = letters_of(written);
    known_directive_names(ctx)
        .into_iter()
        .filter(|name| letters_of(name) == letters)
        .collect()
}

/// What of `name` two spellings of one directive share: its letters and
/// digits in lower case, and the `:` after a domain.
fn letters_of(name: &str) -> String {
    let letters: String = name
        .chars()
        .filter(|&c| c.is_alphanumeric() || c == ':')
        .flat_map(char::to_lowercase)
        .collect();
    letters.trim_end_matches(':').to_string()
}

/// Every name a directive may be written with where `ctx` stands: this
/// build's, a domain's qualified and, where it is read so, bare, and those the
/// project's schema declares.
pub(in crate::directives) fn known_directive_names(ctx: &ParseCtx<'_>) -> BTreeSet<String> {
    let plain = directive_specs()
        .flat_map(|spec| spec.names)
        .map(ToString::to_string);
    let of_a_domain = domain_directive_specs().flat_map(|(domain, spec)| {
        spec.names
            .iter()
            .flat_map(move |name| [(*name).to_string(), format!("{}:{name}", domain.as_str())])
    });
    let declared = ctx.schema.types().iter().flat_map(|entity_type| {
        let sections = entity_type.sections.iter().map(|section| &section.name);
        std::iter::once(&entity_type.name)
            .chain(sections)
            .map(ToString::to_string)
    });
    plain
        .chain(of_a_domain)
        .chain(declared)
        .filter(|name| is_known_directive(name, ctx))
        .collect()
}

#[cfg(test)]
mod tests {
    use rinx_ast::Domain;
    use rinx_entity::{NoReservedNames, load_schema};

    use super::*;

    fn meant(written: &str) -> Vec<String> {
        probably_meant(written, &ParseCtx::with_domain(Domain::Py))
    }

    #[test]
    fn test_probably_meant_forgives_all_but_the_letters() {
        // Given
        for (written, name) in [
            ("code block", "code-block"),
            ("code_block", "code-block"),
            ("code--block", "code-block"),
            ("Code Block", "code-block"),
            ("codeblock", "code-block"),
            ("list table", "list-table"),
            ("see also", "seealso"),
            ("note-", "note"),
            ("note:", "note"),
            ("not.e", "note"),
            ("py: function", "py:function"),
            ("py :function", "py:function"),
            ("current module", "currentmodule"),
        ] {
            // When / Then
            assert_eq!(meant(written), [name], "{written}");
        }
    }

    #[test]
    fn test_probably_meant_answers_nothing_for_prose_and_other_markup() {
        // Given / When / Then
        for written in [
            "For example",
            "TODO: explain the code block",
            "a note",
            "notes",
            "codeblok",
            "py function",
            "c:function x",
            ".. index",
            "# note",
            "[note]",
            "|note|",
            "_note",
            "",
        ] {
            assert_eq!(meant(written), Vec::<String>::new(), "{written}");
        }
    }

    #[test]
    fn test_probably_meant_knows_the_schemas_names() {
        // Given
        let schema = load_schema(
            "[[entity_type]]\nname = \"tool-req\"\n\n[[entity_type.section]]\nname = \"how-to\"\n",
            &NoReservedNames,
        )
        .unwrap();
        let ctx = ParseCtx::with_domain(Domain::Py).with_schema(&schema);

        // When / Then
        assert_eq!(probably_meant("tool req", &ctx), ["tool-req"]);
        assert_eq!(probably_meant("how to", &ctx), ["how-to"]);
    }

    #[test]
    fn test_letters_of_keeps_letters_digits_and_the_domains_colon() {
        // Given / When / Then
        assert_eq!(letters_of("Py: Func-tion_2."), "py:function2");
        assert_eq!(letters_of("note::"), "note");
    }

    #[test]
    fn test_known_directive_names_holds_a_bare_name_in_its_default_domain_only() {
        // Given
        let names = known_directive_names(&ParseCtx::with_domain(Domain::Py));

        // When / Then
        for known in ["note", "function", "py:function", "c:macro", "py:module"] {
            assert!(names.contains(known), "{known}");
        }
        assert!(!names.contains("macro"));
    }
}
