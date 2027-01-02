//! Which types of targets a reference finds outside its own site without
//! saying where: `unprefixed_types` in a site's `rinx.toml`, and for a Sphinx
//! project what `intersphinx_disabled_reftypes` leaves.
//!
//! Types are spelled as an `objects.inv` spells them (`py:class`,
//! `std:label`), and it is the type of what is *found* that counts, never the
//! role that asks: `:py:class:` may find a `py:exception`.

use std::collections::{BTreeMap, BTreeSet};

use rinx_entity::EntitySchema;
use rinx_inventory::{EntryType, InvalidEntryType};
use serde::{Deserialize, Serialize};

use crate::ExternalInventory;

/// The domain whose types an entity schema declares.
const ENTITY_DOMAIN: &str = "entity";

/// The object types of Sphinx's own domains, as `Domain.object_types` of
/// Sphinx 9.0.4 has them. Its other domains have none.
///
/// Types of domains that rinx does not implement are here as well: real
/// inventories hold them, and `:any:` and a Markdown link find them.
const SPHINX_TYPES: &[(&str, &[&str])] = &[
    (
        "c",
        &[
            "enum",
            "enumerator",
            "function",
            "functionParam",
            "macro",
            "member",
            "struct",
            "type",
            "union",
            "var",
        ],
    ),
    (
        "cpp",
        &[
            "class",
            "concept",
            "enum",
            "enumerator",
            "function",
            "functionParam",
            "member",
            "templateParam",
            "type",
            "union",
        ],
    ),
    (
        "js",
        &["attribute", "class", "data", "function", "method", "module"],
    ),
    (
        "py",
        &[
            "attribute",
            "class",
            "classmethod",
            "data",
            "exception",
            "function",
            "method",
            "module",
            "property",
            "staticmethod",
            "type",
        ],
    ),
    ("rst", &["directive", "directive:option", "role"]),
    (
        "std",
        &[
            "cmdoption",
            "confval",
            "doc",
            "envvar",
            "label",
            "term",
            "token",
        ],
    ),
];

/// One entry of `unprefixed_types`: a whole domain (`py`) or a single type
/// (`py:class`).
///
/// Well-formed only. Whether there is such a type is
/// [`UnprefixedTypes::listed`]'s to say, which knows the schema and the
/// inventories.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct UnprefixedEntry(Entry);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Entry {
    Domain(String),
    Type(EntryType),
}

/// Why a string is no [`UnprefixedEntry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidUnprefixedEntry {
    /// `entity`: the types of a schema are listed one by one, since each
    /// one's ids then have to be unique wherever they are found.
    AllEntities,
    /// `py:*`, as `intersphinx_disabled_reftypes` spells a domain.
    Wildcard { domain: String },
    /// Neither a name nor two with a colon between them.
    Malformed(String),
}

impl std::fmt::Display for InvalidUnprefixedEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AllEntities => f.write_str(
                "'entity' does not list all entity types: list each one, such as 'entity:req'",
            ),
            Self::Wildcard { domain } => write!(
                f,
                "'{domain}:*' is no type: a whole domain is listed as '{domain}'"
            ),
            Self::Malformed(raw) => write!(
                f,
                "'{raw}' is neither a domain such as 'py' nor a type such as 'py:class'"
            ),
        }
    }
}

impl std::error::Error for InvalidUnprefixedEntry {}

impl TryFrom<String> for UnprefixedEntry {
    type Error = InvalidUnprefixedEntry;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        if !raw.contains(':') {
            return match raw.as_str() {
                ENTITY_DOMAIN => Err(InvalidUnprefixedEntry::AllEntities),
                name if name.is_empty() || name.contains(char::is_whitespace) => {
                    Err(InvalidUnprefixedEntry::Malformed(raw))
                }
                _ => Ok(Self(Entry::Domain(raw))),
            };
        }
        let entry_type = EntryType::new(&raw)
            .map_err(|InvalidEntryType(raw)| InvalidUnprefixedEntry::Malformed(raw))?;
        match (entry_type.domain(), entry_type.role()) {
            (ENTITY_DOMAIN, "*") => Err(InvalidUnprefixedEntry::AllEntities),
            (domain, "*") => Err(InvalidUnprefixedEntry::Wildcard {
                domain: domain.to_string(),
            }),
            _ => Ok(Self(Entry::Type(entry_type))),
        }
    }
}

