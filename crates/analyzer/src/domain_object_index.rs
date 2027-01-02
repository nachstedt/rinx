use std::collections::BTreeSet;

use rinx_ast::{DomainObjectBody, ObjectName, Span};
use rinx_index::{DefinedNames, DefinitionKey, GenIndexEntry, ModuleEntry, ProjectIndex};
use rinx_scope::{DefinitionNames, DocumentScopes};

use super::definition_spans::DefinitionSpans;

/// Registers a single `Directive::DomainObject`, written at `span`, under the
/// names `scopes` qualified it to. Its body is indexed once by
/// `index_nodes`, no matter how many names the object declares.
pub(super) fn index_domain_object(
    obj: &rinx_ast::DomainObjectBody,
    span: Option<Span>,
    doc_path: &str,
    index: &mut ProjectIndex,
    names: &mut DefinedNames,
    spans: &mut DefinitionSpans<'_>,
    scopes: &DocumentScopes,
) {
    // `:no-index:` drops the target and the index entry but keeps the body.
    if !obj.no_index() {
        // A name signed twice in one directive — an overload — is one
        // definition: Sphinx's `ObjectDescription.run` adds a target only for
        // the first signature of each name in the block.
        let mut indexed = BTreeSet::new();
        match &*scopes.definition(obj) {
            // A multi-flag `.. option:: -c, --compress` registers several
            // independently-indexed names sharing one rendered `<dt>`.
            DefinitionNames::Options(lines) => {
                for qualified_name in lines.iter().flatten() {
                    if indexed.insert(qualified_name) {
                        index_name(obj, qualified_name, span, doc_path, index, names, spans);
                    }
                }
            }
            DefinitionNames::Object(described) => {
                for qualified_name in described.as_slice() {
                    if indexed.insert(qualified_name) {
                        index_name(obj, qualified_name, span, doc_path, index, names, spans);
                        record_module(obj, qualified_name, doc_path, names);
                    }
                }
            }
        }
    }
}

/// Registers `obj`, written at `span`, as a target under `qualified_name`,
/// and in the general index unless it asked not to be.
fn index_name(
    obj: &DomainObjectBody,
    qualified_name: &str,
    span: Option<Span>,
    doc_path: &str,
    index: &mut ProjectIndex,
    names: &mut DefinedNames,
    spans: &mut DefinitionSpans<'_>,
) {
    names.insert_domain_object(obj.object_type(), qualified_name, doc_path);
    spans.record(
        DefinitionKey::Object(obj.object_type(), ObjectName::new(qualified_name)),
        span,
    );
    if obj.no_index_entry() {
        return;
    }
    let anchor = rinx_ast::domain_object_anchor(obj.object_type(), qualified_name);
    index.genindex_entries.push(GenIndexEntry {
        primary: format!("{qualified_name} ({})", obj.object_type().as_str()),
        subentry: None,
        index_key: None,
        main: false,
        doc_path: doc_path.to_string(),
        anchor,
    });
}

/// Records a `.. py:module::` in [`DefinedNames::modules`], for the module
/// index and the `:mod:` tooltip — what Sphinx's `note_module` does. Any other
/// object type records nothing. Only reached for a module that is indexed at
/// all, since `:no-index:` leaves it out of Sphinx's `modules` too.
fn record_module(obj: &DomainObjectBody, name: &str, doc_path: &str, names: &mut DefinedNames) {
    if let DomainObjectBody::PyModule { options, .. } = obj {
        names.modules.insert(
            rinx_ast::ObjectName::new(name),
            ModuleEntry {
                doc_path: doc_path.to_string(),
                synopsis: options.synopsis.clone(),
                platform: options.platform.clone(),
                deprecated: options.has(rinx_ast::ModuleFlag::Deprecated),
            },
        );
    }
}

#[cfg(test)]
mod basics_tests;
#[cfg(test)]
mod c_tests;
#[cfg(test)]
mod scoping_tests;
