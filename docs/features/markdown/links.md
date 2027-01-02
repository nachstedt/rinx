---
myst:
  url_schemes:
    http: null
    https: null
    mailto: null
    wiki: "https://en.wikipedia.org/wiki/{{path}}"
    issue:
      url: "https://github.com/nachstedt/rinx/issues/{{path}}"
      title: "Issue {{path}}"
      classes: [issue]
---

(markdown-links)=
# Links and targets

## Web links

````{myst-example}
Read about [growing apples](https://en.wikipedia.org/wiki/Apple "In Wikipedia"), or write to
<anna@example.org>.
````

To keep addresses out of the text, give them a name:

````{myst-example}
[Quinces][] are related to [pears][Pear].

[quinces]: https://en.wikipedia.org/wiki/Quince
[pear]: https://en.wikipedia.org/wiki/Pear
````

The names belong to the page. Upper and lower case make no difference.

## Links to pages

Write the path of the file, seen from the folder of the page. Without a text, the link shows
the title:

````{myst-example}
See [](text.md), the [entry page](index.md) or [](../links/hyperlinks.rst).
````

The page may be in either format, and in any library of the site. A path that starts with
`/` is seen from the root of the workspace. In a site with the
{ref}`documentation of another module <external-modules>`, `[](extdocs:/guide.md)` names a page
of the module `extdocs`. An address of the web has two slashes there, so the two are never
mixed up. For an address with one, such as `<tel:/12>`, list its scheme
among [your own](#markdown-url-schemes).

## Links to headings

A heading has a *slug*, which is its text in lower case, with a `-` for each space. A link
names it behind a `#`:

````{myst-example}
[](#web-links) are above, and [comments](text.md#comments) are on another page.
````

**You have to turn this on** with `heading_anchors` under `[myst]`. It says down to
which level headings get a slug:

```toml
[myst]
heading_anchors = 3
```

If two headings have the same text, the second slug ends with `-1`. Other settings are
`heading_slug_func`, how a slug is made, and `heading_anchors_html_ids`. See
{ref}`parser-config`.

(markdown-targets)=
## Targets

A name in parentheses, with an equals sign behind it, is a target. It names what follows it,
from all pages of the site:

````{myst-example}
(the-oldest-tree)=
```{note}
Our oldest tree is 120 years old.
```

Do you know [the oldest tree](#the-oldest-tree)?
````

Such a link finds any name that reStructuredText can link to, also those from `.rst`
pages: labels, `:name:` options, {doc}`entities <../../entities/writing>`, Python and C
objects, terms and command line options. Without a text it shows the title, or the id of an
entity that has none:

````{myst-example}
See [](#hyperlinks), or the same as a role: {ref}`hyperlinks`.
````

All {doc}`roles that link <../links/references>` work, too.

## Links to files

````{myst-example}
Download [the list of fruits](../data/fruits.csv), or <path:../data/fruits.csv>.
````

**Bazel setup:** list the file in the `downloads` of the library.

## Links into other sites

`inv:` looks a name up in the inventory of
{doc}`another documentation <../links/intersphinx/index>`. Between the colons stand the name
of the inventory, the domain and the type, and behind the `#` is the name. A `*` stands for
any text, and what you leave out may be anything:

````{myst-example}
Python has a [dictionary](inv:python:py:class#dict), <inv:python#str.join> and
[](inv:#tut-f*).
````

## The kind of a link

rinx finds out what a link leads to. To say it yourself, put it in front:

````{myst-example}
- A page or a name of the project: <project:text.md>, <project:#hyperlinks>
- A file: [fruits](path:../data/fruits.csv)
````

(markdown-url-schemes)=
## Addresses of your own

With `url_schemes`, a short address stands for a long one. In the `rinx_parser.toml`:

```toml
[myst.url_schemes]
http = {}
https = {}
mailto = {}
wiki = "https://en.wikipedia.org/wiki/{{path}}"

[myst.url_schemes.issue]
url = "https://github.com/nachstedt/rinx/issues/{{path}}"
title = "Issue {{path}}"
classes = ["issue"]
```

````{myst-example}
An [apple](wiki:Apple) a day solves <issue:12>.
````

- The table replaces the schemes that rinx knows by itself (`http`, `https`, `mailto` and
  `ftp`), so list those you use. With `{}`, an address stays as it is.
- `title` is what a link shows that has no text of its own.
- `classes` are for a stylesheet.
- A template can hold `{{uri}}`, which is the whole address, and its parts
  `{{scheme}}`, `{{netloc}}`, `{{path}}`, `{{params}}`, `{{query}}` and `{{fragment}}`.
- A list such as `["https", "mailto"]` only says which schemes there are.

No link leads to `javascript:`, `vbscript:`, `data:` or `file:`, whatever you set.
A link to one of them is reported and shown as written. Images in `data:`, such as
`data:image/png;`, are allowed.

## Links in a new tab

`links_external_new_tab = true` under `[myst]` opens all links to the web in a tab of
their own. For a single one, use [attributes](extensions.md#attrs_inline).

## Differences from Sphinx

- A name of several things leads to none of them, and is reported with the names that tell
  them apart. Sphinx takes the first. The same goes for `inv:`.
- A page or name that is missing is reported, and the text of the link stays.
- A heading is also found by its id on the page, and in a `.rst` page as well. Sphinx reports
  this.
- `[](<#web links>)`, the text of a heading in lower case, finds no heading. Use the slug.
- A file must be listed in `downloads`.
- A link to an equation shows the text you give it. Sphinx shows the number instead.
