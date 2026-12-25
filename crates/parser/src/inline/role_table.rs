//! The table of the roles with a fixed name, and the lookup of a name in it.
//!
//! A role is found by its name alone, whatever syntax it is written in: the
//! names, domains and prefixes its [`RoleSpec`] lists are exactly the ones it
//! answers to.

use rinx_ast::{Domain, InventorySelector, ObjectType, Registry, ScriptPosition};

use super::role_name::RoleName;
use super::roles::c::{macro_, struct_, type_, union};
use super::roles::py::{attr, class, data, exc, func, meth, mod_};
use super::roles::spec::RoleSpec;
use super::roles::std_::{option, program, ref_, term};
use super::roles::{
    any, code, doc, download, index, math, numref, pep_reference, registry, rfc_reference, script,
    title_reference,
};

/// A role of the table as a document's name for it means it, which is what
/// [`super::dispatch::handle_role`] picks the handler by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FixedRole {
    Ref,
    Any,
    Doc,
    Download,
    Numref,
    Program,
    Term,
    Math,
    Equation,
    Code,
    Script(ScriptPosition),
    TitleReference,
    Registry(Registry),
    PepReference,
    RfcReference,
    Index,
    Option,
    /// A role naming an object of a domain.
    Object(ObjectType),
}

/// How the name an entry was found by says which [`FixedRole`] it is.
#[derive(Clone, Copy)]
enum Meaning {
    /// The same one by every name.
    Always(FixedRole),
    /// The name says which side of the line the text goes.
    Script,
    /// The name is the registry's.
    Registry,
    /// The name is an object type's, in the domain it is written in.
    Object,
}

impl Meaning {
    /// The role `name`, one the entry's spec lists, is in `domain`.
    fn of(self, name: &str, domain: Domain) -> Option<FixedRole> {
        match self {
            Self::Always(role) => Some(role),
            Self::Script => ScriptPosition::from_role_name(name).map(FixedRole::Script),
            Self::Registry => Registry::ALL
                .into_iter()
                .find(|registry| registry.role_name() == name)
                .map(FixedRole::Registry),
            Self::Object => ObjectType::from_role_name(domain, name).map(FixedRole::Object),
        }
    }
}

/// One role of the table: its spec, and what its names mean.
pub(super) struct Role {
    pub(super) spec: &'static RoleSpec,
    meaning: Meaning,
}

const fn role(spec: &'static RoleSpec, meaning: Meaning) -> Role {
    Role { spec, meaning }
}

const fn always(spec: &'static RoleSpec, meaning: FixedRole) -> Role {
    role(spec, Meaning::Always(meaning))
}

/// Every role with a fixed name this build implements: the one list pairing
/// a spec with what it means, so a role cannot be read without a spec saying
/// it exists, nor listed without being read.
///
/// `py`'s `:data:`/`:const:` and `c`'s `:member:`/`:data:`/`:var:` are two
/// entries rather than one: they are not one set of names, and a `:py:var:`
/// is no role.
pub(super) static ROLES: &[Role] = &[
    always(&ref_::SPEC, FixedRole::Ref),
    always(&any::SPEC, FixedRole::Any),
    always(&doc::SPEC, FixedRole::Doc),
    always(&download::SPEC, FixedRole::Download),
    always(&numref::SPEC, FixedRole::Numref),
    always(&program::SPEC, FixedRole::Program),
    always(&term::SPEC, FixedRole::Term),
    always(&math::MATH_SPEC, FixedRole::Math),
    always(&math::EQ_SPEC, FixedRole::Equation),
    always(&code::SPEC, FixedRole::Code),
    role(&script::SPEC, Meaning::Script),
    always(&title_reference::SPEC, FixedRole::TitleReference),
    role(&registry::SPEC, Meaning::Registry),
    always(&pep_reference::SPEC, FixedRole::PepReference),
    always(&rfc_reference::SPEC, FixedRole::RfcReference),
    always(&index::SPEC, FixedRole::Index),
    always(&option::SPEC, FixedRole::Option),
    role(&func::SPEC, Meaning::Object),
    role(&mod_::SPEC, Meaning::Object),
    role(&data::PY_SPEC, Meaning::Object),
    role(&data::C_SPEC, Meaning::Object),
    role(&meth::SPEC, Meaning::Object),
    role(&class::SPEC, Meaning::Object),
    role(&attr::SPEC, Meaning::Object),
    role(&exc::SPEC, Meaning::Object),
    role(&macro_::SPEC, Meaning::Object),
    role(&struct_::SPEC, Meaning::Object),
    role(&union::SPEC, Meaning::Object),
    role(&type_::SPEC, Meaning::Object),
];

