//! `:numref:` rendering: a link to a labelled figure, table, code block or
//! section, showing its number in the site's (or the role's own) format.
//!
//! Resolution follows Sphinx's order, which decides which problem an author
//! is told about when several apply: a label naming nothing numbered at all
//! is a broken link; then `numfig` being off (for anything but a section);
//! then an element with no number; then a `{name}` with no caption to fill it.
//! Every refusal is shown as the text the role was written with, unlinked, as
//! Sphinx shows it.

use std::fmt::Write as _;

use rinx_ast::{
    EnumerableKind, InlineNode, InventorySelector, NumberFormat, SourceFormat, Span, TargetName,
};
use rinx_index::{Label, NameLookup, NamesView, NumrefSubject, join_number};

use crate::RenderCtx;
use crate::link::LinkWriter;
use crate::numbering::Numbering;
use crate::resolution::{
    Found, Lookup, ambiguous, full_name_of_label, label_href, search, unless_in_another_namespace,
    way_by_role, without_prefix,
};
use crate::{BrokenLink, BrokenLinkKind, ReferenceTarget};

/// A `:numref:` as the author wrote it.
#[derive(Debug, Clone, Copy)]
pub(super) struct NumRef<'a> {
    /// The explicit title's format, if one was written.
    pub title: Option<&'a NumberFormat>,
    /// The label as written — or, for the `!` form, the text shown.
    pub target: &'a str,
    /// `false` for the `!` form, which is never looked up.
    pub link: bool,
    pub span: Option<Span>,
}

impl NumRef<'_> {
    /// What Sphinx shows for a reference it could not resolve: the explicit
    /// title as written, else the label.
    fn written_text(&self) -> &str {
        self.title.map_or(self.target, NumberFormat::as_str)
    }
}

/// Renders `inline`, which must be an [`InlineNode::NumberReference`], with
/// what `ctx` holds — the dispatcher's entry point.
pub(super) fn render_number_reference_node(
    html: &mut String,
    inline: &InlineNode,
    ctx: &mut RenderCtx<'_>,
) {
    let InlineNode::NumberReference {
        title,
        target,
        link,
        span,
    } = inline
    else {
        return;
    };
    render_inline_number_reference(
        &mut ctx.links.writer(html),
        NumRef {
            title: title.as_ref(),
            target,
            link: *link,
            span: *span,
        },
        ctx.names,
        ctx.numbering,
        ctx.doc_path,
        ctx.broken_links,
    );
}

/// Renders a `:numref:`.
pub(super) fn render_inline_number_reference(
    html: &mut LinkWriter<'_>,
    reference: NumRef<'_>,
    names: NamesView<'_>,
    numbering: &Numbering<'_>,
    doc_path: &str,
    broken_links: &mut Vec<BrokenLink>,
) {
    if !reference.link {
        write_unlinked(html, reference.target);
        return;
    }
    match resolve(reference, names, numbering) {
        Ok(resolved) => {
            let href = label_href(resolved.label, doc_path);
            html.write_link(
                format_args!(
                    "class=\"reference internal\" href=\"{}\"",
                    html_escape::encode_double_quoted_attribute(&href)
                ),
                format_args!(
                    "<span class=\"std std-numref\">{}</span>",
                    html_escape::encode_text(&resolved.text)
                ),
            );
        }
        Err(kind) => {
            let text = reference.written_text();
            if matches!(
                kind,
                BrokenLinkKind::NumberReference
                    | BrokenLinkKind::AmbiguousTarget { .. }
                    | BrokenLinkKind::Unprefixed { .. }
            ) {
                html.write_broken_link("#", html_escape::encode_text(text));
            } else {
                write_unlinked(html, text);
            }
            broken_links.push(BrokenLink {
                kind,
                target: reference.target.to_string(),
                span: reference.span,
            });
        }
    }
}

/// Where `reference` leads — `None` for the `!` form and whenever
/// [`render_inline_number_reference`] would show it unlinked or broken.
pub(super) fn number_reference_target(
    reference: NumRef<'_>,
    names: NamesView<'_>,
    numbering: &Numbering<'_>,
) -> Option<ReferenceTarget> {
    if !reference.link {
        return None;
    }
    let resolved = resolve(reference, names, numbering).ok()?;
    Some(
        ReferenceTarget::in_document(
            resolved.text,
            resolved.label.doc_path(),
            Some(resolved.label.anchor().to_string()),
        )
        .defined_as(resolved.label.definition()),
    )
}

/// A `:numref:` that resolved, ready to be drawn.
struct Resolved<'a> {
    label: Label<'a>,
    text: String,
}