impl From<UnprefixedEntry> for String {
    fn from(entry: UnprefixedEntry) -> Self {
        match entry.0 {
            Entry::Domain(domain) => domain,
            Entry::Type(entry_type) => entry_type.into(),
        }
    }
}

impl std::fmt::Display for UnprefixedEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match &self.0 {
            Entry::Domain(domain) => domain,
            Entry::Type(entry_type) => entry_type.as_str(),
        })
    }
}

impl Entry {
    /// Whether this is `entry_type` or its domain.
    fn covers(&self, entry_type: &str) -> bool {
        match self {
            Self::Domain(domain) => entry_type
                .split_once(':')
                .is_some_and(|(of, _)| of == domain),
            Self::Type(listed) => listed.as_str() == entry_type,
        }
    }
}

/// The types a reference finds in another site's inventory without a prefix.
///
/// Nothing by default. Kept in the index, so that every phase that resolves a
/// reference goes by the same list.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UnprefixedTypes(Rule);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Rule {
    /// These alone: `unprefixed_types` in `rinx.toml`.
    Listed(BTreeSet<UnprefixedEntry>),
    /// All but these, or none at all if `everything` is: what Sphinx's
    /// `intersphinx_disabled_reftypes` leaves.
    NotDisabled {
        everything: bool,
        disabled: BTreeSet<UnprefixedEntry>,
    },
}

impl Default for Rule {
    fn default() -> Self {
        Self::Listed(BTreeSet::new())
    }
}

/// The entries of a list that name no type there is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownUnprefixedTypes {
    /// What the rest of the list allows.
    pub known: UnprefixedTypes,
    /// What is wrong with each of the others.
    messages: Vec<String>,
}

impl std::fmt::Display for UnknownUnprefixedTypes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unprefixed_types: {}", self.messages.join("; "))
    }
}

impl std::error::Error for UnknownUnprefixedTypes {}

impl UnprefixedTypes {
    /// Exactly `entries`, the `unprefixed_types` of a site with `schema` and
    /// `inventories`, which have to be whole.
    ///
    /// A type is one of Sphinx's own, one that `schema` declares, or one that
    /// an inventory lists, as extensions of Sphinx add domains and types.
    ///
    /// # Errors
    ///
    /// [`UnknownUnprefixedTypes`] when there is no type that an entry covers.
    pub fn listed(
        entries: &[UnprefixedEntry],
        schema: &EntitySchema,
        inventories: &[ExternalInventory],
    ) -> Result<Self, UnknownUnprefixedTypes> {
        let vocabulary = Vocabulary::new(schema, inventories);
        let mut known = BTreeSet::new();
        let mut messages = Vec::new();
        for entry in entries {
            match vocabulary.fault(&entry.0) {
                None => {
                    known.insert(entry.clone());
                }
                Some(message) => messages.push(message),
            }
        }
        let known = Self(Rule::Listed(known));
        if messages.is_empty() {
            Ok(known)
        } else {
            Err(UnknownUnprefixedTypes { known, messages })
        }
    }

    /// Every type but those of `disabled`, a project's
    /// `intersphinx_disabled_reftypes`: a type, a domain as `py:*`, or `*`.
    /// Anything else disables nothing, as in Sphinx.
    #[must_use]
    pub fn not_disabled<S: AsRef<str>>(disabled: &[S]) -> Self {
        let entry = |raw: &str| {
            let (domain, role) = raw.split_once(':')?;
            if role == "*" {
                return Some(UnprefixedEntry(Entry::Domain(domain.to_string())));
            }
            Some(UnprefixedEntry(Entry::Type(EntryType::new(raw).ok()?)))
        };
        let disabled = disabled.iter().map(AsRef::as_ref);
        Self(Rule::NotDisabled {
            everything: disabled.clone().any(|raw| raw == "*"),
            disabled: disabled.filter_map(entry).collect(),
        })
    }

