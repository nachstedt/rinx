//! The roles a document defines for itself with `.. role::`, and the default
//! role a `.. default-role::` picks.
//!
//! The one piece of *state* a parse carries, rather than configuration: both
//! directives apply from where they are written onwards, as in docutils, and
//! Sphinx forgets both at the end of the document. The block parse is already
//! sequential — each paragraph's inline scan runs when the paragraph is
//! reached — so a table the directive fills in and the scan reads gives exactly
//! those semantics, with no whole-document pass and no AST node for the
//! definition itself.
//!
//! The interior mutability lives in this one type so that [`crate::ParseCtx`]
//! can stay a borrowed, copyable bundle: every nested context shares the same
//! table, which is also what makes a role defined in an `.. include::`d
//! fragment apply to the rest of the including document.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use rinx_ast::{ResolvedLanguage, ScriptPosition};

use crate::default_role::DefaultRole;

/// What a `.. role::` defined a role as: one variant per base role a custom
/// role may derive from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CustomRole {
    /// Derived from `code`.
    Code(CodeRole),
    /// Derived from `sub`/`subscript` or `sup`/`superscript`, carrying the
    /// classes the rendered `<sub>`/`<sup>` carries, already normalized.
    Script {
        position: ScriptPosition,
        classes: Vec<String>,
    },
}

/// What a role derived from `code` was defined with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CodeRole {
    /// The language its text is highlighted as; [`ResolvedLanguage::None`]
    /// when the definition named none.
    pub(crate) language: ResolvedLanguage,
    /// The classes the rendered `<code>` carries, already normalized.
    pub(crate) classes: Vec<String>,
}

/// The custom roles defined so far in one document, by lowercased name, and
/// the default role a `.. default-role::` last chose, if any has.
///
/// A clone is cheap and does not change when more is defined in the original.
#[derive(Debug, Clone, Default)]
pub(crate) struct DocumentRoles {
    roles: RefCell<Rc<BTreeMap<String, CustomRole>>>,
    /// `None` until a `.. default-role::` is written, so the library's own
    /// default applies until then.
    default: RefCell<Option<DefaultRole>>,
}

impl DocumentRoles {
    /// Defines `name`, replacing an earlier definition of it — docutils lets a
    /// document redefine its own role, and the later one wins from there on.
    pub(crate) fn define(&self, name: &str, role: CustomRole) {
        Rc::make_mut(&mut self.roles.borrow_mut()).insert(name.to_lowercase(), role);
    }

    /// The role `name` was defined as, if it has been by now. Role names are
    /// case-insensitive, as docutils normalizes them.
    pub(crate) fn lookup(&self, name: &str) -> Option<CustomRole> {
        self.roles.borrow().get(&name.to_lowercase()).cloned()
    }

    /// Makes `role` the default from here on, replacing the library's and any
    /// earlier `.. default-role::`'s.
    pub(crate) fn set_default(&self, role: DefaultRole) {
        *self.default.borrow_mut() = Some(role);
    }

    /// Makes the default again what [`Self::default_role`] said it was, for a
    /// text whose own default role ends with it.
    fn restore_default(&self, before: Option<DefaultRole>) {
        *self.default.borrow_mut() = before;
    }

    /// Has `read` read a text as if the roles were those of `other`: what it
    /// defines is forgotten behind it.
    pub(crate) fn with_roles_of<T>(&self, other: &Self, read: impl FnOnce() -> T) -> T {
        let roles = self.roles.replace(Rc::clone(&other.roles.borrow()));
        let default = self.default.replace(other.default_role());
        let result = read();
        self.roles.replace(roles);
        self.default.replace(default);
        result
    }

    /// The default a `.. default-role::` chose, or `None` while none has.
    pub(crate) fn default_role(&self) -> Option<DefaultRole> {
        self.default.borrow().clone()
    }

    /// What the table holds by now, as a caller outside the parse may read
    /// it.
    pub(crate) fn in_force(&self) -> RolesInForce {
        RolesInForce {
            defined: self
                .roles
                .borrow()
                .iter()
                .map(|(name, role)| DefinedRole {
                    name: name.clone(),
                    base: role.base_name(),
                })
                .collect(),
            default_role: self.default_role(),
        }
    }
}

/// Has `read` read a text whose default role ends with it, as docutils has one
/// for each document: `roles` have that from before again afterwards.
pub(crate) fn with_own_default_role<T>(
    roles: Option<&DocumentRoles>,
    read: impl FnOnce() -> T,
) -> T {
    let default_role = roles.and_then(DocumentRoles::default_role);
    let result = read();
    if let Some(roles) = roles {
        roles.restore_default(default_role);
    }
    result
}

impl CustomRole {
    /// The name of the role this one derives from, as `.. role::` names it.
    const fn base_name(&self) -> &'static str {
        match self {
            Self::Code(_) => "code",
            Self::Script {
                position: ScriptPosition::Subscript,
                ..
            } => "sub",
            Self::Script {
                position: ScriptPosition::Superscript,
                ..
            } => "sup",
        }
    }
}

/// The roles a document has defined by some point of it, and the default
/// role a `.. default-role::` has chosen by then — what an editor completing
/// a role there may offer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RolesInForce {
    /// Every role a `.. role::` has defined, by its lowercased name, in name
    /// order.
    pub defined: Vec<DefinedRole>,
    /// The default role a `.. default-role::` chose, or `None` while the
    /// library's own default applies.
    pub default_role: Option<DefaultRole>,
}

