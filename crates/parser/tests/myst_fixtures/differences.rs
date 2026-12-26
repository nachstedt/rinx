//! What of `MyST-Parser`'s cases rinx reads otherwise, each with the reason.

/// The cases of `docutil_syntax_elements.md` that differ, and why.
pub(crate) const DIFFERENT: &[(&str, &str)] = &[
    ("Image empty:", "reported, since no page can show it"),
    ("Footnotes [APPLY TRANSFORMS]:", "#708"),
    ("Footnotes nested blocks [APPLY TRANSFORMS]:", "#708"),
    (
        "Footnotes non-numeric manual label sorted with numeric label [APPLY TRANSFORMS]:",
        "#708",
    ),
    (
        "Front Matter Biblio:",
        "a field has its text as written, whose markup only an abstract or a \
         dedication on the page has",
    ),
    (
        "Front Matter Bad Yaml:",
        "shown as written, so that nothing is lost",
    ),
    ("Front Matter HTML Meta", "rinx writes no `<meta>` elements"),
];

/// Those of `sphinx_syntax_elements.md`, besides [`DIFFERENT`].
pub(crate) const DIFFERENT_IN_SPHINX: &[(&str, &str)] = &[
    ("Link Definition in directive:", LINK_OF_INDEX),
    ("Link Definition in nested directives:", LINK_OF_INDEX),
    ("Full Test:", LINK_OF_INDEX),
];

const LINK_OF_INDEX: &str = "where it leads is looked up when all pages are known";

const SHOWN: &str = "what cannot be replaced is shown as written, so that nothing is lost";

/// Those of `docutil_syntax_extensions.txt`.
pub(crate) const DIFFERENT_EXTENSIONS: &[(&str, &str)] = &[
    (
        "[alert-code-fence] --myst-enable-extensions=alert",
        "docutils alone colours code in the nodes, Sphinx on the page as rinx does",
    ),
    ("[fieldlist] --myst-enable-extensions=fieldlist", "#709"),
];

/// Those of `myst-config.txt`.
pub(crate) const DIFFERENT_SETTINGS: &[(&str, &str)] = &[
    (
        "[heading_anchors] --myst-heading-anchors=1",
        "docutils alone takes the only heading out of the page, as its title",
    ),
    (
        "[title-to-header] --myst-title-to-header=\"yes\"",
        "the same, but for a node docutils has around the fields of a page",
    ),
    (
        "[substitutions] --myst-enable-extensions=substitution --myst-substitutions='{\"a\": \"b\", \"c\": \"d\", \"e\": \"{{f}}\", \"f\": \"{{e}}\"}'",
        SHOWN,
    ),
    (
        "[substitutions_non_identifier_key] --myst-enable-extensions=substitution --myst-substitutions='{\"foo-bar\": \"Foobar\", \"c-1\": \"{{c-2}}\", \"c-2\": \"{{c-1}}\"}'",
        SHOWN,
    ),
    ("[inv_link]", LINK_OF_INDEX),
    ("[inv_link_error]", LINK_OF_INDEX),
    (
        "[table_wrapped_caption_colon_fence] --myst-enable-extensions=colon_fence",
        "joined by a line break, as in reStructuredText, not a space",
    ),
    (
        "[table_wrapped_caption_after_options] --myst-enable-extensions=colon_fence",
        "as the one before",
    ),
    (
        "[table_wrapped_caption_options_after] --myst-enable-extensions=colon_fence",
        "refused too, with another node",
    ),
    (
        "[attrs_image] --myst-enable-extensions=attrs_image",
        "it is what the documentation says to be superseded, not each page",
    ),
    (
        "[url_schemes_list] --myst-url-schemes=ab",
        "`http:c` then names a path, which the index looks for and reports",
    ),
    (
        "[fence_as_directive] --myst-fence-as-directive=unknown,admonition --myst-enable-extensions=attrs_block",
        "the unknown directive is shown as written, and the admonition is the same",
    ),
];

/// The settings of the cases of `myst-config.txt` that rinx refuses.
pub(crate) const REFUSED_SETTINGS: [&str; 4] = [
    "gfm_only",
    "heading_slug_func",
    "html_meta",
    "suppress_warnings",
];

/// Those of `docutil_directives.md`.
pub(crate) const DIFFERENT_DOCUTILS_DIRECTIVES: &[(&str, &str)] = &[
    (
        "[class] (`docutils.parsers.rst.directives.misc.Class`):",
        "a class of Python, as in Sphinx, whose default domain has the name",
    ),
    (
        "[role] (`docutils.parsers.rst.directives.misc.Role`) + raw (`docutils.parsers.rst.roles.raw_role`):",
        "no role may be made of `raw`",
    ),
];

/// Those of `sphinx_directives.md`.
pub(crate) const DIFFERENT_SPHINX_DIRECTIVES: &[(&str, &str)] = &[
    (
        "table wrapped caption:",
        "joined by a line break, as in reStructuredText, not a space",
    ),
    (
        "table caption, then a separate paragraph (not a wrapped caption):",
        "reported by a diagnostic, not a node",
    ),
    (
        "cmdoption (`sphinx.domains.std.Cmdoption`):",
        "a description has other nodes",
    ),
];

/// The directives of these files rinx does not have in either format.
pub(crate) const UNKNOWN: &[&str] = &[
    "acks",
    "centered",
    "codeauthor",
    "compound",
    "container",
    "default-domain",
    "epigraph",
    "footer",
    "header",
    "highlights",
    "hlist",
    "line-block",
    "moduleauthor",
    "object",
    "only",
    "parsed-literal",
    "pull-quote",
    "raw",
    "restructuredtext-test-directive",
    "rst:directive",
    "sectionauthor",
    "sidebar",
    "sourcecode",
    "tabularcolumns",
    "target-notes",
    "title",
    "topic",
];
