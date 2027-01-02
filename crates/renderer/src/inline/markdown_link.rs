//! A link that Markdown writes to something of the project or of an inventory.
//!
//! [`MarkdownLinkResolver`] finds what it leads to. With a text of its own the
//! link shows that; without one it shows the title of what it leads to, drawn
//! as the role naming that kind of thing draws it.

use std::fmt::Write as _;

use rinx_ast::{LinkAddress, MarkdownLink, MarkdownTarget, TargetName, escape_control_characters};
use rinx_index::{NamesView, relative_doc_href};

use super::any_reference::{external_text, hit_href, hit_target, hit_text};
use super::doc_reference::{doc_text, document_reference_target};
use super::domain_object_reference::module_title_attribute;
use super::download_reference::download_literal;
use super::render_inlines;
use crate::asset_href::{AssetDir, relative_asset_href};
use crate::link::{render_broken_address, render_link};
use crate::resolution::{AnyHit, AnyResolver, LinkedThing, MarkdownLinkResolver, without_prefix};
use crate::{BrokenLink, ReferenceTarget, RenderCtx};

/// Renders `link`, or reports that it leads nowhere. Then a path or a name
/// still links to what was written, but not a destination that no browser can
/// follow, such as `project:page.md`, or should.
pub(super) fn render_markdown_link(html: &mut String, link: &MarkdownLink, ctx: &mut RenderCtx) {
    let resolver = MarkdownLinkResolver {
        any: AnyResolver {
            names: ctx.names,
            domains: &ctx.domain_resolver,
        },
        places: ctx.places,
        written_in: ctx.written_in(),
    };
    let kind = match resolver.resolve(&link.target) {
        Ok(found) => {
            let attributes = attributes(&found, link, ctx.names, ctx.doc_path);
            let shown = shown_text(&found, &link.target, ctx.names);
            render_link(html, &attributes, ctx, |html, ctx| {
                if link.text.is_empty() {
                    html.push_str(&shown);
                } else {
                    render_inlines(html, &link.text, ctx);
                }
            });
            return;
        }
        Err(kind) => kind,
    };
    let destination = link.target.to_string();
    let shown = escape_control_characters(&destination);
    let content = |html: &mut String, ctx: &mut RenderCtx<'_>| {
        if link.text.is_empty() {
            html.push_str(&html_escape::encode_text(&shown));
        } else {
            render_inlines(html, &link.text, ctx);
        }
    };
    let address = match link.target {
        MarkdownTarget::Name(_) | MarkdownTarget::Path(_) => LinkAddress::new(&destination),
        MarkdownTarget::Document(_) | MarkdownTarget::File(_) | MarkdownTarget::Inventory(_) => {
            None
        }
    };
    render_broken_address(html, address.as_ref(), link.title.as_ref(), ctx, content);
    ctx.broken_links.push(BrokenLink {
        kind,
        target: shown.into_owned(),
        span: link.span,
    });
}

/// The attributes of the `<a>` around `link`, which leads to `found`, on the
/// page at `doc_path`. The title the author wrote wins over the one that what
/// it leads to brings.
fn attributes(
    found: &LinkedThing<'_>,
    link: &MarkdownLink,
    names: NamesView<'_>,
    doc_path: &str,
) -> String {
    let class = match found {
        LinkedThing::File(_) => "reference download internal",
        LinkedThing::External(_) => "reference external",
        LinkedThing::Document(_) | LinkedThing::Place(_) | LinkedThing::Named(..) => {
            "reference internal"
        }
    };
    let mut classes = class.to_string();
    for own in &link.classes {
        let _ = write!(
            classes,
            " {}",
            html_escape::encode_double_quoted_attribute(own)
        );
    }
    let download = match found {
        LinkedThing::File(_) => " download=\"\"",
        _ => "",
    };
    let href = href(found, doc_path);
    let mut attributes = format!(
        "class=\"{classes}\"{download} href=\"{}\"",
        html_escape::encode_double_quoted_attribute(&href)
    );
    let title = match (&link.title, found) {
        (Some(title), _) => Some(title.as_str().to_string()),
        (None, LinkedThing::External(hit)) => Some(hit.tooltip()),
        _ => None,
    };
    if let Some(title) = title {
        let title = html_escape::encode_double_quoted_attribute(&title);
        let _ = write!(attributes, " title=\"{title}\"");
    } else if let LinkedThing::Named(
        AnyHit::DomainObject {
            object_type,
            qualified_name,
            doc_path,
        },
        _,
    ) = found
    {
        let index = names.index();
        let title = module_title_attribute(index, *object_type, qualified_name, doc_path);
        attributes.push_str(&title);
    }
    attributes
}