/// Looks `reference` up, returning the problem to report when it cannot be
/// shown with a number.
fn resolve<'a>(
    reference: NumRef<'_>,
    names: NamesView<'a>,
    numbering: &Numbering<'_>,
) -> Result<Resolved<'a>, BrokenLinkKind> {
    let (label, prefix) = find_numbered(names, reference.target)?;
    let target = (label.numref_target()).ok_or(BrokenLinkKind::NumberReference)?;
    let kind = target.subject.kind();
    if kind != EnumerableKind::Section && !numbering.is_enabled() {
        return Err(BrokenLinkKind::NumberingDisabled);
    }
    let number = match &target.subject {
        NumrefSubject::Element { ordinal, .. } => names
            .index()
            .element_numbers
            .get(&target.doc_path)
            .and_then(|numbers| numbers.get(*ordinal)),
        NumrefSubject::Section(id) => names
            .index()
            .section_numbers
            .get(&target.doc_path)
            .and_then(|numbers| numbers.number_at(Some(id))),
    }
    .ok_or(BrokenLinkKind::UnnumberedReference)?;
    let format = reference
        .title
        .unwrap_or_else(|| numbering.formats().for_kind(kind));
    // What has a number has a title. Where it is missing it shows no text, and
    // the label stands for it — or, of code, it is that of an example, which the
    // index does not hold.
    let written = without_prefix(reference.target, reference.target, prefix);
    let name = label
        .labelled_title()
        .or_else(|| (kind != EnumerableKind::CodeBlock).then_some(written));
    if format.requires_name() && name.is_none() {
        return Err(BrokenLinkKind::UncaptionedReference);
    }
    Ok(Resolved {
        text: format.apply(&join_number(number), name),
        label,
    })
}

/// The label `target` of the site, which no inventory is searched for, and the
/// prefix that led to it. One that a prefix is missing for is told so only if it
/// has a number to show.
fn find_numbered<'a>(
    names: NamesView<'a>,
    target: &str,
) -> Result<(Label<'a>, Option<&'a str>), BrokenLinkKind> {
    let any = InventorySelector::Any;
    let in_step = |Lookup { step, name, prefix }: Lookup<'a, '_>| {
        let found = step.label(&TargetName::new(name));
        (!found.is_missing()).then_some((found, prefix))
    };
    match search(names, target, &any, in_step, || None) {
        Found::InSite((NameLookup::Defined(label), prefix)) => Ok((label, prefix)),
        Found::InSite((NameLookup::Contested(documents), _)) => Err(ambiguous(documents)),
        _ => Err(unless_in_another_namespace(
            names,
            &any,
            BrokenLinkKind::NumberReference,
            |step| full_name_of_label(step, target, |label| label.numref_target().is_some()),
            // No role finds it in a namespace without a name.
            |prefix, found| way_by_role("numref", target, SourceFormat::Rst, Some(prefix?), found),
        )
        .unwrap_or_else(|missed| missed)),
    }
}

