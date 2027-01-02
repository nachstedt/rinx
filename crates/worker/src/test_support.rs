//! The names of an index, for tests in which nothing sets a namespace.

use rinx_ast::Namespace;
use rinx_index::{DefinedNames, ProjectIndex};

/// The names that what sets no namespace defines, to add to them.
pub(crate) fn names_mut(index: &mut ProjectIndex) -> &mut DefinedNames {
    index.names_mut(&Namespace::UNNAMED)
}