/// The address by which the page at `doc_path` links `found`: only the
/// fragment, for a place on that page.
fn href(found: &LinkedThing<'_>, doc_path: &str) -> String {
    let href = match found {
        LinkedThing::Document(document) => relative_doc_href(document, doc_path),
        LinkedThing::Place(place) => {
            let page = relative_doc_href(&place.doc_path, doc_path);
            format!("{page}#{}", place.id)
        }
        LinkedThing::File(path) => relative_asset_href(AssetDir::Downloads, path, doc_path),
        LinkedThing::Named(hit, _) => hit_href(hit, doc_path),
        LinkedThing::External(hit) => return hit.href(doc_path),
    };
    let own_place = href
        .strip_prefix(&relative_doc_href(doc_path, doc_path))
        .filter(|rest| rest.starts_with('#'))
        .map(str::to_string);
    own_place.unwrap_or(href)
}

/// What names a place that has no title: the destination as it was written,
/// `target`, but only the `name` of `page.md#name`, as in MyST-Parser. That of
/// `#name` keeps its `#`.
fn written_name(target: &MarkdownTarget) -> String {
    match target {
        MarkdownTarget::Document(path) | MarkdownTarget::Path(path) => path.fragment.clone(),
        _ => None,
    }
    .unwrap_or_else(|| target.to_string())
}

/// What names `hit`, to which `target` led by `prefix`, where it has no title. As
/// in MyST-Parser, of `#name` only a label shows the `#`.
fn hit_name(hit: &AnyHit<'_>, prefix: Option<&str>, target: &MarkdownTarget) -> String {
    match (hit, target) {
        (_, MarkdownTarget::Inventory(_)) => hit.listed_name(),
        (AnyHit::Label(_), MarkdownTarget::Name(name)) if prefix.is_some() => {
            format!("#{}", without_prefix(name, name, prefix))
        }
        (AnyHit::Label(label), _) => Some(written_name(target))
            .filter(|written| TargetName::new(written) == *label.name())
            .unwrap_or_else(|| target.to_string()),
        (_, MarkdownTarget::Name(name)) => without_prefix(name, name, prefix).to_string(),
        _ => {
            let written = target.to_string();
            without_prefix(&written, &written, prefix).to_string()
        }
    }
}

/// What a link to `found` without a text shows, as HTML: a title, or without
/// one the destination as it was written, `target`.
fn shown_text(found: &LinkedThing<'_>, target: &MarkdownTarget, names: NamesView<'_>) -> String {
    let written = target.to_string();
    match found {
        LinkedThing::Document(document) => doc_text(names.index(), None, document),
        LinkedThing::Place(place) => {
            let shown = place.title.clone().unwrap_or_else(|| written_name(target));
            html_escape::encode_text(&shown).into_owned()
        }
        LinkedThing::File(_) => download_literal(match target {
            MarkdownTarget::Path(path) => &path.path,
            _ => &written,
        }),
        LinkedThing::Named(hit, prefix) => hit_text(hit, names, &hit_name(hit, *prefix, target)),
        LinkedThing::External(hit) => external_text(hit, None),
    }
}

