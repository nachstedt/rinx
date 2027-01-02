//! How the headings, images and links of a Markdown file fit the page that
//! includes it: what `:heading-offset:`, `:relative-images:` and
//! `:relative-docs:` of its `{include}` say.
//!
//! The three exist in MyST-Parser alone, and only for a file that Markdown
//! includes as Markdown. An image or a link is otherwise resolved from the
//! page, wherever it is written.

use std::path::{Component, Path};

use rinx_ast::{FragmentedPath, MarkdownTarget, ModulePath};

/// What applies to the Markdown being read. That of a document changes
/// nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct MarkdownInclusion<'a> {
    /// What is added to the number of `#` of each heading.
    pub(crate) heading_offset: u8,
    /// The directory the path of an image starts from, as the page names it.
    pub(crate) images: Option<&'a str>,
    /// The links whose path starts elsewhere than at the page.
    pub(crate) docs: Option<RelativeDocs<'a>>,
}

/// The links of an included file that `:relative-docs:` is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RelativeDocs<'a> {
    /// What their destinations start with.
    pub(crate) prefix: &'a str,
    /// The directory they start from, as the page names it.
    pub(crate) directory: &'a str,
}

impl MarkdownInclusion<'_> {
    /// The path of an image written as `path`, as the page names it.
    pub(crate) fn image_path(&self, path: String) -> String {
        match self.images {
            Some(directory) => path_from(directory, &path),
            None => path,
        }
    }

    /// What a link reaches that was written to `target`.
    pub(crate) fn link_target(&self, target: MarkdownTarget) -> MarkdownTarget {
        let moved = |path: FragmentedPath| FragmentedPath {
            path: self.link_path(path.path),
            fragment: path.fragment,
        };
        match target {
            MarkdownTarget::Document(path) => MarkdownTarget::Document(moved(path)),
            MarkdownTarget::Path(path) => MarkdownTarget::Path(moved(path)),
            MarkdownTarget::File(path) => MarkdownTarget::File(self.link_path(path)),
            other @ (MarkdownTarget::Name(_) | MarkdownTarget::Inventory(_)) => other,
        }
    }

    /// The path of a link written as `path`, as the page names it.
    fn link_path(&self, path: String) -> String {
        match self.docs {
            Some(docs) if !path.is_empty() && path.starts_with(docs.prefix) => {
                path_from(docs.directory, &path)
            }
            _ => path,
        }
    }

    /// How many bytes a path gets longer at most.
    pub(crate) fn added_length(&self) -> usize {
        let docs = self.docs.map_or(0, |docs| docs.directory.len());
        self.images.map_or(0, str::len).max(docs)
    }
}

