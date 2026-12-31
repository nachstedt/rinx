//! A library's parse configuration — its `rinx_parser.toml`.
//!
//! What a project tells the parser that is neither a document nor a single
//! setting a build rule can spell: the roles it ignores, whether its prose is
//! set in smart typography, whether a function's name is shown with a `()`,
//! whether the site's search finds its pages, and how its Markdown is read.
//! Kept apart from the site's `rinx.toml`, which only the renderer reads, so
//! that each is a cache firewall for the other: editing renderer metadata re-parses
//! nothing, and editing this re-parses only the libraries naming it.
//!
//! The Bazel build hands it to every parse action of a `rinx_library` that
//! names it in `parse_config`; the language server reads the same file beside
//! a Sphinx project's `conf.py`. Both load it through [`load_parser_config`],
//! so the two cannot read it differently.

mod myst;

pub use myst::{
    AddressConversion, AddressTab, AnchorDepth, Checkboxes, Fault, MystConfig, MystTable, Setting,
    SettingValue, is_refused_myst_default, myst_setting_names, page_myst_setting_items,
    page_myst_setting_names, page_myst_setting_values, read_myst_settings,
    refused_myst_setting_names,
};
pub(crate) use myst::{Scope, read_settings};

use std::collections::BTreeSet;
use std::fmt;
use std::sync::LazyLock;

use serde::Deserialize;

use rinx_ast::{Domain, is_simple_reference_name};

use crate::ParseCtx;
use crate::inline::is_fixed_role_in;

/// A library's parse configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParserConfig {
    /// The roles the library's documents may write that this build shows as
    /// their text, rather than as the source they were written as.
    pub ignored_roles: IgnoredRoles,
    /// Whether prose is set in smart typography: Sphinx's `conf.py` setting
    /// of the same name, which covers dashes and ellipses too.
    pub smartquotes: bool,
    /// Whether `:func:` and `:meth:` show a `()` after the name: Sphinx's
    /// `conf.py` setting of the same name. Turned off, they also leave out one
    /// the author wrote.
    pub add_function_parentheses: bool,
    /// Whether the site's search finds the documents. Turned off, each is read
    /// as if it opened with `:no-search:`.
    pub search: bool,
    /// How the library's Markdown documents are read.
    pub myst: MystConfig,
}

impl Default for ParserConfig {
    fn default() -> Self {
        Self {
            ignored_roles: IgnoredRoles::default(),
            smartquotes: true,
            add_function_parentheses: true,
            search: true,
            myst: MystConfig::default(),
        }
    }
}

impl ParserConfig {
    /// The configuration of a library naming no `rinx_parser.toml`.
    #[must_use]
    pub fn empty_ref() -> &'static Self {
        static EMPTY: LazyLock<ParserConfig> = LazyLock::new(ParserConfig::default);
        &EMPTY
    }
}

/// Roles a project's documents use that this build does not implement, and
/// that the project asks it to show as their text — the roles of a Sphinx
/// extension of its own, say, whose links this build cannot make.
///
/// Every name is one a document can write and no role of this build answers
/// to whatever the default domain: a role it implements is matched before an
/// ignored one could be, so listing it would say nothing. A bare `macro` may be
/// listed, being a role only where `c` is the default domain.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IgnoredRoles(BTreeSet<String>);

impl IgnoredRoles {
    /// The roles `names` lists.
    ///
    /// # Errors
    ///
    /// One [`InvalidIgnoredRole`] per name refused: one no document could
    /// write as a role, one this build implements, or one listed twice.
    pub fn new(names: Vec<String>) -> Result<Self, Vec<InvalidIgnoredRole>> {
        let mut set = BTreeSet::new();
        let mut errors = Vec::new();
        for name in names {
            let reason = if !is_simple_reference_name(&name) {
                Some(IgnoredRoleFault::NotARoleName)
            } else if is_role_whatever_the_domain(&name) {
                Some(IgnoredRoleFault::Implemented)
            } else if set.contains(&name) {
                Some(IgnoredRoleFault::Repeated)
            } else {
                None
            };
            match reason {
                Some(fault) => errors.push(InvalidIgnoredRole { name, fault }),
                None => {
                    set.insert(name);
                }
            }
        }
        if errors.is_empty() {
            Ok(Self(set))
        } else {
            Err(errors)
        }
    }

