//! Which directive a name that is none was probably meant for.
//!
//! The rule: written in lower case and without everything that is no letter,
//! digit or `:`, both names are the same. So a blank, `_` or stray character
//! for a `-` and a character too many are forgiven — `code block`,
//! `code_block`, `note-` and `py: function` — while a wrong,
//! missing or swapped letter is not: prose ending in `::` must not come near
//! a directive by accident. A name differing in letter case alone is no
//! mistake but that directive (see [`super::dispatch::directive_spelling`]),
//! unless a schema declares several names differing so.

use std::sync::LazyLock;

use rinx_ast::NamesByLetters;

use crate::context::ParseCtx;

use super::dispatch::is_known_directive;
use super::spec::{directive_specs, domain_directive_specs};

/// Every name a directive of this build may be written with in some document:
/// a domain's both qualified and bare, whichever domain is the default one.
static BUILT_IN_NAMES: LazyLock<NamesByLetters> = LazyLock::new(|| {
    let plain = directive_specs()
        .flat_map(|spec| spec.names)
        .map(ToString::to_string);
    let of_a_domain = domain_directive_specs().flat_map(|(domain, spec)| {
        spec.names
            .iter()
            .flat_map(move |name| [(*name).to_string(), format!("{}:{name}", domain.as_str())])
    });
    plain.chain(of_a_domain).collect()
});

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
    let mut meant: Vec<String> = known_names_alike(written, ctx)
        .map(ToString::to_string)
        .collect();
    meant.sort_unstable();
    meant.dedup();
    meant
}

/// The names sharing the letters of `written` that a directive may be written
/// with where `ctx` stands: this build's, a domain's qualified and, where it
/// is read so, bare, then those the project's schema declares.
///
/// The names are looked up in tables their owners hold, and only the few found
/// are checked against the default domain, which can differ between documents.
pub(in crate::directives) fn known_names_alike<'c>(
    written: &str,
    ctx: &ParseCtx<'c>,
) -> impl Iterator<Item = &'c str> {
    BUILT_IN_NAMES
        .alike(written)
        .chain(ctx.schema.directive_names().alike(written))
        .filter(|name| is_known_directive(name, ctx))
}

#[cfg(test)]
mod tests {
    use rinx_ast::Domain;
    use rinx_entity::{EntitySchema, NoReservedNames, load_schema};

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
    fn test_known_names_alike_holds_a_bare_name_in_its_default_domain_only() {
        // Given
        let alike = |written, domain| {
            known_names_alike(written, &ParseCtx::with_domain(domain)).collect::<Vec<_>>()
        };

        // When / Then
        for known in ["note", "function", "py:function", "c:macro", "py:module"] {
            assert_eq!(alike(known, Domain::Py), [known]);
        }
        assert!(alike("Macro", Domain::Py).is_empty());
        assert_eq!(alike("Macro", Domain::C), ["macro"]);
        assert!(alike("Macro", Domain::Py).is_empty());
    }

    #[test]
    fn test_known_names_alike_holds_the_names_of_its_own_schema_only() {
        // Given two projects in one process
        let schema_of = |name: &str| {
            load_schema(
                &format!("[[entity_type]]\nname = \"{name}\"\n"),
                &NoReservedNames,
            )
            .unwrap()
        };
        let (one, other) = (schema_of("tool-req"), schema_of("ToolReq"));
        let alike = |schema| {
            let ctx = ParseCtx::with_domain(Domain::Py).with_schema(schema);
            known_names_alike("tool req", &ctx).collect::<Vec<_>>()
        };

        // When / Then
        assert_eq!(alike(&one), ["tool-req"]);
        assert_eq!(alike(&other), ["ToolReq"]);
        assert!(alike(EntitySchema::empty_ref()).is_empty());
    }
}
