(markdown-from-sphinx)=
# Coming from Sphinx

The pages of a project with MyST-Parser stay as they are. In the directory with your
`conf.py`, run:

```bash
rinx init --from-sphinx .
```

It writes the {ref}`build files <init-from-sphinx>`: a library with your `.md` and `.rst`
documents and all files that they read, show or link to, and a `rinx_parser.toml` with
what `conf.py` says about Markdown. It names what `conf.py` says about Markdown that
it cannot carry over, with the line. This page explains what it writes, and what is left for you.

## Settings

The names are the same, without `myst_` in front, and they stand under `[myst]`:

| In `conf.py` | In rinx |
| --- | --- |
| `extensions = ["myst_parser"]` | Nothing. rinx reads `.md` files by itself. Without it in `extensions`, `rinx init` leaves `.md` files out. |
| `source_suffix` | Nothing. The end of the name decides: `.rst` or `.md`. Rename files that end otherwise, such as `.txt`. |
| `myst_enable_extensions = ["deflist"]` | `enable_extensions = ["deflist"]` |
| `myst_heading_anchors = 3` | `heading_anchors = 3` |
| `myst_substitutions = {"a": "b"}` | `[myst.substitutions]`, with a line `a = "b"`. A tuple or a set becomes a list, which shows other brackets when a page uses it as a whole. |
| `myst_url_schemes = {"wiki": "…"}` | `[myst.url_schemes]`, with a line `wiki = "…"` |
| `myst_heading_slug_func` | `"github"`, `"gitlab"` or `"docutils"`. A Python function cannot be named. |
| `myst_sub_delimiters = ("\|", "\|")` | `sub_delimiters = ["\|", "\|"]` |

This `conf.py`:

```python
extensions = ["myst_parser", "sphinx.ext.intersphinx"]
myst_enable_extensions = ["colon_fence", "dollarmath", "substitution"]
myst_heading_anchors = 3
myst_dmath_double_inline = True
myst_substitutions = {"product": "the *Acme* press"}
```

becomes this `rinx_parser.toml`, which the library names in `parse_config`:

```toml
[myst]
enable_extensions = ["colon_fence", "dollarmath", "substitution"]
heading_anchors = 3
dmath_double_inline = true

[myst.substitutions]
product = "the *Acme* press"
```

The settings below `myst` in the front matter of a page need no change.

## Settings that rinx does not have

`rinx init` leaves them out and says so, unless they have MyST-Parser's default. In a `rinx_parser.toml`, they fail the build with
the reason, so that you do not miss them:

| In `conf.py` | Why not, or what instead |
| --- | --- |
| `myst_commonmark_only`, `myst_gfm_only` | A page could use nothing of rinx without directives and roles. |
| `myst_ref_domains` | Not needed: a link that could mean several things is reported with the roles that tell them apart. |
| `myst_html_meta` | rinx writes no `<meta>` elements of your own. |
| `myst_footnote_sort`, `myst_footnote_transition` | rinx has no footnotes yet. |
| `myst_words_per_minute` | rinx counts no words. |
| `myst_update_mathjax`, `myst_mathjax_classes` | Formulas become MathML, which needs no MathJax. |
| `suppress_warnings = ["myst.…"]`, `myst_suppress_warnings` | Write a comment `% noqa: code` above the block, see [](text.md#comments). |
| `myst_highlight_code_blocks`, `myst_inventories` | Only for MyST-Parser without Sphinx. For links into other sites, see {ref}`intersphinx`. |

The extensions `fieldlist` and `section_ref` are refused as well.

## Links into other sites

In Sphinx, a link such as `[](#dict)` finds every type of target in an inventory, pages too, whatever
`intersphinx_disabled_reftypes` has: that setting is for roles alone. In rinx, one
list in `rinx.toml` is for links and roles, see {ref}`unprefixed-types`:

```toml
unprefixed_types = ["c", "cpp", "js", "py", "rst", "std"]
```

`rinx init` writes this line when `conf.py` has an `intersphinx_mapping`, so that no link breaks.
If you disabled types, it reports that roles now find them as well. Take out what
no link needs, and add the domains that other extensions define.

## What to check first

1. Remove the footnotes. rinx shows them as you wrote them, and reports each.
2. Look for lists of fields, such as `:param x:`. rinx shows them as text.
3. When a page names a new file later, add it to the library: one it links to in
   `downloads`, one it shows in `images`, and one it includes in `parse_data`.
4. Build. What is different is reported with the file and the line. {ref}`diagnostics`
   explains every code.
5. Set `strict_links = True` on the site when no warning about a link is left.

With MyST-NB (`myst_nb`), rinx reads your `.md` pages as MyST Markdown. It runs no code
cells and reads no notebooks (`.ipynb`).

{ref}`compatibility-myst` lists everything that is different.
