(features-markdown)=
# Markdown

You can write your pages in Markdown instead of reStructuredText. rinx reads
[MyST](https://myst-parser.readthedocs.io/), the Markdown that Sphinx reads with the
extension MyST-Parser. It is ordinary Markdown with additions, so that directives, roles
and links between pages work as you know them.

````{myst-example}
```{tip}
Water the trees **before** noon. See [](text.md) for *more*.
```
````

These pages are written in Markdown themselves:

```{toctree}
:maxdepth: 1

text
directives
links
extensions
other_text
from_sphinx
```

## Adding a Markdown page

A document whose name ends in `.md` is read as Markdown. List it in the `srcs` of a
library like any other:

```python
rinx_library(
    name = "orchard",
    srcs = [
        "index.rst",
        "apples.md",
    ],
)
```

There is nothing to install and no extension to turn on.

{ref}`VS Code <vscode-markdown>` and {ref}`other editors <editors-markdown>` show problems,
complete names and, in VS Code, preview the page while you write.

## Together with reStructuredText

Pages of both formats can stand in the same library, and link to each other. In a
`toctree` and in `` {doc}`apples` ``, leave out the end of the name, as always.

- `apples.rst` and `apples.md` cannot stand beside each other in one folder, because both
  would become `apples.html`.
- Everything that a library or a site offers is there for both formats: entities,
  diagrams, templates, tests of examples, the index and the search.
- `rst_prolog` and `rst_epilog` are only for reStructuredText.
- A page can include [text in the other format](other_text.md).

## What you have to turn on

As in Sphinx, some syntax is off until you ask for it:

- [Links to headings](links.md#links-to-headings), such as `[](#my-heading)`
- [Optional syntax](extensions.md): formulas between dollar signs, directives between
  colons, definition lists, check boxes, substitutions and more

Turn it on for a library in a file, for example `rinx_parser.toml`:

```toml
[myst]
heading_anchors = 3
enable_extensions = ["dollarmath", "colon_fence"]
```

Name the file in the library:

```python
rinx_library(
    name = "orchard",
    srcs = glob(["*.md"]),
    parse_config = "rinx_parser.toml",
)
```

A single page can turn it on for itself, in its [front matter](text.md#front-matter):

```markdown
---
myst:
  enable_extensions: [dollarmath]
---
```

{ref}`parser-config` lists all settings.

## Differences from Sphinx

- Nothing disappears. What rinx does not know or cannot read is reported, and the page
  shows what you wrote. Sphinx often leaves it out.
- Footnotes are missing. So are lists of fields within a page (`fieldlist`), and links to
  sections by their number (`section_ref`).
- A file that a page links to must be listed in `downloads`.
- A link with a name that several things have leads to none of them, and the build names
  them all. Sphinx takes the first.
- Quotes and dashes become typographic ones without an extension, as in
  reStructuredText. {ref}`typography` says how to turn that off.

Each page has its own list of smaller differences. {ref}`compatibility-myst` has them all
in one place.
