//! A role no table, schema, `.. role::` or ignore list answers to: refused, so
//! the whole-document pass reports it, and shown as the source it was written
//! as.
//!
//! Two refusals, told apart by [`UNSUPPORTED_ROLES`]: a role docutils or
//! Sphinx defines that this build does not implement yet is no mistake of the
//! author's, and is reported as such; any other is unknown — a typo, or an
//! extension's.

use rinx_ast::{Domain, InlineNode, RoleRefusal, did_you_mean};

use super::escapes::MarkedText;
use super::role_name::split_external_prefix;
use super::role_table::ROLES;

/// The roles docutils and Sphinx define that this build does not implement,
/// each with the domain its name may be qualified with.
///
/// A role of a domain may be written bare too, where that is the default
/// domain or `std`; a role of none only bare. A test refuses a role this build
/// implements, so implementing one means removing it here.
const UNSUPPORTED_ROLES: &[(Option<&str>, &[&str])] = &[
    // docutils' own.
    (
        None,
        &[
            "emphasis",
            "strong",
            "literal",
            "abbreviation",
            "ab",
            "acronym",
            "ac",
            "raw",
        ],
    ),
    // Sphinx's, outside any domain.
    (
        None,
        &[
            "abbr",
            "command",
            "dfn",
            "file",
            "guilabel",
            "kbd",
            "mailheader",
            "makevar",
            "manpage",
            "menuselection",
            "mimetype",
            "newsgroup",
            "regexp",
            "samp",
        ],
    ),
    (Some("std"), &["envvar", "keyword", "token", "confval"]),
    (Some("py"), &["obj", "deco", "type"]),
    (Some("c"), &["expr", "texpr", "enum", "enumerator"]),
    // `:eq:` by another name.
    (Some("math"), &["numref"]),
];

/// Whether `name`, in any letter case, is a docutils or Sphinx role this build does
/// not implement, in a document whose default domain is `default_domain`.
fn is_unsupported_role(name: &str, default_domain: Domain) -> bool {
    let lowered = name.to_lowercase();
    let name = lowered.as_str();
    UNSUPPORTED_ROLES.iter().any(|(domain, names)| {
        let unqualified = match domain {
            None => Some(name),
            Some(domain) => name
                .strip_prefix(domain)
                .and_then(|rest| rest.strip_prefix(':'))
                .or_else(|| {
                    [Domain::Std.as_str(), default_domain.as_str()]
                        .contains(domain)
                        .then_some(name)
                }),
        };
        unqualified.is_some_and(|name| names.contains(&name))
    })
}

/// How the roles called `name` of the domains read bare only where they are
/// the default one are written anywhere: `c:macro` for `macro`, and
/// `external:c:macro` for `external:macro`.
fn qualified_spellings(name: &str) -> Vec<String> {
    let bare = split_external_prefix(name).map_or(name, |(_, rest)| rest);
    let prefix = &name[..name.len() - bare.len()];
    let bare = bare.to_lowercase();
    let implemented = ROLES
        .iter()
        .filter(|role| role.spec.names.contains(&bare.as_str()))
        .flat_map(|role| role.spec.domains)
        .map(Domain::as_str);
    let unsupported = UNSUPPORTED_ROLES
        .iter()
        .filter(|(_, names)| names.contains(&bare.as_str()))
        .filter_map(|(domain, _)| *domain);
    implemented
        .chain(unsupported)
        .filter(|domain| *domain != Domain::Std.as_str())
        .map(|domain| format!("{prefix}{domain}:{bare}"))
        .collect()
}

/// The question a report about `name`, a role nothing answers to, ends with
/// when it is the bare name of another domain's role — or nothing.
pub(crate) fn meant_role_question(name: &str) -> String {
    did_you_mean(&qualified_spellings(name), "; ")
}