    /// Whether `name`, as a document wrote it, is ignored: in any letter case,
    /// as docutils reads a role's name.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.0.contains(name) || {
            let lowered = name.to_lowercase();
            self.0
                .iter()
                .any(|ignored| ignored.to_lowercase() == lowered)
        }
    }

    /// Every ignored role, in order.
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }
}

/// Whether this build implements a role called `name` in documents of every
/// default domain.
fn is_role_whatever_the_domain(name: &str) -> bool {
    [Domain::Py, Domain::C]
        .into_iter()
        .all(|domain| is_fixed_role_in(name, &ParseCtx::with_domain(domain)))
}

/// A name [`IgnoredRoles::new`] refused, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidIgnoredRole {
    pub name: String,
    pub fault: IgnoredRoleFault,
}

/// Why a name cannot be ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoredRoleFault {
    /// No document could write it as a role.
    NotARoleName,
    /// This build implements it, so it is never unknown.
    Implemented,
    /// It is listed more than once.
    Repeated,
}

impl fmt::Display for InvalidIgnoredRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = &self.name;
        match self.fault {
            IgnoredRoleFault::NotARoleName => {
                write!(
                    f,
                    "ignored role '{name}' is not a name a role is written with"
                )
            }
            IgnoredRoleFault::Implemented => {
                write!(f, "ignored role '{name}' is one rinx implements")
            }
            IgnoredRoleFault::Repeated => write!(f, "ignored role '{name}' is listed twice"),
        }
    }
}