    /// Whether a reference finds an entry of `entry_type` (`py:class`) in
    /// another site's inventory when neither its role nor its target says to
    /// look there.
    #[must_use]
    pub fn allows(&self, entry_type: &str) -> bool {
        let covered = |entries: &BTreeSet<UnprefixedEntry>| {
            entries.iter().any(|entry| entry.0.covers(entry_type))
        };
        match &self.0 {
            Rule::Listed(entries) => covered(entries),
            Rule::NotDisabled {
                everything,
                disabled,
            } => !everything && !covered(disabled),
        }
    }

    /// What [`Self::allows`] says for a plain Markdown link, such as
    /// `[](#dict)`. A site's list is for these too, but MyST-Parser looks them
    /// up by itself, whatever `intersphinx_disabled_reftypes` has.
    #[must_use]
    pub fn allows_in_markdown_link(&self, entry_type: &str) -> bool {
        match self.0 {
            Rule::Listed(_) => self.allows(entry_type),
            Rule::NotDisabled { .. } => true,
        }
    }

    /// The entries of `intersphinx_disabled_reftypes` behind this, as it
    /// spells them: none for a site's list. Only those that disable types of
    /// Sphinx's own domains, which are all that [`Self::spelled_out`] has.
    #[must_use]
    pub fn disabled_of_sphinx(&self) -> Vec<String> {
        let Rule::NotDisabled {
            everything,
            disabled,
        } = &self.0
        else {
            return Vec::new();
        };
        let of_sphinx = disabled.iter().filter(|entry| {
            SPHINX_TYPES.iter().any(|(domain, types)| {
                let mut types = types.iter().map(|name| format!("{domain}:{name}"));
                types.any(|entry_type| entry.0.covers(&entry_type))
            })
        });
        let spelled = of_sphinx.map(|entry| match &entry.0 {
            Entry::Domain(domain) => format!("{domain}:*"),
            Entry::Type(entry_type) => entry_type.as_str().to_string(),
        });
        let everything = everything.then(|| "*".to_string());
        everything.into_iter().chain(spelled).collect()
    }

    /// What the author is told to do for [`Self::allows`] to accept
    /// `entry_type`, where the project configures it.
    #[must_use]
    pub fn how_to_allow(&self, entry_type: &str) -> String {
        match &self.0 {
            Rule::Listed(_) => {
                format!("add '{entry_type}' to unprefixed_types in rinx.toml")
            }
            Rule::NotDisabled { .. } => {
                format!("do not disable '{entry_type}' in intersphinx_disabled_reftypes in conf.py")
            }
        }
    }

    /// Whether this is what a site has that lists nothing.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The entries that allow in a `rinx.toml` what this allows of the types
    /// of Sphinx's own domains: a domain where it is allowed as a whole.
    #[must_use]
    pub fn spelled_out(&self) -> Vec<String> {
        let mut entries = Vec::new();
        for (domain, types) in SPHINX_TYPES {
            let types = types.iter().map(|name| format!("{domain}:{name}"));
            let (allowed, refused): (Vec<String>, Vec<String>) =
                types.partition(|entry_type| self.allows(entry_type));
            if refused.is_empty() {
                entries.push((*domain).to_string());
            } else {
                entries.extend(allowed);
            }
        }
        entries
    }
}

/// The types there are, by their domain.
struct Vocabulary<'a>(BTreeMap<&'a str, BTreeSet<&'a str>>);

impl<'a> Vocabulary<'a> {
    fn new(schema: &'a EntitySchema, inventories: &'a [ExternalInventory]) -> Self {
        let mut types: BTreeMap<&str, BTreeSet<&str>> = SPHINX_TYPES
            .iter()
            .map(|(domain, names)| (*domain, names.iter().copied().collect()))
            .collect();
        let inventories = inventories.iter();
        for entry_type in inventories.flat_map(|inventory| inventory.targets.keys()) {
            types
                .entry(entry_type.domain())
                .or_default()
                .insert(entry_type.role());
        }
        // No inventory declares an entity type of this site.
        let declared = schema.types().iter().map(|it| it.name.as_str());
        types.insert(ENTITY_DOMAIN, declared.collect());
        Self(types)
    }