/// Every role of [`UNSUPPORTED_ROLES`], as a domain's is qualified.
pub fn unsupported_role_names() -> impl Iterator<Item = String> {
    UNSUPPORTED_ROLES.iter().flat_map(|(domain, names)| {
        names.iter().map(move |name| {
            domain.map_or_else(|| (*name).to_string(), |domain| format!("{domain}:{name}"))
        })
    })
}

/// `source`, a role named `name` that nothing answers to, refused as
/// unsupported or unknown in a document whose default domain is
/// `default_domain`.
pub(super) fn refused_unknown_role(
    source: &MarkedText<'_>,
    name: &str,
    default_domain: Domain,
) -> InlineNode {
    let name = name.to_string();
    let refusal = if is_unsupported_role(&name, default_domain) {
        RoleRefusal::UnsupportedRole { name }
    } else {
        RoleRefusal::UnknownRole { name }
    };
    InlineNode::RefusedRole {
        text: source.marked().to_string(),
        refusal,
        span: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::is_fixed_role_name;

    #[test]
    fn test_no_unsupported_role_is_one_this_build_implements() {
        // Given / When
        let implemented: Vec<String> = unsupported_role_names()
            .filter(|spelled| is_fixed_role_name(spelled))
            .collect();

        // Then
        assert_eq!(implemented, Vec::<String>::new());
    }

    #[test]
    fn test_is_unsupported_role_takes_a_domain_role_bare_or_qualified() {
        // Given / When / Then
        for name in ["kbd", "envvar", "std:envvar", "c:expr", "math:numref"] {
            assert!(is_unsupported_role(name, Domain::Py), "{name}");
        }
        for name in ["py:expr", "std:kbd", "issue"] {
            assert!(!is_unsupported_role(name, Domain::Py), "{name}");
        }
    }

    #[test]
    fn test_is_unsupported_role_takes_a_bare_domain_role_in_its_default_domain_only() {
        // Given / When / Then
        assert!(is_unsupported_role("Expr", Domain::C));
        assert!(!is_unsupported_role("expr", Domain::Py));
        assert!(is_unsupported_role("obj", Domain::Py));
        assert!(!is_unsupported_role("obj", Domain::C));
    }

    #[test]
    fn test_qualified_spellings_names_every_domain_with_such_a_role() {
        // Given
        for (name, expected) in [
            ("Macro", vec!["c:macro"]),
            ("enum", vec!["c:enum"]),
            ("type", vec!["c:type", "py:type"]),
            ("external+a*b:mod", vec!["external+a*b:py:mod"]),
            ("envvar", vec![]),
            ("cpp:class", vec![]),
            ("nope", vec![]),
            ("", vec![]),
        ] {
            // When / Then
            assert_eq!(qualified_spellings(name), expected, "{name}");
        }
    }

    #[test]
    fn test_meant_role_question_is_empty_for_a_name_no_domain_has() {
        // Given / When / Then
        assert_eq!(meant_role_question("mod"), "; did you mean 'py:mod'?");
        assert_eq!(meant_role_question("nope"), "");
    }

    #[test]
    fn test_refused_unknown_role_tells_an_unsupported_role_from_an_unknown_one() {
        // Given / When
        let unsupported =
            refused_unknown_role(&MarkedText::verbatim(":kbd:`C-x`"), "kbd", Domain::Py);
        let unknown = refused_unknown_role(&MarkedText::verbatim(":kdb:`C-x`"), "kdb", Domain::Py);

        // Then
        assert_eq!(
            unsupported,
            InlineNode::RefusedRole {
                text: ":kbd:`C-x`".to_string(),
                refusal: RoleRefusal::UnsupportedRole {
                    name: "kbd".to_string()
                },
                span: None,
            }
        );
        assert!(
            matches!(
                &unknown,
                InlineNode::RefusedRole {
                    refusal: RoleRefusal::UnknownRole { name },
                    ..
                } if name == "kdb"
            ),
            "{unknown:?}"
        );
    }
}