/// Writes text a `:numref:` shows without a link.
fn write_unlinked(html: &mut String, text: &str) {
    let _ = write!(
        html,
        "<span class=\"xref std std-numref\">{}</span>",
        html_escape::encode_text(text)
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::LinkState;
    use crate::test_support::{labels_in, names_mut, namespace, unprefixed_types};
    use rinx_ast::{
        AssetUri, Directive, Document, Figure, ImageOptions, InlineNode, Node, SectionId,
    };
    use rinx_index::ProjectIndex;
    use rinx_index::{DocumentNumbers, ElementNumbers, NumrefTarget};

    use crate::config::SiteConfig;

    /// A site whose `guide.rst` holds figure `fig-a` (numbered 2.1), an
    /// unnumbered figure `fig-orphan`, and section `usage` (numbered 2.3).
    fn index() -> ProjectIndex {
        let mut index = ProjectIndex::default();
        let element = |ordinal| NumrefTarget {
            doc_path: "guide.rst".to_string(),
            subject: NumrefSubject::Element {
                ordinal,
                kind: EnumerableKind::Figure,
            },
        };
        names_mut(&mut index)
            .numref_targets
            .insert(TargetName::new("fig-a"), element(0));
        names_mut(&mut index)
            .numref_targets
            .insert(TargetName::new("fig-orphan"), element(1));
        names_mut(&mut index).numref_targets.insert(
            TargetName::new("usage"),
            NumrefTarget {
                doc_path: "guide.rst".to_string(),
                subject: NumrefSubject::Section(SectionId::from_title("Usage")),
            },
        );
        for label in ["fig-a", "fig-orphan", "usage"] {
            names_mut(&mut index)
                .targets
                .insert(TargetName::new(label), "guide.rst".to_string());
        }
        names_mut(&mut index)
            .target_titles
            .insert(TargetName::new("fig-a"), "A caption".to_string());
        names_mut(&mut index)
            .target_titles
            .insert(TargetName::new("usage"), "Usage".to_string());
        let mut numbers = ElementNumbers::default();
        numbers.set(0, vec![2, 1]);
        index
            .element_numbers
            .insert("guide.rst".to_string(), numbers);
        let mut sections = DocumentNumbers::default();
        sections.set_section(&SectionId::from_title("Usage"), vec![2, 3]);
        index
            .section_numbers
            .insert("guide.rst".to_string(), sections);
        index
    }

    fn config(numfig: bool) -> SiteConfig {
        SiteConfig {
            numfig,
            ..SiteConfig::default()
        }
    }

    fn render_with(
        reference: NumRef<'_>,
        config: &SiteConfig,
        index: &ProjectIndex,
    ) -> (String, Vec<BrokenLink>) {
        let doc = Document::new("index.rst".to_string(), Vec::new());
        let numbering = Numbering::new(&doc, index, config);
        let mut html = String::new();
        let mut broken = Vec::new();
        render_inline_number_reference(
            &mut LinkWriter::new(&mut html, LinkState::Outside),
            reference,
            index.names_seen_in("index.rst"),
            &numbering,
            "index.rst",
            &mut broken,
        );
        (html, broken)
    }

    fn render(reference: NumRef<'_>, numfig: bool) -> (String, Vec<BrokenLink>) {
        render_with(reference, &config(numfig), &index())
    }

    fn numref<'a>(title: Option<&'a NumberFormat>, target: &'a str) -> NumRef<'a> {
        NumRef {
            title,
            target,
            link: true,
            span: None,
        }
    }

    fn kinds(broken: &[BrokenLink]) -> Vec<BrokenLinkKind> {
        broken.iter().map(|link| link.kind.clone()).collect()
    }

    #[test]
    fn test_links_a_figure_showing_its_number_in_the_site_format() {
        // Given / When
        let (html, broken) = render(numref(None, "FIG-A"), true);

        // Then — the label is case-insensitive, as a `:ref:`'s is
        assert_eq!(
            html,
            "<a class=\"reference internal\" href=\"guide.html#fig-a\">\
             <span class=\"std std-numref\">Fig. 2.1</span></a>"
        );
        assert!(broken.is_empty());
    }

    #[test]
    fn test_links_a_figure_of_another_namespace_as_a_ref_does() {
        // Given — the page in the namespace `a`, the figures in `b`
        let site = |listed: &[&str]| {
            let mut index = index();
            let names = std::mem::take(names_mut(&mut index));
            index.define_names("guide.rst", &namespace("b"), names);
            index.merge(labels_in(listed, &[("a", "index.rst", "plain")]));
            index.unprefixed_types = unprefixed_types(listed);
            index
        };

        for (listed, target, problem) in [
            (&[][..], "b:fig-a", None),
            (&["std:label"], "fig-a", None),
            (&[], "fig-a", Some("write 'b:fig-a'")),
            (&[], "b:missing", Some("")),
            // A label, but of nothing with a number.
            (&["std:label"], "plain", Some("")),
        ] {
            // When
            let (html, broken) = render_with(numref(None, target), &config(true), &site(listed));

            // Then
            let proposed = broken.first().map(|link| match &link.kind {
                BrokenLinkKind::Unprefixed { listing, .. } => listing.how_to_prefix.as_str(),
                _ => "",
            });
            assert_eq!(proposed, problem, "{target} {listed:?}");
            let is_linked = html.contains("href=\"guide.html#fig-a\"");
            assert_eq!(is_linked, problem.is_none(), "{html}");
        }
    }

    #[test]
    fn test_an_explicit_title_is_the_format() {
        // Given
        let title = NumberFormat::parse("Figure {number} ({name})").expect("valid");

        // When
        let (html, _) = render(numref(Some(&title), "fig-a"), true);

        // Then
        assert!(html.contains(">Figure 2.1 (A caption)<"), "{html}");
    }

    #[test]
    fn test_a_section_is_numbered_even_with_numfig_off() {
        // Given / When
        let (html, broken) = render(numref(None, "usage"), false);

        // Then
        assert!(html.contains(">Section 2.3<"), "{html}");
        assert!(broken.is_empty());
    }

    #[test]
    fn test_a_figure_with_numfig_off_is_reported_and_shown_unlinked() {
        // Given / When
        let (html, broken) = render(numref(None, "fig-a"), false);

        // Then
        assert_eq!(html, "<span class=\"xref std std-numref\">fig-a</span>");
        assert_eq!(kinds(&broken), vec![BrokenLinkKind::NumberingDisabled]);
    }

    #[test]
    fn test_an_unknown_label_is_a_broken_link() {
        // Given
        let title = NumberFormat::parse("Fig. %s").expect("valid");

        // When
        let (html, broken) = render(numref(Some(&title), "missing"), true);

        // Then — shown as the title written, as Sphinx shows it
        assert_eq!(html, "<a href=\"#\" class=\"broken-link\">Fig. %s</a>");
        assert_eq!(kinds(&broken), vec![BrokenLinkKind::NumberReference]);
        assert_eq!(broken[0].target, "missing");
    }

    #[test]
    fn test_an_element_without_a_number_is_reported() {
        // Given / When
        let (html, broken) = render(numref(None, "fig-orphan"), true);

        // Then
        assert_eq!(
            html,
            "<span class=\"xref std std-numref\">fig-orphan</span>"
        );
        assert_eq!(kinds(&broken), vec![BrokenLinkKind::UnnumberedReference]);
    }

    #[test]
    fn test_a_name_field_shows_the_label_as_written_where_a_caption_shows_no_text() {
        // Given
        let mut index = index();
        names_mut(&mut index).target_titles.clear();
        let title = NumberFormat::parse("{number}: {name}").expect("valid");

        for (label, shown) in [("Fig-A", "2.1: Fig-A"), ("Usage", "2.3: Usage")] {
            // When
            let (html, broken) = render_with(numref(Some(&title), label), &config(true), &index);

            // Then
            assert!(html.contains(&format!(">{shown}<")), "{html}");
            assert_eq!(kinds(&broken), []);
        }
    }

    #[test]
    fn test_a_name_field_of_an_example_without_a_known_caption_is_reported() {
        // Given
        let mut index = index();
        names_mut(&mut index)
            .target_titles
            .remove(&TargetName::new("fig-a"));
        let target = names_mut(&mut index)
            .numref_targets
            .get_mut(&TargetName::new("fig-a"));
        target.expect("the figure").subject = NumrefSubject::Element {
            ordinal: 0,
            kind: EnumerableKind::CodeBlock,
        };
        let title = NumberFormat::parse("{name}").expect("valid");

        // When
        let (html, broken) = render_with(numref(Some(&title), "fig-a"), &config(true), &index);

        // Then
        assert_eq!(html, "<span class=\"xref std std-numref\">{name}</span>");
        assert_eq!(kinds(&broken), vec![BrokenLinkKind::UncaptionedReference]);
    }

    #[test]
    fn test_the_bang_form_is_never_looked_up() {
        // Given
        let reference = NumRef {
            title: None,
            target: "Tit <fig-a>",
            link: false,
            span: None,
        };

        // When
        let (html, broken) = render(reference, true);

        // Then
        assert_eq!(
            html,
            "<span class=\"xref std std-numref\">Tit &lt;fig-a&gt;</span>"
        );
        assert!(broken.is_empty());
    }

    #[test]
    fn test_a_caption_number_and_a_numref_agree() {
        // Given a page holding the figure the index numbered
        let mut figure = Figure::new(ImageOptions::new(AssetUri::new("a.png")));
        figure.caption = Some(vec![InlineNode::Text("A caption".to_string())]);
        let doc = Document::new(
            "guide.rst".to_string(),
            vec![Node::directive(Directive::Figure(Box::new(figure)))],
        );
        let index = index();
        let config = config(true);

        // When
        let numbering = Numbering::new(&doc, &index, &config);
        let (html, _) = render(numref(None, "fig-a"), true);

        // Then
        let Node::Directive { directive, .. } = &doc.nodes[0] else {
            unreachable!()
        };
        assert_eq!(numbering.caption_number(directive), Some("Fig. 2.1"));
        assert!(html.contains(">Fig. 2.1<"), "{html}");
    }

    #[test]
    fn test_render_number_reference_node_renders_through_the_page_dispatcher() {
        // Given a page on which a paragraph holds the `:numref:`
        let doc = Document::new(
            "index.rst".to_string(),
            vec![Node::paragraph(vec![InlineNode::NumberReference {
                title: None,
                target: "usage".to_string(),
                link: true,
                span: None,
            }])],
        );

        // When
        let output = crate::render_with_config(&doc, &index(), "index.rst", &config(false));

        // Then
        assert!(
            output.html.contains(">Section 2.3</span></a>"),
            "{}",
            output.html
        );
        assert!(output.broken_links.is_empty());
    }
}
