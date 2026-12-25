//! The roles, one module each: a role's [`spec::RoleSpec`], the data
//! `super::role_table` finds it by and completion lists, and its handler,
//! which [`super::dispatch::handle_role`] calls. A handler is given the text of
//! the role, never its markup.
//!
//! The Python-only roles (`:func:`/`:mod:`/`:data:`/`:meth:`/`:class:`/
//! `:attr:`/`:exc:`) and the C-only ones (`:macro:`/`:struct:`/`:union:`/
//! `:type:`) differ in the object type their name means only, so [`target`]
//! reads the text of them all. The `std`-domain roles name a target of their
//! own kind (`:ref:`/`:term:`/`:option:`/`:program:`).
//!
//! [`math`], [`code`], [`script`], [`title_reference`], [`custom`], [`any`],
//! [`doc`], [`download`], [`registry`], [`pep_reference`], [`rfc_reference`]
//! and [`index`] are the exceptions to the per-domain grouping:
//! `:math:`/`:eq:`, `:code:`, `:sub:`/`:sup:`, `:title-reference:` and the
//! roles a `.. role::` derives from them belong to no domain,
//! `:any:` searches every one, `:doc:` names a document rather than an
//! object, `:download:` a file, `:pep:`/`:rfc:`/`:cve:`/`:cwe:` and
//! docutils' `:pep-reference:`/`:rfc-reference:` a page outside the site, and
//! `:index:` nothing at all, so they sit flat here.

pub(super) mod any;
pub(super) mod c;
pub(super) mod code;
pub(super) mod custom;
pub(super) mod doc;
pub(super) mod download;
pub(super) mod entity;
pub(super) mod index;
pub(super) mod math;
pub(super) mod numref;
pub(super) mod pep_reference;
pub(super) mod py;
pub(super) mod registry;
pub(super) mod rfc_reference;
pub(super) mod script;
pub(super) mod spec;
pub(super) mod std_;
pub(super) mod target;
pub(super) mod title_reference;
