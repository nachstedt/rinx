//! The parts of an address, which a template of `url_schemes` puts together
//! again.

/// The parts of an address, split as `urlparse` of Python does.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct AddressParts<'a> {
    uri: &'a str,
    scheme: String,
    netloc: &'a str,
    path: &'a str,
    params: &'a str,
    query: &'a str,
    fragment: &'a str,
}

impl<'a> AddressParts<'a> {
    /// The parts of `uri`, which has a scheme.
    ///
    /// Python refuses brackets around the host that do not match, with which
    /// MyST-Parser stops. They stay part of the `netloc` here.
    pub(super) fn of(uri: &'a str) -> Self {
        let (scheme, rest) = uri.split_once(':').unwrap_or(("", uri));
        let scheme = scheme.to_ascii_lowercase();
        let (netloc, rest) = rest.strip_prefix("//").map_or(("", rest), |rest| {
            rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()))
        });
        let (rest, fragment) = rest.split_once('#').unwrap_or((rest, ""));
        let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (path, params) = if WITH_PARAMS.contains(&scheme.as_str()) {
            split_params(rest)
        } else {
            (rest, "")
        };
        Self {
            uri,
            scheme,
            netloc,
            path,
            params,
            query,
            fragment,
        }
    }

    /// The part a template calls `name`.
    fn named(&self, name: &str) -> Option<&str> {
        Some(match name {
            "uri" => self.uri,
            "scheme" => &self.scheme,
            "netloc" => self.netloc,
            "path" => self.path,
            "params" => self.params,
            "query" => self.query,
            "fragment" => self.fragment,
            _ => return None,
        })
    }

    /// What `template` gives, piece by piece: `{{ name }}` stands for a part,
    /// and braces around anything else for themselves.
    pub(super) fn fill<'s>(&'s self, template: &'s str) -> impl Iterator<Item = &'s str> {
        let mut rest = template;
        std::iter::from_fn(move || {
            if rest.is_empty() {
                return None;
            }
            if let Some((name, behind)) = placeholder(rest)
                && let Some(part) = self.named(name)
            {
                rest = behind;
                return Some(part);
            }
            // The first character may be a brace that opens nothing.
            let first = rest.chars().next().map_or(0, char::len_utf8);
            let end = rest[first..]
                .find("{{")
                .map_or(rest.len(), |found| first + found);
            let (piece, behind) = rest.split_at(end);
            rest = behind;
            Some(piece)
        })
    }
}

/// The schemes whose paths have parameters, by `urllib.parse.uses_params`.
const WITH_PARAMS: [&str; 15] = [
    "", "ftp", "hdl", "prospero", "http", "imap", "https", "shttp", "rtsp", "rtspu", "sip", "sips",
    "mms", "sftp", "tel",
];

/// The path in `path` and its parameters, which a `;` in its last segment
/// starts.
fn split_params(path: &str) -> (&str, &str) {
    let segment = path.rfind('/').unwrap_or(0);
    path[segment..].find(';').map_or((path, ""), |found| {
        let at = segment + found;
        (&path[..at], &path[at + 1..])
    })
}

/// The name between the braces that `text` starts with, and what is behind
/// them.
fn placeholder(text: &str) -> Option<(&str, &str)> {
    let inner = text.strip_prefix("{{")?.trim_start();
    let end = inner.find(|character: char| !character.is_ascii_lowercase())?;
    let (name, behind) = inner.split_at(end);
    Some((name, behind.trim_start().strip_prefix("}}")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_of_splits_an_address_as_python_does() {
        // Given — what `urlparse` gives: netloc, path, params, query, fragment
        let cases = [
            (
                "https://a.org:1/b/c;d?e=f#g?h",
                ["a.org:1", "/b/c", "d", "e=f", "g?h"],
            ),
            ("https://a.org?b/c", ["a.org", "", "", "b/c", ""]),
            ("https:a;b/c", ["", "a;b/c", "", "", ""]),
            ("wiki:a;b#c", ["", "a;b", "", "", "c"]),
            ("wiki:a/b:c?d", ["", "a/b:c", "", "d", ""]),
            ("tel:1;ext=2", ["", "1", "ext=2", "", ""]),
            ("wiki:", ["", "", "", "", ""]),
        ];

        for (uri, expected) in cases {
            // When
            let parts = AddressParts::of(uri);

            // Then
            let AddressParts {
                netloc,
                path,
                params,
                query,
                fragment,
                ..
            } = parts;
            assert_eq!([netloc, path, params, query, fragment], expected, "{uri}");
        }
        assert_eq!(AddressParts::of("Ab:c").scheme, "ab");
    }

    #[test]
    fn test_split_params_looks_at_the_last_segment() {
        assert_eq!(split_params("/a;b/c;d;e"), ("/a;b/c", "d;e"));
        assert_eq!(split_params("a"), ("a", ""));
    }

    #[test]
    fn test_fill_replaces_the_parts_it_knows() {
        // Given
        let parts = AddressParts::of("x:a/b?c#{{path}}");
        let cases = [
            ("{{path}}", "a/b"),
            ("é{{ scheme }}:{{\tquery}}!", "éx:c!"),
            ("{{params}}{{netloc}}", ""),
            // What is filled in is no template.
            ("{{fragment}}", "{{path}}"),
            ("{{uri}}", "x:a/b?c#{{path}}"),
            ("{{ nope }} {{path }", "{{ nope }} {{path }"),
            ("{{{path}}}", "{a/b}"),
            ("{{ {{path}}", "{{ a/b"),
            ("", ""),
        ];

        // When / Then
        for (template, expected) in cases {
            assert_eq!(
                parts.fill(template).collect::<String>(),
                expected,
                "{template}"
            );
        }
    }

    #[test]
    fn test_placeholder_needs_both_pairs_of_braces() {
        assert_eq!(placeholder("{{ a }}b"), Some(("a", "b")));
        for text in ["{a}}", "{{a}", "{{a b}}", "{{", "a"] {
            assert_eq!(placeholder(text), None, "{text}");
        }
    }
}
