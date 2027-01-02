//! What the destination of a link being typed names.

use std::fmt::Write as _;
use std::ops::Range;

use rinx_ast::{FragmentedPath, InventoryFilter, MarkdownTarget, ModulePath};

/// How a link writes its destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkForm {
    /// `[text](destination)`, or `[label]: destination`.
    Written,
    /// `<destination>`, which needs a scheme.
    Autolink,
}

/// The destination of a link being typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestinationContext {
    pub form: LinkForm,
    /// What is typed of it, up to the cursor.
    pub typed: String,
    /// The characters written of it, as 0-based character indices on the line.
    pub written: Range<usize>,
    /// Whether it stands in angle brackets, where it may hold a space.
    pub angled: bool,
}

/// What a destination names, as far as it is typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// Something of the project or an inventory: a target of its kind, and how
    /// many characters before the name choose the kind.
    Named { kind: MarkdownTarget, before: usize },
    /// Nothing yet but a part of a scheme.
    Scheme,
}

/// The schemes that lead into the project or an inventory, and what each is for.
pub(super) const SCHEMES: [(&str, &str); 3] = [
    ("project:", "A document, heading or label of this project."),
    ("path:", "A file to download."),
    (
        "inv:",
        "A name of another namespace or of another site's inventory.",
    ),
];

impl DestinationContext {
    /// What it names, or `None` for an address.
    #[must_use]
    pub fn destination(&self) -> Option<Destination> {
        let named = |kind, before: &str| {
            Some(Destination::Named {
                kind,
                before: before.len(),
            })
        };
        let path = || FragmentedPath::new("");
        let typed = self.typed.as_str();
        let name = || MarkdownTarget::Name(String::new());
        if typed.starts_with("project:#") {
            return named(name(), "project:#");
        }
        for (scheme, _) in SCHEMES {
            if typed.starts_with(scheme) {
                let kind = match scheme {
                    "project:" => MarkdownTarget::Document(path()),
                    "path:" => MarkdownTarget::File(String::new()),
                    _ => MarkdownTarget::Inventory(InventoryFilter::new("", "")),
                };
                return named(kind, scheme);
            }
        }
        // `extdocs:/a.md`, which names a page or a file as a path without one does.
        if ModulePath::parse(typed).is_some() {
            return named(MarkdownTarget::Path(path()), "");
        }
        match self.form {
            LinkForm::Autolink => typed
                .chars()
                .all(|c| c.is_ascii_alphabetic())
                .then_some(Destination::Scheme),
            LinkForm::Written if typed.starts_with('#') => named(name(), "#"),
            LinkForm::Written if typed.contains(':') || typed.starts_with("//") => None,
            LinkForm::Written => named(MarkdownTarget::Path(path()), ""),
        }
    }
}

/// `name` as a destination writes it: with a percent-encoded character where the
/// character itself would end it or be read as an encoding.
#[must_use]
pub fn written_destination(name: &str, angled: bool) -> String {
    let is_plain = |c: char| match c {
        '%' | '\\' | '<' | '>' => false,
        ' ' | '(' | ')' => angled,
        c => !c.is_control(),
    };
    let mut written = String::with_capacity(name.len());
    for c in name.chars() {
        if is_plain(c) {
            written.push(c);
        } else {
            let mut bytes = [0; 4];
            for byte in c.encode_utf8(&mut bytes).bytes() {
                // Writing to a string cannot fail.
                let _ = write!(written, "%{byte:02X}");
            }
        }
    }
    written
}

/// Whether a link reads the `name` that [`written_destination`] wrote behind its
/// `#` as that name. `%25` stays encoded and `&amp;` is decoded, so there are
/// labels that no link of Markdown leads to, in Sphinx either.
#[must_use]
pub fn is_readable_name(name: &str, angled: bool) -> bool {
    let written = format!("#{}", written_destination(name, angled));
    rinx_parser::written_link_target(&written) == Some(MarkdownTarget::Name(name.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(typed: &str, form: LinkForm) -> DestinationContext {
        DestinationContext {
            form,
            typed: typed.to_string(),
            written: 0..0,
            angled: false,
        }
    }

    #[test]
    fn test_a_destination_names_what_its_scheme_says() {
        // Given
        let cases = [
            ("", LinkForm::Written, Some(("", 0))),
            ("a.md#b", LinkForm::Written, Some(("", 0))),
            ("#a", LinkForm::Written, Some(("#", 1))),
            ("project:#a", LinkForm::Autolink, Some(("#", 9))),
            ("project:a", LinkForm::Autolink, Some(("", 8))),
            ("path:a", LinkForm::Written, Some(("", 5))),
            ("extdocs:/a", LinkForm::Written, Some(("", 0))),
            ("extdocs:/a", LinkForm::Autolink, Some(("", 0))),
            ("https://a", LinkForm::Written, None),
            ("inv:a", LinkForm::Autolink, Some(("inv:#", 4))),
            ("https://a", LinkForm::Written, None),
            ("//a", LinkForm::Written, None),
            ("a b", LinkForm::Autolink, None),
        ];

        for (typed, form, expected) in cases {
            // When
            let found = context(typed, form).destination();

            // Then
            let found = found.map(|found| match found {
                Destination::Named { kind, before } => (kind.to_string(), before),
                Destination::Scheme => ("scheme".to_string(), 0),
            });
            let expected = expected.map(|(kind, before)| (kind.to_string(), before));
            assert_eq!(found, expected, "{typed:?}");
        }
        assert_eq!(
            context("pro", LinkForm::Autolink).destination(),
            Some(Destination::Scheme)
        );
    }

    #[test]
    fn test_written_destination_encodes_what_would_end_it() {
        // When / Then
        assert_eq!(written_destination("a b(1)é.md", false), "a%20b%281%29é.md");
        assert_eq!(written_destination("a b(1)<%", true), "a b(1)%3C%25");
    }

    #[test]
    fn test_is_readable_name_tells_what_no_link_can_lead_to() {
        for angled in [false, true] {
            // When / Then
            for name in [
                "a",
                "a b",
                "a (b)",
                "a:b",
                "a&b",
                "é",
                "a/b?c",
                "a#b",
                "\u{1f600}",
            ] {
                assert!(is_readable_name(name, angled), "{name}");
            }
            for name in ["50%", "50% off", "a&amp;b", "%41", "&copy;"] {
                assert!(!is_readable_name(name, angled), "{name}");
            }
        }
    }
}