/// `path`, which starts from `directory`, as named from where `directory` is
/// named from. One from the source root or that of a module stays as it is.
///
/// MyST-Parser makes even that one relative when `:relative-docs:` is `/`,
/// which then names no file.
fn path_from(directory: &str, path: &str) -> String {
    if path.starts_with('/') || ModulePath::parse(path).is_some() {
        return path.to_string();
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in directory.split('/').chain(path.split('/')) {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

/// The directory of the file `to`, as the file `from` names it: empty when
/// both are in one. Both are paths a loader gave.
pub(crate) fn relative_directory(from: &str, to: &str) -> String {
    let (from, to) = (directories_of(from), directories_of(to));
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let up = from[shared..].iter().map(|_| "..");
    let down = to[shared..].iter().map(String::as_str);
    up.chain(down).collect::<Vec<_>>().join("/")
}

/// The names of the directories `file` is in, the outermost first.
fn directories_of(file: &str) -> Vec<String> {
    let directory = Path::new(file).parent();
    directory
        .into_iter()
        .flat_map(Path::components)
        .filter(|component| !matches!(component, Component::CurDir))
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_relative_directory_names_the_way_from_one_file_to_another() {
        // Given
        let cases = [
            ("index.md", "part.md", ""),
            ("index.md", "sub/part.md", "sub"),
            ("a/b/page.md", "a/c/part.md", "../c"),
            ("a/page.md", "part.md", ".."),
            ("/home/x/a/page.md", "/home/x/b/part.md", "../b"),
            ("./page.md", "sub/part.md", "sub"),
        ];

        for (from, to, expected) in cases {
            // When / Then
            assert_eq!(relative_directory(from, to), expected, "{from} to {to}");
        }
    }

    #[test]
    fn test_directories_of_leaves_out_the_file() {
        // Given / When / Then
        assert_eq!(directories_of("./a/b/c.md"), ["a", "b"]);
        assert!(directories_of("c.md").is_empty());
        assert!(directories_of("").is_empty());
    }

    #[test]
    fn test_path_from_joins_and_cleans_a_path() {
        // Given
        let cases = [
            ("sub", "pear.png", "sub/pear.png"),
            ("sub", "./pear.png", "sub/pear.png"),
            ("sub", "../pear.png", "pear.png"),
            ("sub", "../../pear.png", "../pear.png"),
            ("../shared", "../a/pear.png", "../a/pear.png"),
            ("", "pear.png", "pear.png"),
            ("sub", "..", "."),
            ("sub", "/pear.png", "/pear.png"),
            ("sub", "extdocs:/pear.png", "extdocs:/pear.png"),
        ];

        for (directory, path, expected) in cases {
            // When / Then
            assert_eq!(path_from(directory, path), expected, "{path}");
        }
    }

    #[test]
    fn test_an_image_moves_only_when_its_file_says_so() {
        // Given
        let moving = MarkdownInclusion {
            images: Some("sub"),
            ..MarkdownInclusion::default()
        };

        // When
        let moved = moving.image_path("pear.png".to_string());
        let kept = MarkdownInclusion::default().image_path("./pear.png".to_string());

        // Then
        assert_eq!(
            (moved.as_str(), kept.as_str()),
            ("sub/pear.png", "./pear.png")
        );
    }

    #[test]
    fn test_a_link_moves_only_when_its_path_has_the_prefix() {
        // Given
        let inclusion = MarkdownInclusion {
            docs: Some(RelativeDocs {
                prefix: "..",
                directory: "sub",
            }),
            ..MarkdownInclusion::default()
        };
        let path = |written| MarkdownTarget::Path(FragmentedPath::new(written));
        let document = |written| MarkdownTarget::Document(FragmentedPath::new(written));
        let file = |written: &str| MarkdownTarget::File(written.to_string());
        let cases = [
            (path("../page.md#part"), path("page.md#part")),
            (path("page.md"), path("page.md")),
            (document("../page.md"), document("page.md")),
            (file("../prices.csv"), file("prices.csv")),
            (
                MarkdownTarget::Name("..".to_string()),
                MarkdownTarget::Name("..".to_string()),
            ),
        ];

        for (written, expected) in cases {
            // When / Then
            assert_eq!(inclusion.link_target(written), expected);
        }
    }

    #[test]
    fn test_link_path_leaves_an_empty_path_alone() {
        // Given a prefix that all paths have
        let inclusion = MarkdownInclusion {
            docs: Some(RelativeDocs {
                prefix: "",
                directory: "sub",
            }),
            ..MarkdownInclusion::default()
        };

        // When / Then
        assert_eq!(inclusion.link_path(String::new()), "");
        assert_eq!(inclusion.link_path("a.md".to_string()), "sub/a.md");
    }

    #[test]
    fn test_added_length_is_that_of_the_longer_directory() {
        // Given
        let inclusion = MarkdownInclusion {
            images: Some("sub"),
            docs: Some(RelativeDocs {
                prefix: ".",
                directory: "a/sub",
            }),
            ..MarkdownInclusion::default()
        };

        // When / Then
        assert_eq!(inclusion.added_length(), 5);
        assert_eq!(MarkdownInclusion::default().added_length(), 0);
    }
}
