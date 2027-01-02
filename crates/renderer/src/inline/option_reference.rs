//! `:option:` cross-reference rendering.

use super::RefText;
use rinx_ast::{InventorySelector, ObjectType, StdObjectType};

use super::domain_object_reference::{domain_object_href, domain_object_reference_target};
use super::external_link::write_external_link;
use crate::link::LinkWriter;
use crate::resolution::{OptionResolution, OptionResolver, without_prefix};
use crate::{BrokenLink, BrokenLinkKind, ReferenceTarget};

/// Renders a `:option:` cross-reference.
///
/// Delegates the search to [`crate::resolution::option`] (its module doc
/// comment documents the ambient-program/global-fallback/embedded-program
/// search order) and only decides here what each outcome looks like on the
/// page — the same split [`super::domain_object_reference::render_inline_domain_object_reference`]
/// makes for `:func:`/`:py:func:`/etc.
pub(super) fn render_inline_option_reference(
    html: &mut LinkWriter<'_>,
    reference: RefText<'_>,
    inventory: &InventorySelector,
    resolver: &OptionResolver<'_>,
    ambient_program: Option<&str>,
    doc_path: &str,
    broken_links: &mut Vec<BrokenLink>,
) {
    let RefText {
        display,
        target,
        link,
        span,
    } = reference;
    let literal_of = |text: &str| {
        format!(
            "<code class=\"xref std cmdoption docutils literal\">{}</code>",
            html_escape::encode_text(text)
        )
    };
    let literal = literal_of(display);
    if !link {
        html.push_str(&literal);
        return;
    }

    match resolver.resolve(ambient_program, target, inventory) {
        OptionResolution::Resolved {
            name,
            doc_path: target_doc_path,
            prefix,
        } => {
            let href = domain_object_href(
                ObjectType::Std(StdObjectType::Cmdoption),
                &name.qualified(),
                target_doc_path,
                doc_path,
            );
            let href_attr = html_escape::encode_double_quoted_attribute(&href);
            html.write_link(
                format_args!("class=\"reference internal\" href=\"{href_attr}\""),
                literal_of(without_prefix(display, target, prefix)),
            );
        }
        OptionResolution::External(hit) => {
            write_external_link(
                html,
                &hit,
                doc_path,
                &literal_of(hit.shown(display, target)),
            );
        }
        OptionResolution::Contested { documents } => {
            html.write_broken_link("#", literal);
            broken_links.push(BrokenLink {
                kind: BrokenLinkKind::AmbiguousTarget { documents },
                target: target.to_string(),
                span,
            });
        }
        OptionResolution::NotFound => {
            html.write_broken_link("#", literal);
            broken_links.push(BrokenLink {
                kind: resolver.unresolved_kind(ambient_program, target, inventory),
                target: target.to_string(),
                span,
            });
        }
    }
}

/// Where the `:option:` to `target`, written under `ambient_program` in the
/// page at `doc_path`, leads — `None` whenever
/// [`render_inline_option_reference`] would draw it broken.
pub(super) fn option_target(
    target: &str,
    inventory: &InventorySelector,
    resolver: &OptionResolver<'_>,
    ambient_program: Option<&str>,
    doc_path: &str,
) -> Option<ReferenceTarget> {
    match resolver.resolve(ambient_program, target, inventory) {
        OptionResolution::Resolved {
            name,
            doc_path: target_doc,
            ..
        } => Some(domain_object_reference_target(
            ObjectType::Std(StdObjectType::Cmdoption),
            &name.qualified(),
            target_doc,
        )),
        OptionResolution::External(hit) => Some(ReferenceTarget::external(
            None,
            hit.inventory,
            hit.target,
            doc_path,
        )),
        OptionResolution::Contested { .. } | OptionResolution::NotFound => None,
    }
}
