//! One role as a document writes it, and what its name means there.
//!
//! The one way to a role's node, whatever syntax the role is written in: a
//! reader splits what it matched into a [`RoleInvocation`], and
//! [`super::dispatch::handle_role`] does the rest. Nothing here or in
//! [`super::roles`] looks at a role's markup again.

use rinx_ast::{Domain, InventorySelector, SourceFormat};
use rinx_entity::EntitySchema;

use super::escapes::MarkedText;
use super::role_table::{FixedRole, find_fixed_role};
use super::simple_name::is_simple_reference_name;
use crate::context::ParseCtx;
use crate::document_roles::CustomRole;

/// A role and the text it is applied to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RoleInvocation<'t> {
    /// The role's name as written, its domain and `external:` prefix included.
    pub(super) name: &'t str,
    /// What the role is applied to.
    pub(super) text: MarkedText<'t>,
    /// The whole construct as written, which a refusal quotes.
    pub(super) source: MarkedText<'t>,
}

/// What a role's name means at one place of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ResolvedRole {
    /// A role of the role table, and the inventories its `external:` prefix
    /// asks for.
    Fixed(FixedRole, InventorySelector),
    /// An entity role, by the name the schema declares.
    Entity(String),
    /// A role the document has defined with `.. role::` by now.
    Custom(CustomRole),
    /// None of these, but one the library's configuration ignores.
    Ignored,
    /// No role at all.
    Unknown,
}

impl ResolvedRole {
    /// Whether the name is a role's, rather than one to ignore or report.
    pub(super) const fn is_known(&self) -> bool {
        !matches!(self, Self::Ignored | Self::Unknown)
    }
}

/// What the role called `name` is under `ctx`, in a document whose default
/// domain is `default_domain`.
///
/// The role table is asked first, but for an entity role the schema declares
/// with capitals, written exactly so. The schema is asked before the
/// document, so a custom role can never take over an entity role, a name
/// `.. role::` refuses.
pub(super) fn resolve_role(name: &str, default_domain: Domain, ctx: &ParseCtx<'_>) -> ResolvedRole {
    let may_be_declared = is_role_name(name, ctx.format());
    if may_be_declared && let Some(entity_role) = capitalized_entity_role(name, ctx.schema) {
        return ResolvedRole::Entity(entity_role);
    }
    if let Some((role, inventory)) = find_fixed_role(name, default_domain) {
        return ResolvedRole::Fixed(role, inventory);
    }
    if may_be_declared {
        if let Some(entity_role) = ctx.schema.role(name) {
            return ResolvedRole::Entity(entity_role.name);
        }
        if let Some(custom_role) = ctx.document_roles().and_then(|roles| roles.lookup(name)) {
            return ResolvedRole::Custom(custom_role);
        }
    }
    if ctx.ignores_role(name) {
        ResolvedRole::Ignored
    } else {
        ResolvedRole::Unknown
    }
}

/// Whether a document of `format` can write the role `name`, which a schema may
/// declare though none can. A default role must not find such a one.
fn is_role_name(name: &str, format: SourceFormat) -> bool {
    match format {
        SourceFormat::Rst => is_simple_reference_name(name),
        // `a__b` too, and all of it is ASCII.
        SourceFormat::Markdown => {
            let is_in_name = |byte: u8| byte.is_ascii_alphanumeric() || b"_-+:".contains(&byte);
            !name.is_empty() && name.bytes().all(is_in_name)
        }
    }
}

/// The entity role `schema` declares with capitals, written exactly so. A
/// `:Term:` the project declares is its own, though any other spelling of it
/// is Sphinx's `:term:`.
fn capitalized_entity_role(name: &str, schema: &EntitySchema) -> Option<String> {
    let is_declared =
        name.contains(char::is_uppercase) && schema.roles().iter().any(|role| role.name == name);
    is_declared
        .then(|| schema.role(name))
        .flatten()
        .map(|role| role.name)
}

/// Whether a role answers to `name` under `ctx`: one of the role table, of the
/// schema, or one the document has defined by now. What makes a name a valid
/// default role.
pub(crate) fn is_known_role(name: &str, ctx: &ParseCtx<'_>) -> bool {
    resolve_role(name, ctx.default_domain, ctx).is_known()
}