/// Every role with a fixed name this build implements, in the table's order.
pub fn role_specs() -> impl Iterator<Item = &'static RoleSpec> {
    ROLES.iter().map(|role| role.spec)
}

/// The role `written`, a whole name with its domain and `external:` prefix,
/// is in a document whose default domain is `default_domain`, and the
/// inventories that prefix asks for.
///
/// `None` for a name no spec lists, and for the bare name of a role that
/// domain lacks: a `:macro:` in a `py` document is none of its roles, as in
/// Sphinx.
pub(super) fn find_fixed_role(
    written: &str,
    default_domain: Domain,
) -> Option<(FixedRole, InventorySelector)> {
    let name = RoleName::read(written);
    let role = ROLES.iter().find_map(|role| {
        let spelled = listed_name(role.spec, &name)?;
        let domain = name.domain_in(role.spec.domains);
        if domain.is_none() && !role.spec.accepts_bare_name(default_domain) {
            return None;
        }
        role.meaning.of(spelled, domain.unwrap_or(default_domain))
    })?;
    Some((role, name.inventory))
}

/// The name `spec` lists that `name` is a spelling of, a bare one whatever
/// the default domain, or `None` when it is written with a domain or a prefix
/// the role does not take, or is another role's.
fn listed_name(spec: &RoleSpec, name: &RoleName<'_>) -> Option<&'static str> {
    let spelled = name.find_in(spec.names)?;
    let takes_domain = !name.is_qualified() || name.domain_in(spec.domains).is_some();
    let takes_prefix = name.inventory.is_any() || spec.external.is_read();
    (takes_domain && takes_prefix).then_some(spelled)
}

/// Whether `name` is a role with a fixed name in some document, whatever its
/// default domain, and so one no custom role can take over everywhere —
/// `code` included.
///
/// In any letter case, as roles are read.
#[must_use]
pub fn is_fixed_role_name(name: &str) -> bool {
    let name = RoleName::read(name);
    ROLES
        .iter()
        .any(|role| listed_name(role.spec, &name).is_some())
}

#[cfg(test)]
mod tests {
    use rinx_ast::{InventoryName, PyObjectType};

    use super::*;

    /// The role `name` is in a document of `default_domain`, any inventory.
    fn found(name: &str, default_domain: Domain) -> Option<FixedRole> {
        find_fixed_role(name, default_domain).map(|(role, _)| role)
    }

    /// Whether some spec takes `name` bare in a document of `default_domain`.
    fn accepted_bare(name: &str, default_domain: Domain) -> bool {
        ROLES.iter().any(|role| {
            role.spec.names.contains(&name) && role.spec.accepts_bare_name(default_domain)
        })
    }

    #[test]
    fn test_meaning_of_reads_the_name_only_where_it_says_more() {
        // Given
        let function = ObjectType::Py(PyObjectType::Function);

        // When / Then
        for (meaning, name, expected) in [
            (Meaning::Always(FixedRole::Ref), "x", Some(FixedRole::Ref)),
            (
                Meaning::Script,
                "superscript",
                Some(FixedRole::Script(ScriptPosition::Superscript)),
            ),
            (Meaning::Script, "x", None),
            (
                Meaning::Registry,
                "rfc",
                Some(FixedRole::Registry(Registry::Rfc)),
            ),
            (Meaning::Object, "func", Some(FixedRole::Object(function))),
            (Meaning::Object, "macro", None),
        ] {
            assert_eq!(meaning.of(name, Domain::Py), expected, "{name}");
        }
    }

    #[test]
    fn test_every_spelling_a_spec_lists_is_a_role() {
        for default_domain in [Domain::Py, Domain::C] {
            for role in ROLES {
                for spelling in role.spec.spellings(default_domain) {
                    // When / Then
                    let found = found(&spelling, default_domain);
                    assert!(found.is_some(), "{spelling} in {default_domain}");
                    assert_eq!(found, self::found(&spelling.to_uppercase(), default_domain));
                }
            }
        }
    }

    #[test]
    fn test_a_qualified_spelling_is_its_own_role() {
        for role in ROLES {
            for domain in role.spec.domains {
                for name in role.spec.names {
                    // When / Then
                    assert_eq!(
                        found(&format!("{domain}:{name}"), Domain::Py),
                        role.meaning.of(name, *domain),
                        "{domain}:{name}"
                    );
                }
            }
        }
    }

    #[test]
    fn test_a_bare_name_no_spec_takes_is_no_role() {
        for default_domain in [Domain::Py, Domain::C] {
            for name in ROLES
                .iter()
                .flat_map(|role| role.spec.names)
                .filter(|name| !accepted_bare(name, default_domain))
            {
                // When / Then
                assert_eq!(
                    found(name, default_domain),
                    None,
                    "{name} in {default_domain}"
                );
                assert!(is_fixed_role_name(name), "{name}");
            }
        }
    }

    #[test]
    fn test_only_a_spec_taking_an_external_prefix_reads_one() {
        // Given
        let numpy = InventorySelector::Named(InventoryName::new("a.b*").unwrap());
        for role in ROLES {
            for spelling in role.spec.spellings(Domain::Py) {
                for (prefix, inventory) in [
                    ("external:", &InventorySelector::ExternalOnly),
                    ("external+a.b*:", &numpy),
                ] {
                    // When
                    let found = find_fixed_role(&format!("{prefix}{spelling}"), Domain::Py);

                    // Then
                    assert_eq!(
                        found.map(|(_, inventory)| inventory).as_ref(),
                        role.spec.external.is_read().then_some(inventory),
                        "{prefix}{spelling}"
                    );
                }
            }
        }
    }

    #[test]
    fn test_a_data_spelling_its_domain_lacks_is_no_role() {
        // Given — `var` and `member` are `c`'s, `const` is `py`'s
        // When / Then
        for spelling in ["py:var", "py:member", "c:const"] {
            assert_eq!(found(spelling, Domain::Py), None, "{spelling}");
            assert!(!is_fixed_role_name(spelling), "{spelling}");
        }
    }

    #[test]
    fn test_listed_name_takes_only_the_domains_and_prefixes_of_the_spec() {
        // Given
        let listed = |spec, name| listed_name(spec, &RoleName::read(name));

        // When / Then
        assert_eq!(listed(&func::SPEC, "external:C:Func"), Some("func"));
        assert_eq!(listed(&func::SPEC, "std:func"), None);
        assert_eq!(listed(&func::SPEC, "func:x"), None);
        assert_eq!(listed(&math::MATH_SPEC, "math"), Some("math"));
        assert_eq!(listed(&math::MATH_SPEC, "external:math"), None);
    }

    #[test]
    fn test_role_specs_lists_every_role_of_the_table() {
        // When / Then
        assert_eq!(role_specs().count(), ROLES.len());
        assert!(role_specs().all(|spec| !spec.names.is_empty() && !spec.doc.is_empty()));
    }

    #[test]
    fn test_is_fixed_role_name_knows_the_built_in_roles() {
        // Given / When / Then
        for name in [
            "code",
            "ref",
            "math",
            "func",
            "doc",
            "download",
            "numref",
            "pep",
            "pep-reference",
            "rfc",
            "rfc-reference",
            "cve",
            "cwe",
            "index",
            "sub",
            "subscript",
            "sup",
            "superscript",
            "title-reference",
            "title",
            "t",
        ] {
            assert!(is_fixed_role_name(name), "{name}");
        }
    }

    #[test]
    fn test_is_fixed_role_name_leaves_other_names_free() {
        // Given / When / Then
        assert!(is_fixed_role_name("PEP"));
        assert!(is_fixed_role_name("Py:Func"));
        assert!(!is_fixed_role_name("python"));
        assert!(!is_fixed_role_name("codex"));
        assert!(!is_fixed_role_name("red"));
        assert!(!is_fixed_role_name("subs"));
        assert!(!is_fixed_role_name("titles"));
    }
}
