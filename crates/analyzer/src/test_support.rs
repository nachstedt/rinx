//! The names of an index, for tests in which nothing sets a namespace.

use rinx_ast::Namespace;
use rinx_index::{DefinedNames, NamesView, ProjectIndex};
use std::sync::LazyLock;

/// The names that what sets no namespace defines, to add to them.
pub(crate) fn names_mut(index: &mut ProjectIndex) -> &mut DefinedNames {
    index.names_mut(&Namespace::UNNAMED)
}

/// The names that what sets no namespace defines, none in an index of nothing.
pub(crate) fn names_of(index: &ProjectIndex) -> &DefinedNames {
    static NONE: LazyLock<DefinedNames> = LazyLock::new(DefinedNames::default);
    let mut defined = index.names_by_namespace();
    let unnamed = defined.find(|(namespace, _)| **namespace == Namespace::UNNAMED);
    unnamed.map_or(&NONE, |(_, names)| names)
}

/// The names that a reference finds from where no namespace is set.
pub(crate) fn seen(index: &ProjectIndex) -> NamesView<'_> {
    index.names_seen_from(&Namespace::UNNAMED)
}
