//! What names a domain object for the site's full-text search
//! (`docs/decisions/053-search.md` §4).

use rinx_index::ProjectIndex;

/// The attributes, each after a space, that make the object whose `<dt>`
/// carries an `id` a search result of its own under `qualified_name`, and
/// that put the full name into the text, where the page only writes
/// `join(path)`. Empty for a site without a search.
pub(super) fn search_attributes(qualified_name: &str, index: &ProjectIndex) -> String {
    if !index.search {
        return String::new();
    }
    let name = html_escape::encode_double_quoted_attribute(qualified_name);
    format!(" data-pagefind-title=\"{name}\" data-pagefind-index-attrs=\"data-pagefind-title\"")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::{
        DescriptionFlag, DescriptionFlags, Directive, Document, DomainObjectBody, Node,
        NonEmptyVector,
    };

    fn index(search: bool) -> ProjectIndex {
        ProjectIndex {
            search,
            ..ProjectIndex::default()
        }
    }

    fn render(object: DomainObjectBody, search: bool) -> String {
        let document = Document::new(
            "api.rst".to_string(),
            vec![Node::directive(Directive::DomainObject { object })],
        );
        crate::render(&document, &index(search), "api.rst").html
    }

    fn functions(signatures: &[&str], no_index: bool) -> DomainObjectBody {
        DomainObjectBody::CFunction {
            flags: DescriptionFlags::of(no_index.then_some(DescriptionFlag::NoIndex)),
            signatures: NonEmptyVector::try_from(
                signatures
                    .iter()
                    .map(|&text| text.into())
                    .collect::<Vec<_>>(),
            )
            .expect("a signature"),
            body: vec![],
        }
    }

    #[test]
    fn test_search_attributes_escapes_the_name() {
        // Given
        let name = "operator\"<&";

        // When
        let attributes = search_attributes(name, &index(true));

        // Then
        assert_eq!(
            attributes,
            " data-pagefind-title=\"operator&quot;&lt;&amp;\" \
             data-pagefind-index-attrs=\"data-pagefind-title\""
        );
    }

    #[test]
    fn test_an_object_names_itself_only_on_a_site_with_a_search() {
        // Given
        let object = || functions(&["int add(int a)"], false);

        // When
        let with = render(object(), true);
        let without = render(object(), false);

        // Then
        assert!(
            with.contains(
                "<dt id=\"c:function:add\" data-pagefind-title=\"add\" \
                 data-pagefind-index-attrs=\"data-pagefind-title\">"
            ),
            "{with}"
        );
        assert!(without.contains("<dt id=\"c:function:add\">"), "{without}");
    }

    #[test]
    fn test_only_a_signature_with_an_id_names_the_object() {
        // Given
        let twice = functions(&["int add(int a)", "int add(int a, int b)"], false);
        let unlinked = functions(&["int add(int a)"], true);

        // When
        let twice = render(twice, true);
        let unlinked = render(unlinked, true);

        // Then
        assert_eq!(twice.matches("data-pagefind-title=").count(), 1, "{twice}");
        assert!(!unlinked.contains("data-pagefind"), "{unlinked}");
    }

    #[test]
    fn test_a_line_of_options_is_named_by_the_first() {
        // Given
        let object = DomainObjectBody::StdCmdoption {
            flags: DescriptionFlags::default(),
            signatures: NonEmptyVector::single("-c, --compress".into()),
            body: vec![],
        };

        // When
        let html = render(object, true);

        // Then
        assert_eq!(html.matches("data-pagefind-title=").count(), 1, "{html}");
        assert!(html.contains("data-pagefind-title=\"-c\""), "{html}");
    }
}
