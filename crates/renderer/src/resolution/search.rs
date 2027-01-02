//! The one search behind every reference that names a label, a glossary term, a
//! domain object, an option or an equation, or any of them.
//!
//! # Search order
//!
//! 1. The name as it is written, in each of the
//!    [`steps`](rinx_index::NamesView::steps) that search the site: the
//!    document's own namespace completely, then the others for what is listed in
//!    `unprefixed_types`. Then in the inventories, if there are any for that kind
//!    of thing. So a name that merely contains a colon still resolves.
//! 2. What follows a prefix (`extdocs:installation`): in the namespace called
//!    so, or else in the inventory. No site has both.
//!
//! One that is defined twice is not looked for any further: this site does have
//! it, and a link elsewhere would hide that.
//!
//! What a family of names finds in one step is its own matter: an object is
//! searched in its scopes, a term in any case. Where several namespaces have
//! something, none is chosen: only inventories have an order that an author
//! wrote.

#[cfg(test)]
mod namespace_tests;

use rinx_ast::{InventorySelector, ObjectType, SourceFormat};
use rinx_index::{BehindPrefix, NamesView, SearchStep};

use super::ExternalHit;
use super::external::how_to_prefix;
use crate::BrokenLinkKind;
use crate::broken_link::{FoundElsewhere, UnprefixedListing};

/// What to do for a name to be reached that no prefix leads to.
const NAME_THE_NAMESPACE: &str = "give its library a 'namespace', to write in front of it";

/// What a search found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Found<'a, T> {
    /// Something of this site.
    InSite(T),
    /// What an inventory lists.
    External(ExternalHit<'a>),
    Nothing,
}

/// A name that is looked up in one step.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Lookup<'a, 't> {
    pub step: SearchStep<'a>,
    pub name: &'t str,
    /// The prefix that stood in front of the name.
    pub prefix: Option<&'a str>,
}

impl<'a, 't> Lookup<'a, 't> {
    /// The lookup of a target as it is written.
    pub(crate) const fn as_written(step: SearchStep<'a>, name: &'t str) -> Self {
        Self {
            step,
            name,
            prefix: None,
        }
    }
}

/// Searches for `target` in the order the module documentation gives, `in_step`
/// being what a family of names finds in one step, and `in_inventories` in the
/// inventories, by their prefix too.
pub(crate) fn search<'a, T>(
    names: NamesView<'a>,
    target: &str,
    selector: &InventorySelector,
    in_step: impl Fn(Lookup<'a, '_>) -> Option<T>,
    in_inventories: impl FnOnce() -> Option<ExternalHit<'a>>,
) -> Found<'a, T> {
    let mut steps = names.steps(selector);
    if let Some(found) = steps.find_map(|step| in_step(Lookup::as_written(step, target))) {
        return Found::InSite(found);
    }
    if let Some(hit) = in_inventories() {
        return Found::External(hit);
    }
    let behind = names.behind_prefix(target, selector);
    let behind = behind.map(|BehindPrefix { prefix, step, name }| Lookup {
        prefix: Some(prefix),
        ..Lookup::as_written(step, name)
    });
    behind
        .and_then(in_step)
        .map_or(Found::Nothing, Found::InSite)
}

/// `display`, what a reference to `written` shows, without the `prefix:` that led
/// to it, as Sphinx shows it for an inventory (`_create_element_from_result`),
/// but only where the author gave the reference no title of its own. A title that
/// says just what the target does is taken for none, since a role's text does not
/// tell them apart.
///
/// The `()` after a function may be in one alone: `add_function_parentheses`
/// adds it to the display, and none is ever in the target.
pub(crate) fn without_prefix<'d>(display: &'d str, written: &str, prefix: Option<&str>) -> &'d str {
    let name = |text: &'d str| text.strip_suffix("()").unwrap_or(text).trim_end();
    if display != written && name(display) != written {
        return display;
    }
    prefix
        .and_then(|prefix| display.strip_prefix(prefix)?.strip_prefix(':'))
        .unwrap_or(display)
}

/// The role that finds an equation, which cannot follow `external:`.
const EQUATION_ROLE: &str = "eq";

/// The role that finds a label and nothing else.
pub(super) const LABEL_ROLE: &str = "std:ref";

/// Something that a namespace has, as it is named in full.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FullName {
    /// Its type in an inventory and in `unprefixed_types`, which an equation has
    /// none of.
    pub entry_type: Option<String>,
    /// The role that finds nothing else by this name.
    pub role: String,
    /// What the role says.
    pub written: String,
    /// What an inventory calls it: another name only for the option of a program.
    pub listed: String,
}

impl FullName {
    /// `name` of the type `entry_type`, which `role` names.
    pub(crate) fn new(entry_type: &str, role: &str, name: &str) -> Self {
        Self {
            entry_type: Some(entry_type.to_string()),
            role: role.to_string(),
            written: name.to_string(),
            listed: name.to_string(),
        }
    }