    /// Why there is no type that `entry` covers, or `None` if there is.
    fn fault(&self, entry: &Entry) -> Option<String> {
        let quoted = |names: &mut dyn Iterator<Item = String>| {
            let names: Vec<String> = names.map(|name| format!("'{name}'")).collect();
            names.join(", ")
        };
        let (written, domain) = match entry {
            Entry::Domain(domain) => (domain.as_str(), domain.as_str()),
            Entry::Type(entry_type) => (entry_type.as_str(), entry_type.domain()),
        };
        let Some(types) = self.0.get(domain) else {
            // `label` for `std:label`.
            let meant = self.0.iter().filter(|(_, types)| types.contains(written));
            let meant = quoted(&mut meant.map(|(domain, _)| format!("{domain}:{written}")));
            if !meant.is_empty() {
                return Some(format!(
                    "'{written}' is no domain: a type is listed with its domain, as {meant}"
                ));
            }
            let domains = self.0.keys().filter(|domain| **domain != ENTITY_DOMAIN);
            let domains = quoted(&mut domains.map(ToString::to_string));
            return Some(format!(
                "'{written}' is no type or domain that Sphinx has or an inventory of the site \
                 lists; the domains are {domains}"
            ));
        };
        let Entry::Type(entry_type) = entry else {
            return None;
        };
        if types.contains(entry_type.role()) {
            return None;
        }
        let known = quoted(&mut types.iter().map(|name| format!("{domain}:{name}")));
        Some(match (domain, types.is_empty()) {
            (ENTITY_DOMAIN, true) => {
                format!("'{written}' is no entity type: the site's entity_schema declares none")
            }
            (ENTITY_DOMAIN, false) => format!(
                "'{written}' is no entity type of the site's entity_schema, which has {known}"
            ),
            _ => format!(
                "'{written}' is no type that Sphinx has or an inventory of the site lists; those \
                 of '{domain}' are {known}"
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_inventory::{Inventory, InventoryEntry, InventoryName};

    fn entries(written: &[&str]) -> Vec<UnprefixedEntry> {
        let parse = |raw: &&str| UnprefixedEntry::try_from((*raw).to_string()).unwrap();
        written.iter().map(parse).collect()
    }

    fn schema() -> EntitySchema {
        rinx_entity::load_schema(
            "[[entity_type]]\nname = \"req\"\n",
            &rinx_entity::NoReservedNames,
        )
        .unwrap()
    }

    fn listed(written: &[&str]) -> Result<UnprefixedTypes, String> {
        UnprefixedTypes::listed(&entries(written), &schema(), &[]).map_err(|it| it.to_string())
    }

    /// An inventory with one entry of `entry_type`.
    fn listing(entry_type: &str) -> ExternalInventory {
        let entry = InventoryEntry {
            name: "a".to_string(),
            entry_type: EntryType::new(entry_type).unwrap(),
            priority: 1,
            uri: "a.html".to_string(),
            display_name: None,
        };
        ExternalInventory::new(
            InventoryName::new("other").unwrap(),
            String::new(),
            Inventory {
                project: "Other".to_string(),
                version: String::new(),
                entries: vec![entry],
            },
        )
    }

    #[test]
    fn test_an_entry_is_a_domain_or_a_type() {
        for written in ["py", "std:label", "rst:directive:option", "entity:req"] {
            // When
            let entry = UnprefixedEntry::try_from(written.to_string()).unwrap();

            // Then
            assert_eq!(entry.to_string(), written);
            assert_eq!(String::from(entry), written);
        }
    }

    #[test]
    fn test_an_entry_refuses_all_entities_wildcards_and_what_is_malformed() {
        // Given
        let cases = [
            ("entity", "list each one, such as 'entity:req'"),
            ("entity:*", "list each one, such as 'entity:req'"),
            ("py:*", "a whole domain is listed as 'py'"),
            ("", "'' is neither"),
            ("py class", "'py class' is neither"),
            ("py:", "'py:' is neither"),
            (":class", "':class' is neither"),
        ];
        for (written, expected) in cases {
            // When
            let error = UnprefixedEntry::try_from(written.to_string()).unwrap_err();

            // Then
            assert!(error.to_string().contains(expected), "{written}: {error}");
        }
    }

    #[test]
    fn test_nothing_is_allowed_by_default() {
        // Given
        let types = UnprefixedTypes::default();

        // When / Then
        assert!(types.is_default());
        assert!(!types.allows("py:class"));
        assert_eq!(listed(&[]), Ok(types));
    }

    #[test]
    fn test_listed_allows_its_domains_and_types_alone() {
        // When
        let types = listed(&["py", "std:label", "rst:directive:option"]).unwrap();

        // Then
        assert!(types.allows("py:class"));
        assert!(types.allows("py:whatever"));
        assert!(types.allows("std:label"));
        assert!(types.allows("rst:directive:option"));
        for refused in ["std:term", "python:class", "c:function", "rst:directive"] {
            assert!(!types.allows(refused), "{refused}");
        }
    }

    #[test]
    fn test_listed_refuses_what_is_no_type_and_keeps_the_rest() {
        // Given
        let cases = [
            ("phyton", "the domains are 'c', 'cpp', 'js', 'py', "),
            ("cmake:command", "'cmake:command' is no type or domain"),
            ("label", "a type is listed with its domain, as 'std:label'"),
            ("py:klass", "those of 'py' are 'py:attribute', 'py:class', "),
            ("entity:reg", "which has 'entity:req'"),
        ];
        for (written, expected) in cases {
            // When
            let entries = entries(&[written, "py"]);
            let error = UnprefixedTypes::listed(&entries, &schema(), &[]).unwrap_err();

            // Then
            assert!(error.to_string().contains(expected), "{error}");
            assert!(error.to_string().starts_with("unprefixed_types: "));
            assert_eq!(Ok(error.known), listed(&["py"]));
        }
    }

    #[test]
    fn test_listed_names_every_fault() {
        // When
        let error = listed(&["phyton", "py:klass"]).unwrap_err();

        // Then
        assert!(
            error.contains("'phyton'") && error.contains("'py:klass'"),
            "{error}"
        );
    }

    #[test]
    fn test_listed_refuses_an_entity_type_without_a_schema() {
        // When
        let schema = EntitySchema::empty();
        let error = UnprefixedTypes::listed(&entries(&["entity:req"]), &schema, &[]).unwrap_err();

        // Then
        assert!(error.to_string().contains("declares none"), "{error}");
    }

    #[test]
    fn test_listed_accepts_what_an_inventory_lists() {
        // Given
        let schema = schema();
        let inventories = [listing("cmake:command"), listing("std:opcode")];
        let written = entries(&["cmake", "cmake:command", "std:opcode"]);

        // When
        let types = UnprefixedTypes::listed(&written, &schema, &inventories).unwrap();

        // Then
        assert!(types.allows("cmake:command") && types.allows("std:opcode"));
        // An inventory does not add to this site's schema.
        let foreign = [listing("entity:spec")];
        assert!(UnprefixedTypes::listed(&entries(&["entity:spec"]), &schema, &foreign).is_err());
    }

    #[test]
    fn test_not_disabled_reads_what_sphinx_reads() {
        // Given
        let allowed = |disabled: &[&str]| {
            let types = UnprefixedTypes::not_disabled(disabled);
            ["std:doc", "std:label", "py:class", "cmake:command"]
                .into_iter()
                .filter(|it| types.allows(it))
                .collect::<Vec<_>>()
        };

        // When / Then
        let all = ["std:doc", "std:label", "py:class", "cmake:command"];
        assert_eq!(allowed(&[]), all);
        assert_eq!(allowed(&["std:doc"]), all[1..]);
        assert_eq!(allowed(&["std:*"]), all[2..]);
        assert_eq!(allowed(&["*"]), [""; 0]);
        assert_eq!(allowed(&["py", "std:", "no type"]), all);
    }

    #[test]
    fn test_a_markdown_link_goes_by_a_site_s_list_alone() {
        // Given
        let listed = listed(&["py"]).expect("a list");
        let sphinx = UnprefixedTypes::not_disabled(&["*", "std:doc"]);

        // When / Then
        assert!(listed.allows_in_markdown_link("py:class"));
        assert!(!listed.allows_in_markdown_link("std:doc"));
        assert!(sphinx.allows_in_markdown_link("std:doc"));
        assert!(!sphinx.allows("std:doc"));
    }

    #[test]
    fn test_disabled_gives_the_entries_as_sphinx_spells_them() {
        // Given
        let sphinx = UnprefixedTypes::not_disabled(&["std:doc", "nothing", "py:*", "*"]);

        // When / Then
        assert_eq!(sphinx.disabled_of_sphinx(), ["*", "py:*", "std:doc"]);
        assert!(
            listed(&["py"])
                .expect("a list")
                .disabled_of_sphinx()
                .is_empty()
        );
        // Neither a domain nor a type that Sphinx has
        let others = UnprefixedTypes::not_disabled(&["cmake:*", "py:obj", "py:class"]);
        assert_eq!(others.disabled_of_sphinx(), ["py:class"]);
    }

    #[test]
    fn test_how_to_allow_names_the_setting_of_the_project() {
        // Given
        let sphinx = UnprefixedTypes::not_disabled(&["py:*"]);

        // When / Then
        assert_eq!(
            UnprefixedTypes::default().how_to_allow("py:class"),
            "add 'py:class' to unprefixed_types in rinx.toml"
        );
        assert!(
            sphinx
                .how_to_allow("py:class")
                .contains("intersphinx_disabled_reftypes")
        );
    }

    #[test]
    fn test_spelled_out_lists_what_is_not_disabled() {
        // Given
        let spelled_out = |disabled: &[&str]| UnprefixedTypes::not_disabled(disabled).spelled_out();

        // When / Then
        assert_eq!(spelled_out(&["*"]), [""; 0]);
        assert_eq!(spelled_out(&[]), ["c", "cpp", "js", "py", "rst", "std"]);
        assert_eq!(
            spelled_out(&["std:doc", "py:*", "rst:role"]),
            [
                "c",
                "cpp",
                "js",
                "rst:directive",
                "rst:directive:option",
                "std:cmdoption",
                "std:confval",
                "std:envvar",
                "std:label",
                "std:term",
                "std:token",
            ]
        );
    }

    #[test]
    fn test_what_is_spelled_out_can_be_listed_and_allows_the_same() {
        // Given
        let sphinx = UnprefixedTypes::not_disabled(&["std:doc"]);
        let spelled_out = sphinx.spelled_out();
        let spelled_out: Vec<&str> = spelled_out.iter().map(String::as_str).collect();

        // When
        let types = listed(&spelled_out).unwrap();

        // Then
        for (domain, names) in SPHINX_TYPES {
            for name in *names {
                let entry_type = format!("{domain}:{name}");
                assert_eq!(types.allows(&entry_type), sphinx.allows(&entry_type));
            }
        }
    }

    #[test]
    fn test_serialization_roundtrip_revalidates() {
        for types in [
            UnprefixedTypes::default(),
            listed(&["py", "std:label"]).unwrap(),
            UnprefixedTypes::not_disabled(&["std:doc", "py:*"]),
        ] {
            // When
            let json = serde_json::to_string(&types).unwrap();

            // Then
            assert_eq!(serde_json::from_str(&json).ok(), Some(types));
        }
        let invalid = r#"{"listed":["entity"]}"#;
        assert!(serde_json::from_str::<UnprefixedTypes>(invalid).is_err());
    }
}