/// Reads a `rinx_parser.toml`, reporting every fault in it rather than the
/// first.
///
/// # Errors
///
/// One message per fault: text that is not a table of the expected shape — an
/// unknown key included, so a misspelt one does not silently mean nothing —
/// a name [`IgnoredRoles::new`] refuses, or a setting of MyST-Parser rinx does
/// not have.
pub fn load_parser_config(text: &str) -> Result<ParserConfig, Vec<String>> {
    let raw: RawParserConfig = toml::from_str(text).map_err(|error| vec![error.to_string()])?;
    let ignored_roles = IgnoredRoles::new(raw.ignored_roles)
        .map_err(|errors| errors.iter().map(ToString::to_string).collect::<Vec<_>>());
    let myst = myst::read_myst_config(&raw.myst);
    let (ignored_roles, myst) = match (ignored_roles, myst) {
        (Ok(ignored_roles), Ok(myst)) => (ignored_roles, myst),
        (roles, myst) => {
            let faults = [roles.err(), myst.err()];
            return Err(faults.into_iter().flatten().flatten().collect());
        }
    };
    let defaults = ParserConfig::empty_ref();
    Ok(ParserConfig {
        ignored_roles,
        smartquotes: raw.smartquotes.unwrap_or(defaults.smartquotes),
        add_function_parentheses: raw
            .add_function_parentheses
            .unwrap_or(defaults.add_function_parentheses),
        search: raw.search.unwrap_or(defaults.search),
        myst,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawParserConfig {
    #[serde(default)]
    ignored_roles: Vec<String>,
    smartquotes: Option<bool>,
    add_function_parentheses: Option<bool>,
    search: Option<bool>,
    #[serde(default)]
    myst: toml::Table,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    #[test]
    fn test_is_role_whatever_the_domain_is_not_one_domains_bare_name() {
        // Given / When / Then
        for name in ["ref", "func", "data", "c:macro"] {
            assert!(is_role_whatever_the_domain(name), "{name}");
        }
        for name in ["macro", "class", "issue"] {
            assert!(!is_role_whatever_the_domain(name), "{name}");
        }
    }

    #[test]
    fn test_load_parser_config_reads_the_ignored_roles() {
        // Given
        let text = "ignored_roles = [\"issue\", \"cite:p\"]\n";

        // When
        let config = load_parser_config(text).expect("the config should load");

        // Then
        assert_eq!(
            config.ignored_roles.iter().collect::<Vec<_>>(),
            ["cite:p", "issue"]
        );
    }

    #[test]
    fn test_load_parser_config_reads_an_empty_file_as_the_default() {
        // Given / When
        let config = load_parser_config("").expect("the config should load");

        // Then
        assert_eq!(&config, ParserConfig::empty_ref());
    }

    #[test]
    fn test_load_parser_config_refuses_an_unknown_key() {
        // Given — a misspelt key must not silently mean "nothing"
        let text = "ignore_roles = [\"issue\"]\n";

        // When
        let errors = load_parser_config(text).expect_err("the config should be refused");

        // Then
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("ignore_roles"), "{errors:?}");
    }

    #[test]
    fn test_load_parser_config_reports_every_refused_role() {
        // Given
        let text = "ignored_roles = [\"ref\", \"s-\", \"gh\", \"gh\"]\n";

        // When
        let errors = load_parser_config(text).expect_err("the config should be refused");

        // Then
        assert_eq!(
            errors,
            [
                "ignored role 'ref' is one rinx implements",
                "ignored role 's-' is not a name a role is written with",
                "ignored role 'gh' is listed twice",
            ]
        );
    }

    #[test]
    fn test_load_parser_config_reports_the_faults_of_both_tables() {
        // Given
        let text = "ignored_roles = [\"ref\"]\n[myst]\nheading_anchors = 9\n";

        // When
        let errors = load_parser_config(text).expect_err("the config should be refused");

        // Then
        assert_eq!(errors.len(), 2);
        let config = load_parser_config("[myst]\nheading_anchors = 3\n").expect("valid");
        assert!(config.myst.heading_anchors.covers(3));
    }

    #[test]
    fn test_load_parser_config_reads_smartquotes() {
        // Given / When / Then
        let smartquotes = |text| load_parser_config(text).map(|config| config.smartquotes);
        assert_eq!(smartquotes(""), Ok(true));
        assert_eq!(smartquotes("smartquotes = true\n"), Ok(true));
        assert_eq!(smartquotes("smartquotes = false\n"), Ok(false));
        assert!(smartquotes("smartquotes = \"qDe\"\n").is_err());
    }

    #[test]
    fn test_load_parser_config_reads_add_function_parentheses() {
        // Given / When / Then
        let added = |text| load_parser_config(text).map(|config| config.add_function_parentheses);
        assert_eq!(added(""), Ok(true));
        assert_eq!(added("add_function_parentheses = true\n"), Ok(true));
        assert_eq!(added("add_function_parentheses = false\n"), Ok(false));
        assert!(added("add_function_parentheses = \"no\"\n").is_err());
    }

    #[test]
    fn test_load_parser_config_reads_search() {
        // Given / When / Then
        let search = |text| load_parser_config(text).map(|config| config.search);
        assert_eq!(search(""), Ok(true));
        assert_eq!(search("search = true\n"), Ok(true));
        assert_eq!(search("search = false\n"), Ok(false));
        assert!(search("search = \"no\"\n").is_err());
    }

    #[test]
    fn test_ignored_roles_contains_the_names_listed_in_any_case() {
        // Given
        let roles = IgnoredRoles::new(names(&["issue", "Bug"])).expect("valid");

        // When / Then
        assert!(roles.contains("issue"));
        assert!(roles.contains("Issue"));
        assert!(roles.contains("bug"));
        assert!(!roles.contains("gh"));
    }

    #[test]
    fn test_ignored_roles_refuses_a_domain_role_rinx_implements() {
        // Given / When
        let errors = IgnoredRoles::new(names(&["py:func"])).expect_err("refused");

        // Then
        assert_eq!(errors[0].fault, IgnoredRoleFault::Implemented);
    }

    #[test]
    fn test_ignored_roles_take_every_name_a_document_can_write() {
        // Given
        let written = ["cpp:class", "monitoring-event", "a.b", "é"];
        let unwritable = ["", ":issue:", "a::b", "s-"];

        // When
        let taken = IgnoredRoles::new(written.map(String::from).to_vec());
        let refused = IgnoredRoles::new(unwritable.map(String::from).to_vec());

        // Then
        assert!(taken.is_ok(), "{taken:?}");
        let errors = refused.unwrap_err();
        assert_eq!(errors.len(), unwritable.len());
        assert!(
            errors
                .iter()
                .all(|error| error.fault == IgnoredRoleFault::NotARoleName)
        );
    }
}