/// A role a document defined with `.. role::`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinedRole {
    /// Its name, lowercased as docutils normalizes it.
    pub name: String,
    /// The role it derives from: `code`, `sub` or `sup`.
    pub base: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_with_roles_of_reads_with_earlier_roles_and_forgets_new_ones() {
        // Given
        let script = |class: &str| CustomRole::Script {
            position: ScriptPosition::Subscript,
            classes: vec![class.to_string()],
        };
        let roles = DocumentRoles::default();
        roles.define("early", script("a"));
        let earlier = roles.clone();
        roles.define("early", script("b"));

        // When
        let seen = roles.with_roles_of(&earlier, || {
            roles.define("inside", script("c"));
            roles.set_default(DefaultRole::default());
            roles.lookup("early")
        });

        // Then
        assert_eq!(seen, Some(script("a")));
        assert_eq!(roles.lookup("early"), Some(script("b")));
        assert_eq!(roles.lookup("inside"), None);
        assert_eq!(roles.default_role(), None);
        assert_eq!(earlier.lookup("inside"), None);
    }

    fn plain() -> CustomRole {
        CustomRole::Code(CodeRole {
            language: ResolvedLanguage::None,
            classes: vec!["plain".to_string()],
        })
    }

    fn python() -> CustomRole {
        CustomRole::Code(CodeRole {
            language: ResolvedLanguage::parse("python").unwrap(),
            classes: Vec::new(),
        })
    }

    fn chem() -> CustomRole {
        CustomRole::Script {
            position: ScriptPosition::Subscript,
            classes: vec!["chem".to_string()],
        }
    }

    #[test]
    fn test_in_force_lists_each_defined_role_with_its_base() {
        // Given
        let roles = DocumentRoles::default();
        roles.define("Py", python());
        roles.define("chem", chem());
        roles.set_default(DefaultRole::TITLE_REFERENCE);

        // When
        let in_force = roles.in_force();

        // Then
        assert_eq!(
            in_force.defined,
            [
                DefinedRole {
                    name: "chem".to_string(),
                    base: "sub",
                },
                DefinedRole {
                    name: "py".to_string(),
                    base: "code",
                },
            ]
        );
        assert_eq!(in_force.default_role, Some(DefaultRole::TITLE_REFERENCE));
    }

    #[test]
    fn test_in_force_of_an_empty_table_holds_nothing() {
        // Given / When / Then
        assert_eq!(DocumentRoles::default().in_force(), RolesInForce::default());
    }

    #[test]
    fn test_base_name_of_a_superscript_role_is_sup() {
        // Given
        let role = CustomRole::Script {
            position: ScriptPosition::Superscript,
            classes: Vec::new(),
        };

        // When / Then
        assert_eq!(role.base_name(), "sup");
    }

    #[test]
    fn test_default_role_is_unset_until_a_directive_sets_it() {
        // Given / When / Then
        assert_eq!(DocumentRoles::default().default_role(), None);
    }

    #[test]
    fn test_set_default_replaces_an_earlier_default() {
        // Given
        let roles = DocumentRoles::default();
        let ctx = crate::ParseCtx::with_domain(rinx_ast::Domain::Py);
        roles.set_default(DefaultRole::parse("any", &ctx).unwrap());

        // When
        roles.set_default(DefaultRole::TITLE_REFERENCE);

        // Then
        assert_eq!(roles.default_role(), Some(DefaultRole::TITLE_REFERENCE));
    }

    #[test]
    fn test_restore_default_keeps_the_defined_roles() {
        // Given
        let roles = DocumentRoles::default();
        let before = roles.default_role();
        roles.define("py", python());
        roles.set_default(DefaultRole::TITLE_REFERENCE);

        // When
        roles.restore_default(before);

        // Then
        assert_eq!(roles.default_role(), None);
        assert_eq!(roles.lookup("py"), Some(python()));
    }

    #[test]
    fn test_with_own_default_role_starts_with_the_one_around_and_restores_it() {
        // Given
        let roles = DocumentRoles::default();
        let read = || {
            let before = roles.default_role();
            roles.set_default(DefaultRole::TITLE_REFERENCE);
            before
        };

        // When
        let before = with_own_default_role(Some(&roles), read);
        let without_a_table = with_own_default_role(None, || 1);

        // Then
        assert_eq!((before, without_a_table), (None, 1));
        assert_eq!(roles.default_role(), None);
    }

    #[test]
    fn test_lookup_misses_a_role_never_defined() {
        // Given
        let roles = DocumentRoles::default();

        // When / Then
        assert_eq!(roles.lookup("python"), None);
    }

    #[test]
    fn test_lookup_finds_a_defined_role() {
        // Given
        let roles = DocumentRoles::default();

        // When
        roles.define("python", python());

        // Then
        assert_eq!(roles.lookup("python"), Some(python()));
    }

    #[test]
    fn test_lookup_ignores_case() {
        // Given a role defined with capitals
        let roles = DocumentRoles::default();
        roles.define("Py", python());

        // When / Then — docutils normalizes role names
        assert_eq!(roles.lookup("PY"), Some(python()));
        assert_eq!(roles.lookup("py"), Some(python()));
    }

    #[test]
    fn test_define_replaces_an_earlier_definition() {
        // Given
        let roles = DocumentRoles::default();
        roles.define("x", python());

        // When
        roles.define("x", plain());

        // Then
        assert_eq!(roles.lookup("x"), Some(plain()));
    }

    #[test]
    fn test_define_replaces_a_code_role_with_a_script_role() {
        // Given
        let roles = DocumentRoles::default();
        roles.define("x", python());

        // When — the later definition derives from another base
        roles.define("x", chem());

        // Then
        assert_eq!(roles.lookup("x"), Some(chem()));
    }
}