    /// The object `qualified_name`.
    pub(crate) fn of_object(object_type: ObjectType, qualified_name: &str) -> Self {
        let role = format!(
            "{}:{}",
            object_type.domain().as_str(),
            object_type.role_name()
        );
        Self::new(&object_type.domain_qualified_str(), &role, qualified_name)
    }

    /// The equation `label`.
    pub(crate) fn of_equation(label: &str) -> Self {
        Self {
            entry_type: None,
            ..Self::new("", EQUATION_ROLE, label)
        }
    }

    /// The role that reaches this in the namespace called `prefix`, or in the one
    /// without a name, where none may.
    pub(crate) fn role_into(&self, prefix: Option<&str>, format: SourceFormat) -> Option<String> {
        match prefix {
            Some(prefix) => Some(self.prefixed_role(prefix, format)),
            None => self.external_role(format),
        }
    }

    /// The role that reaches this in the namespace called `prefix`.
    pub(crate) fn prefixed_role(&self, prefix: &str, format: SourceFormat) -> String {
        format.role(&self.role, &format!("{prefix}:{}", self.written))
    }

    /// The `:external:` role that reaches this. There is none for an equation, but
    /// by its `:name:` it is a label.
    pub(crate) fn external_role(&self, format: SourceFormat) -> Option<String> {
        self.entry_type.as_ref()?;
        let role = match self.role.as_str() {
            EQUATION_ROLE => LABEL_ROLE,
            role => role,
        };
        Some(format.role(&format!("external:{role}"), &self.written))
    }

    /// What this is, in a message.
    fn kind(&self) -> &str {
        self.entry_type.as_deref().unwrap_or("an equation")
    }
}

/// What to write for the role `role`, which has the target `target`, to lead to
/// `found`, all that its search finds in the namespace called `prefix`: `None` if
/// nothing does.
pub(crate) fn way_by_role(
    role: &str,
    target: &str,
    format: SourceFormat,
    prefix: Option<&str>,
    found: &[FullName],
) -> Option<String> {
    Some(match (prefix, found) {
        (Some(prefix), [one]) => how_to_prefix(prefix, &one.written),
        (None, [one]) if one.entry_type.is_none() => return None,
        (None, [one]) if one.written == target => {
            format!("write it with the role 'external:{role}'")
        }
        (None, [one]) => format!("write '{}' with the role 'external:{role}'", one.written),
        (_, several) => {
            let roles = several.iter().map(|it| it.role_into(prefix, format));
            format!("write {}", roles.collect::<Option<Vec<_>>>()?.join(" or "))
        }
    })
}

/// That another namespace has what a reference missed, which is so far reported as
/// `missed`; or else `missed`, as an error, if an inventory may still have it.
///
/// `found_in` is what the reference finds in a step, and `way_into` what to write
/// for it to lead there, in the namespace of a name or the one without.
pub(crate) fn unless_in_another_namespace<'a>(
    names: NamesView<'a>,
    selector: &InventorySelector,
    missed: BrokenLinkKind,
    found_in: impl Fn(SearchStep<'a>) -> Vec<FullName>,
    way_into: impl Fn(Option<&str>, &[FullName]) -> Option<String>,
) -> Result<BrokenLinkKind, BrokenLinkKind> {
    match selector {
        InventorySelector::Any => {}
        InventorySelector::Named(name) if names.index().has_namespace(name.as_str()) => {
            return Ok(missed);
        }
        InventorySelector::ExternalOnly | InventorySelector::Named(_) => return Err(missed),
    }
    let elsewhere = names.steps_elsewhere().map(|(namespace, step)| {
        let found = found_in(step);
        (namespace.name(), found)
    });
    let elsewhere: Vec<_> = elsewhere.filter(|(_, found)| !found.is_empty()).collect();
    if elsewhere.is_empty() {
        return Err(missed);
    }
    // To list the type, and to name no namespace, helps only where nothing else
    // that is found then clashes.
    let together = found_in(names.step_if_all_were_listed());
    let only = match &together[..] {
        [only] => Some(only),
        _ => None,
    };
    let places = elsewhere.iter().map(|(prefix, found)| {
        let mut kinds: Vec<&str> = found.iter().map(FullName::kind).collect();
        kinds.dedup();
        FoundElsewhere {
            place: prefix.map_or_else(
                || "the namespace without a name".to_string(),
                |prefix| format!("the namespace '{prefix}'"),
            ),
            kind: kinds.join(" and "),
        }
    });
    let ways = elsewhere.iter().map(|(prefix, found)| {
        let is_reached = prefix.is_some() || *found == together;
        let way = is_reached.then(|| way_into(*prefix, found)).flatten();
        way.unwrap_or_else(|| NAME_THE_NAMESPACE.to_string())
    });
    let entry_type = only.and_then(|it| it.entry_type.as_deref());
    let unprefixed_types = &names.index().unprefixed_types;
    Ok(BrokenLinkKind::Unprefixed {
        missed: Box::new(missed),
        listing: UnprefixedListing {
            found_in: places.collect(),
            how_to_prefix: ways.collect::<Vec<_>>().join(", or "),
            how_to_allow: entry_type.map(|it| unprefixed_types.how_to_allow(it)),
        },
    })
}
