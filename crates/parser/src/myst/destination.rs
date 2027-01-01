//! What the destination of a link means, as far as its text says.

use rinx_ast::{FragmentedPath, InventoryFilter, LinkAddress, MarkdownTarget, ModulePath};
use rinx_markdown::{normalize_link, normalize_link_text, unescape_all};

use crate::parser_config::AddressConversion;

/// Where the destination of a link leads.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Destination<'c> {
    /// To an address, whatever the project has.
    Address(LinkAddress),
    /// To what a project makes of its address.
    Converted(&'c AddressConversion),
    /// To something that the index has to find.
    Project(MarkdownTarget),
}

impl Destination<'_> {
    /// The address `destination`. One that no link may lead to names a path,
    /// which nothing has: it is reported as such, and linked nowhere.
    pub(super) fn address(destination: &str) -> Self {
        LinkAddress::new(&normalize_link(destination)).map_or_else(
            || Self::Project(MarkdownTarget::Path(FragmentedPath::new(destination))),
            Self::Address,
        )
    }
}

/// What `destination`, which has none of the schemes of an address, names in
/// this project or in an inventory, or `None` for an address after all, by
/// MyST-Parser's order (`render_link`).
///
/// `is_autolink` is whether it stands for itself, mostly in angle brackets, where an unknown
/// scheme makes it an address, `<tel:123>`, unless it is a path in a module.
pub(super) fn project_target(destination: &str, is_autolink: bool) -> Option<MarkdownTarget> {
    let destination = readable(destination);
    if let Some(name) = destination.strip_prefix('#') {
        return Some(MarkdownTarget::Name(name.to_string()));
    }
    let target = match destination.split_once(':') {
        Some(("inv", filter)) => {
            let (parts, name) = filter.split_once('#').unwrap_or((filter, ""));
            MarkdownTarget::Inventory(InventoryFilter::new(parts, name))
        }
        Some(("path", path)) => MarkdownTarget::File(path.to_string()),
        Some(("project", path)) => path.strip_prefix('#').map_or_else(
            || MarkdownTarget::Document(FragmentedPath::new(path)),
            |name| MarkdownTarget::Name(name.to_string()),
        ),
        // Not an address, though MyST-Parser would take it for one.
        _ if is_autolink && ModulePath::parse(&destination).is_none() => return None,
        _ => MarkdownTarget::Path(FragmentedPath::new(&destination)),
    };
    Some(target)
}

/// What the destination `written` in a link or a link definition, in angle
/// brackets or not, names in the project, for a library without `url_schemes` of
/// its own.
#[must_use]
pub fn written_link_target(written: &str) -> Option<MarkdownTarget> {
    let angled = written
        .strip_prefix('<')
        .and_then(|it| it.strip_suffix('>'));
    project_target(&unescape_all(angled.unwrap_or(written)), false)
}

/// `destination` with its percent-encoding undone, as the names of pages and
/// labels are written — but not where that would make it one no link may lead
/// to, `java%73cript:`.
fn readable(destination: &str) -> String {
    let normalized = normalize_link(destination);
    let readable = normalize_link_text(&normalized);
    if LinkAddress::new(&readable).is_some() {
        readable
    } else {
        normalized
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_written_destination_is_read_without_brackets_escapes_and_encoding() {
        // Given
        let name = |name: &str| Some(MarkdownTarget::Name(name.to_string()));

        // When / Then
        assert_eq!(written_link_target("#a%20b"), name("a b"));
        assert_eq!(written_link_target("<project:#a b>"), name("a b"));
        assert_eq!(written_link_target("#a\\_b&amp;c"), name("a_b&c"));
        assert_eq!(
            written_link_target("b.md#c"),
            Some(MarkdownTarget::Path(FragmentedPath::new("b.md#c")))
        );
    }

    #[test]
    fn test_project_target_tells_what_a_destination_names() {
        // Given
        let name = |name: &str| Some(MarkdownTarget::Name(name.to_string()));
        let document = |path| Some(MarkdownTarget::Document(FragmentedPath::new(path)));
        let path = |path| Some(MarkdownTarget::Path(FragmentedPath::new(path)));
        let file = |path: &str| Some(MarkdownTarget::File(path.to_string()));
        let listing =
            |parts, name| Some(MarkdownTarget::Inventory(InventoryFilter::new(parts, name)));
        let cases = [
            ("#https://e.org", name("https://e.org")),
            ("#", name("")),
            ("#a%20b#c", name("a b#c")),
            ("#ü", name("ü")),
            ("project:#a", name("a")),
            ("project:a.md", document("a.md")),
            ("project:a.md#b", document("a.md#b")),
            ("path:a%20b.txt#c", file("a b.txt#c")),
            ("inv:#a", listing("", "a")),
            ("inv:key:py:function#a.*", listing("key:py:function", "a.*")),
            ("inv:key", listing("key", "")),
            ("a.md#b", path("a.md#b")),
            ("", path("")),
            ("HTTPS://e.org", path("HTTPS://e.org")),
            ("tel:123", path("tel:123")),
        ];

        // When / Then
        for (destination, target) in cases {
            assert_eq!(project_target(destination, false), target, "{destination}");
        }
    }

    #[test]
    fn test_project_target_takes_an_unknown_scheme_in_an_autolink_for_an_address() {
        // Given
        let cases = [
            ("tel:123", false),
            ("inv:#a", true),
            ("project:#a", true),
            ("extdocs:/a.md", true),
            ("file:/a.md", false),
        ];

        // When / Then
        for (destination, is_target) in cases {
            let target = project_target(destination, true);
            assert_eq!(target.is_some(), is_target, "{destination}");
        }
    }

    #[test]
    fn test_readable_keeps_an_encoding_that_hides_a_script() {
        // Given
        let cases = [
            ("a%20b", "a b"),
            ("a b", "a b"),
            ("%C3%BC", "ü"),
            ("java%73cript:x", "java%73cript:x"),
        ];

        // When / Then
        for (destination, expected) in cases {
            assert_eq!(readable(destination), expected);
        }
    }
}