/// Whether `name` is a role with a fixed name in the document `ctx` parses:
/// one no `.. role::` can take over. Unlike [`is_fixed_role_name`], it is not
/// for the bare name of another domain's role, which means nothing there.
///
/// [`is_fixed_role_name`]: super::role_table::is_fixed_role_name
pub(crate) fn is_fixed_role_in(name: &str, ctx: &ParseCtx<'_>) -> bool {
    find_fixed_role(name, ctx.default_domain).is_some()
}

/// Whether `name` means `:title-reference:` under `ctx`. A spelling of it does
/// not where the schema declares a `Title` or `T` of its own.
pub(crate) fn is_title_reference_role(name: &str, ctx: &ParseCtx<'_>) -> bool {
    matches!(
        resolve_role(name, ctx.default_domain, ctx),
        ResolvedRole::Fixed(FixedRole::TitleReference, _)
    )
}

#[cfg(test)]
mod tests {
    use rinx_ast::{ObjectType, PyObjectType, ScriptPosition};
    use rinx_entity::{NoReservedNames, load_schema};

    use super::*;
    use crate::document_roles::DocumentRoles;
    use crate::{IgnoredRoles, ParserConfig};

    fn py() -> ParseCtx<'static> {
        ParseCtx::with_domain(Domain::Py)
    }

    /// A schema declaring the roles `req`, `Term` and `a b`.
    fn schema() -> EntitySchema {
        load_schema(
            r#"
            [[entity_type]]
            name = "req"

            [[role]]
            name = "req"

            [[role]]
            name = "Term"

            [[role]]
            name = "a b"
            "#,
            &NoReservedNames,
        )
        .unwrap()
    }

    fn chem() -> CustomRole {
        CustomRole::Script {
            position: ScriptPosition::Subscript,
            classes: vec!["chem".to_string()],
        }
    }

    #[test]
    fn test_resolve_role_finds_a_role_of_the_table_and_its_prefix() {
        // Given / When
        let resolved = resolve_role("external:PY:Func", Domain::C, &py());

        // Then
        assert_eq!(
            resolved,
            ResolvedRole::Fixed(
                FixedRole::Object(ObjectType::Py(PyObjectType::Function)),
                InventorySelector::ExternalOnly
            )
        );
    }

    #[test]
    fn test_resolve_role_prefers_the_table_but_to_a_capitalized_entity_role() {
        // Given
        let schema = schema();
        let ctx = py().with_schema(&schema);

        // When / Then
        assert_eq!(
            resolve_role("Term", Domain::Py, &ctx),
            ResolvedRole::Entity("Term".to_string())
        );
        for name in ["term", "TERM"] {
            assert_eq!(
                resolve_role(name, Domain::Py, &ctx),
                ResolvedRole::Fixed(FixedRole::Term, InventorySelector::Any),
                "{name}"
            );
        }
    }

    #[test]
    fn test_resolve_role_names_an_entity_role_as_the_schema_does() {
        // Given — the built-in one needs no declaration
        let schema = schema();
        let ctx = py().with_schema(&schema);

        // When / Then
        for (written, name) in [("REQ", "req"), ("entity", "entity")] {
            assert_eq!(
                resolve_role(written, Domain::Py, &ctx),
                ResolvedRole::Entity(name.to_string())
            );
        }
        assert_eq!(
            resolve_role("req", Domain::Py, &py()),
            ResolvedRole::Unknown
        );
    }

    #[test]
    fn test_resolve_role_finds_a_declared_role_by_a_name_a_document_can_write_only() {
        // Given
        let schema = schema();

        // When / Then
        assert_eq!(
            resolve_role("a b", Domain::Py, &py().with_schema(&schema)),
            ResolvedRole::Unknown
        );
    }

    #[test]
    fn test_is_role_name_is_what_the_format_can_write() {
        // Given
        let names = ["a-b", "a+c:d", "a__b", "-a", "a.b", "é", "a b", ""];

        // When
        let written = |format| names.map(|name| is_role_name(name, format));

        // Then
        assert_eq!(
            written(SourceFormat::Rst),
            [true, true, false, false, true, true, false, false]
        );
        assert_eq!(
            written(SourceFormat::Markdown),
            [true, true, true, true, false, false, false, false]
        );
    }

    #[test]
    fn test_resolve_role_asks_the_schema_before_the_document() {
        // Given
        let schema = schema();
        let roles = DocumentRoles::default();
        roles.define("chem", chem());
        roles.define("req", chem());
        let with_schema = py().with_schema(&schema);
        let ctx = with_schema.with_document_roles(&roles);

        // When / Then
        assert_eq!(
            resolve_role("Chem", Domain::Py, &ctx),
            ResolvedRole::Custom(chem())
        );
        assert_eq!(
            resolve_role("req", Domain::Py, &ctx),
            ResolvedRole::Entity("req".to_string())
        );
        assert_eq!(
            resolve_role("chem", Domain::Py, &py()),
            ResolvedRole::Unknown
        );
    }

    #[test]
    fn test_resolve_role_ignores_only_what_nothing_else_answers_to() {
        // Given
        let config = ParserConfig {
            ignored_roles: IgnoredRoles::new(vec!["gh".to_string(), "macro".to_string()]).unwrap(),
            ..ParserConfig::default()
        };
        let ctx = py().with_parser_config(&config);

        // When / Then
        assert_eq!(resolve_role("gh", Domain::Py, &ctx), ResolvedRole::Ignored);
        assert_eq!(
            resolve_role("macro", Domain::Py, &ctx),
            ResolvedRole::Ignored
        );
        assert!(resolve_role("macro", Domain::C, &ctx).is_known());
        assert_eq!(
            resolve_role("nope", Domain::Py, &ctx),
            ResolvedRole::Unknown
        );
    }

    #[test]
    fn test_is_known_role_knows_a_built_in_role_in_every_spelling() {
        // Given / When / Then
        for name in ["func", "py:func", "t", "any", "entity", "external+a*b:ref"] {
            assert!(is_known_role(name, &py()), "{name}");
        }
    }

    #[test]
    fn test_is_known_role_refuses_a_bare_role_of_another_domain() {
        // Given / When / Then
        assert!(!is_known_role("macro", &py()));
        assert!(is_known_role("c:macro", &py()));
        assert!(is_known_role("macro", &ParseCtx::with_domain(Domain::C)));
    }

    #[test]
    fn test_is_known_role_refuses_a_name_that_is_not_one() {
        // Given / When / Then
        for name in ["", "nonsense", "a b", "func:`x` :ref"] {
            assert!(!is_known_role(name, &py()), "{name}");
        }
    }

    #[test]
    fn test_is_fixed_role_in_asks_the_default_domain_about_a_bare_name() {
        // Given
        let c = ParseCtx::with_domain(Domain::C);

        // When / Then
        for name in ["ref", "Func", "data", "c:macro", "py:class"] {
            assert!(is_fixed_role_in(name, &py()), "{name}");
            assert!(is_fixed_role_in(name, &c), "{name}");
        }
        assert!(!is_fixed_role_in("macro", &py()));
        assert!(is_fixed_role_in("macro", &c));
        assert!(!is_fixed_role_in("class", &c));
        assert!(!is_fixed_role_in("nope", &c));
    }

    #[test]
    fn test_is_title_reference_role_knows_every_spelling() {
        // Given / When / Then
        for name in ["title-reference", "title", "T"] {
            assert!(is_title_reference_role(name, &py()), "{name}");
        }
        assert!(!is_title_reference_role("ref", &py()));
    }

    #[test]
    fn test_is_title_reference_role_leaves_a_capitalized_name_to_the_entity_role() {
        // Given
        let schema = load_schema("[[role]]\nname = \"Title\"", &NoReservedNames).unwrap();
        let ctx = py().with_schema(&schema);

        // When / Then
        assert!(!is_title_reference_role("Title", &ctx));
        for name in ["title", "TITLE", "T"] {
            assert!(is_title_reference_role(name, &ctx), "{name}");
        }
    }
}