/// Where a link to `target` leads, resolved by `resolver` for the page at
/// `doc_path`: `None` when it is broken, and for a file, which is no page.
pub(super) fn markdown_link_target(
    target: &MarkdownTarget,
    resolver: &MarkdownLinkResolver<'_, '_>,
    doc_path: &str,
) -> Option<ReferenceTarget> {
    let names = resolver.any.names;
    Some(match resolver.resolve(target).ok()? {
        LinkedThing::Document(document) => document_reference_target(names.index(), document),
        LinkedThing::Place(place) => {
            if let Some(hit) = resolver.label_reached(target, &place) {
                return Some(hit_target(&hit, &hit_name(&hit, None, target), names));
            }
            let title = place.title.unwrap_or_else(|| written_name(target));
            let found = ReferenceTarget::in_document(title, &place.doc_path, Some(place.id));
            match place.definition {
                Some(key) => found.defined_as(key),
                None => found,
            }
        }
        LinkedThing::File(_) => return None,
        LinkedThing::Named(hit, prefix) => hit_target(&hit, &hit_name(&hit, prefix, target), names),
        LinkedThing::External(hit) => {
            ReferenceTarget::external(None, hit.inventory, hit.target, doc_path)
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::test_support::{define_label, names_mut, own_label, seen};
    use rinx_ast::{FragmentedPath, ResolvedLanguage};
    use rinx_index::DefinitionKey;
    use rinx_index::ProjectIndex;

    use super::*;
    use crate::BrokenLinkKind;
    use crate::blocks::render_test_support::with_ctx_for;
    use crate::{Destination, EmbeddedAssets};

    /// A site with a page beside `sub/a.md`, labels on both and a file, linking
    /// into Python's documentation.
    fn index() -> ProjectIndex {
        let mut index = crate::test_support::index_linking_into_python();
        for (document, label, title) in [
            ("sub/a.md", "here", None),
            ("b.md", "there", Some("There <1>")),
            ("c.md", "plain", None),
        ] {
            let name = TargetName::new(label);
            index.documents.insert(document.to_string());
            names_mut(&mut index)
                .targets
                .insert(name.clone(), document.to_string());
            if let Some(title) = title {
                names_mut(&mut index)
                    .target_titles
                    .insert(name, title.to_string());
            }
        }
        index
            .document_titles
            .insert("b.md".to_string(), "B & C".to_string());
        index.linked_files.insert("x y.txt".to_string());
        index
    }

    /// The first link of `source`, as the parser reads it in `sub/a.md`.
    fn link(source: &str) -> MarkdownLink {
        let parsed = rinx_parser::parse("sub/a.md", source, &rinx_parser::ParseCtx::default());
        let Some(rinx_ast::Node::Paragraph { content, .. }) = parsed.document.nodes.first() else {
            panic!("a paragraph");
        };
        let Some(rinx_ast::InlineNode::MarkdownLink(link)) = content.first() else {
            panic!("a link: {content:?}");
        };
        (**link).clone()
    }

    /// What `source`, a link in `sub/a.md`, renders to, and what is wrong.
    fn rendered(source: &str) -> (String, Vec<BrokenLink>) {
        let index = index();
        let mut html = String::new();
        let broken = with_ctx_for(
            &index,
            "sub/a.md",
            ResolvedLanguage::default(),
            &EmbeddedAssets::new(),
            |ctx| {
                render_markdown_link(&mut html, &link(source), ctx);
                ctx.broken_links.clone()
            },
        );
        (html, broken)
    }

    #[test]
    fn test_a_link_shows_its_text_or_the_title_of_what_it_leads_to() {
        for (source, expected) in [
            (
                "[t *x*](../b.md)",
                "<a class=\"reference internal\" href=\"../b.html\">t <em>x</em></a>",
            ),
            (
                "[](../b.md)",
                "<a class=\"reference internal\" href=\"../b.html\">\
                 <span class=\"doc\">B &amp; C</span></a>",
            ),
            (
                "[](../b.md#there \"a \\\"b\\\"\")",
                "<a class=\"reference internal\" href=\"../b.html#there\" \
                 title=\"a &quot;b&quot;\">There &lt;1&gt;</a>",
            ),
            (
                "[](#here)",
                "<a class=\"reference internal\" href=\"#here\">#here</a>",
            ),
            (
                "[](../c.md#plain)",
                "<a class=\"reference internal\" href=\"../c.html#plain\">plain</a>",
            ),
            (
                "[](#there)",
                "<a class=\"reference internal\" href=\"../b.html#there\">There &lt;1&gt;</a>",
            ),
        ] {
            // Given / When
            let (html, broken) = rendered(source);

            // Then
            assert_eq!(html, expected);
            assert_eq!(broken, []);
        }
    }

    #[test]
    fn test_classes_follow_those_that_say_what_the_link_leads_to() {
        // Given
        let index = index();
        let link = MarkdownLink {
            classes: vec!["a".to_string(), "\"b".to_string()],
            ..link("[t](../b.md)")
        };

        // When
        let mut html = String::new();
        with_ctx_for(
            &index,
            "sub/a.md",
            ResolvedLanguage::default(),
            &EmbeddedAssets::new(),
            |ctx| render_markdown_link(&mut html, &link, ctx),
        );

        // Then
        assert_eq!(
            html,
            "<a class=\"reference internal a &quot;b\" href=\"../b.html\">t</a>"
        );
    }

    #[test]
    fn test_a_file_is_a_download_shown_by_its_path() {
        // Given / When — found as a served file, and by its scheme
        let (found, _) = rendered("[](<../x y.txt#L1>)");
        let (named, _) = rendered("[](<path:../x y.txt>)");

        // Then
        assert_eq!(
            found,
            "<a class=\"reference download internal\" download=\"\" \
             href=\"../_downloads/x%20y.txt\">\
             <code class=\"xref download docutils literal notranslate\">\
             <span class=\"pre\">../x</span> <span class=\"pre\">y.txt</span></code></a>"
        );
        assert_eq!(named, found);
    }

    #[test]
    fn test_a_listing_has_its_tooltip_unless_the_link_has_a_title() {
        // Given / When
        let (bare, _) = rendered("[](inv:#dict)");
        let (titled, _) = rendered("[t](inv:#dict 'T')");

        // Then
        let address = "class=\"reference external\" \
                       href=\"https://docs.python.org/3/library/stdtypes.html#dict\"";
        assert_eq!(
            bare,
            format!(
                "<a {address} title=\"(in Python v3.12)\">\
                 <code class=\"xref any docutils literal\">dict</code></a>"
            )
        );
        assert_eq!(titled, format!("<a {address} title=\"T\">t</a>"));
    }

    #[test]
    fn test_a_broken_link_stays_a_link_where_a_browser_can_follow_it() {
        for (source, html, target) in [
            (
                "[](#no)",
                "<a href=\"#no\" class=\"broken-link\">#no</a>",
                "#no",
            ),
            (
                "[*t*](no.md)",
                "<a href=\"no.md\" class=\"broken-link\"><em>t</em></a>",
                "no.md",
            ),
            (
                "[](project:no.md)",
                "<span class=\"broken-link\">no.md</span>",
                "no.md",
            ),
            (
                "[t](inv:#no)",
                "<span class=\"broken-link\">t</span>",
                "inv:#no",
            ),
        ] {
            // Given / When
            let (shown, broken) = rendered(source);

            // Then
            assert_eq!(shown, html);
            assert_eq!(broken.len(), 1);
            assert_eq!(broken[0].target, target);
            assert!(broken[0].span.is_some());
        }
        assert_eq!(rendered("[](#no)").1[0].kind, BrokenLinkKind::Link);
    }

    /// `body` with what `source`, a link in `sub/a.md`, leads to.
    fn with_found<R>(
        source: &str,
        body: impl FnOnce(&LinkedThing<'_>, &MarkdownLink, &ProjectIndex) -> R,
    ) -> R {
        let index = index();
        let places = crate::resolution::LinkPlaces::new(seen(&index), None);
        let domains = crate::resolution::DomainObjectResolver::new(seen(&index));
        let resolver = MarkdownLinkResolver {
            any: AnyResolver {
                names: seen(&index),
                domains: &domains,
            },
            places: &places,
            written_in: "sub/a.md",
        };
        let link = link(source);
        let found = resolver.resolve(&link.target).expect("it leads somewhere");
        body(&found, &link, &index)
    }

    #[test]
    fn test_href_is_relative_and_only_a_fragment_on_the_page_itself() {
        for (source, on_page, expected) in [
            ("[](#here)", "sub/a.md", "#here"),
            ("[](#here)", "b.md", "sub/a.html#here"),
            ("[](a.md)", "sub/a.md", "a.html"),
            ("[](#there)", "sub/a.md", "../b.html#there"),
            ("[](path:c.txt)", "sub/a.md", "../_downloads/sub/c.txt"),
        ] {
            // Given / When
            let href = with_found(source, |found, _, _| href(found, on_page));

            // Then
            assert_eq!(href, expected, "{source} on {on_page}");
        }
    }

    #[test]
    fn test_attributes_and_shown_text_of_what_was_found() {
        // Given / When
        let (attributes, shown) = with_found("[](#there)", |found, link, index| {
            (
                attributes(found, link, seen(index), "c.md"),
                shown_text(found, &link.target, seen(index)),
            )
        });

        // Then
        assert_eq!(
            attributes,
            "class=\"reference internal\" href=\"b.html#there\""
        );
        assert_eq!(shown, "There &lt;1&gt;");
    }

    #[test]
    fn test_written_name_is_what_follows_the_page() {
        // Given
        let page = |written| MarkdownTarget::Path(FragmentedPath::new(written));

        // When / Then
        for (target, name) in [
            (page("a.md#b"), "b"),
            (page("a"), "a"),
            (MarkdownTarget::Document(FragmentedPath::new("a.md#b")), "b"),
            (MarkdownTarget::Name("b".to_string()), "#b"),
        ] {
            assert_eq!(written_name(&target), name);
        }
    }

    #[test]
    fn test_hit_name_is_the_whole_destination_where_all_of_it_names_a_label() {
        // Given
        let mut index = ProjectIndex::default();
        for name in ["b", "a#b"] {
            define_label(&mut index, name, "a.md");
        }
        let label = |name| AnyHit::Label(own_label(&index, name));
        let path = MarkdownTarget::Path(FragmentedPath::new("a#B"));
        let name = MarkdownTarget::Name("b".to_string());

        // When / Then
        assert_eq!(hit_name(&label("b"), None, &path), "B");
        assert_eq!(hit_name(&label("a#b"), None, &path), "a#B");
        assert_eq!(hit_name(&label("b"), None, &name), "#b");
        // What is before the colon is no prefix unless it led there.
        let colon = MarkdownTarget::Name("a:b".to_string());
        assert_eq!(hit_name(&label("a#b"), None, &colon), "#a:b");
        assert_eq!(hit_name(&label("b"), Some("a"), &colon), "#b");
        assert_eq!(
            hit_name(&AnyHit::Document { doc_path: "b.md" }, None, &name),
            "b"
        );
    }

    #[test]
    fn test_a_broken_link_keeps_its_title_and_names_no_control_character() {
        // Given / When
        let (titled, _) = rendered("[x](nope \"a \\\"b\\\"\")");
        let (html, broken) = rendered("[](%01a%0Ab)");

        // Then
        assert_eq!(
            titled,
            "<a href=\"nope\" title=\"a &quot;b&quot;\" class=\"broken-link\">x</a>"
        );
        assert_eq!(
            html,
            "<a href=\"%01a%0Ab\" class=\"broken-link\">\\u{1}a\\nb</a>"
        );
        assert_eq!(broken[0].target, "\\u{1}a\\nb");
    }

    #[test]
    fn test_an_object_is_shown_by_its_name_alone() {
        // Given / When
        let shown = with_found("[](#dict)", |found, link, index| {
            shown_text(found, &link.target, seen(index))
        });

        // Then
        assert_eq!(
            shown,
            "<code class=\"xref any docutils literal\">dict</code>"
        );
    }

    #[test]
    fn test_markdown_link_target_is_what_a_reader_is_sent_to() {
        // Given
        let index = index();
        let places = crate::resolution::LinkPlaces::new(seen(&index), None);
        let domains = crate::resolution::DomainObjectResolver::new(seen(&index));
        let resolver = MarkdownLinkResolver {
            any: AnyResolver {
                names: seen(&index),
                domains: &domains,
            },
            places: &places,
            written_in: "sub/a.md",
        };
        let target =
            |source: &str| markdown_link_target(&link(source).target, &resolver, "sub/a.md");

        // When
        let label = target("[](../b.md#there)").expect("a label");

        // Then
        assert_eq!(label.title, "There <1>");
        assert_eq!(
            label.destination,
            Destination::Document {
                doc_path: "b.md".to_string(),
                anchor: Some("there".to_string()),
            }
        );
        assert_eq!(target("[](../b.md)").expect("a document").title, "B & C");
        assert!(target("[](inv:#dict)").is_some());
        assert_eq!(target("[](path:x.txt)"), None);
        assert_eq!(target("[](#no)"), None);
        let own = target("[](#here)").expect("a label");
        assert_eq!(
            own.definition,
            Some(DefinitionKey::Label(TargetName::new("here")))
        );
    }
}
