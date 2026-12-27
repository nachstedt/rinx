---
myst:
  enable_extensions:
    - alert
    - amsmath
    - attrs_block
    - attrs_inline
    - colon_fence
    - deflist
    - dollarmath
    - gfm_autolink
    - html_admonition
    - html_image
    - linkify
    - replacements
    - smartquotes
    - strikethrough
    - substitution
    - tasklist
  dmath_double_inline: true
  enable_checkboxes: true
  substitutions:
    product: "the *Acme* press"
    released: 2026-03-01
    fruits: [apples, pears, quinces]
    press: {width: 60, colour: red}
    warning: |
      ```{warning}
      Unplug {{ product }} first.
      ```
---

(markdown-extensions)=
# Optional syntax

Each kind of syntax on this page is off until you name it in `enable_extensions`, for a library
in its {ref}`rinx_parser.toml <parser-config>`:

```toml
[myst]
enable_extensions = ["dollarmath", "tasklist"]
```

or for one page in its front matter:

```markdown
---
myst:
  enable_extensions: [dollarmath, tasklist]
---
```

What a page sets replaces the list of the library. The names are those of
MyST-Parser:

| To write | Turn on |
| --- | --- |
| Formulas | [`dollarmath`](#dollarmath), [`amsmath`](#amsmath) |
| Directives that look like text | [`colon_fence`](#colon_fence), [`alert`](#alert), [`html_admonition`](#html_admonition) |
| Terms, check boxes, struck text | [`deflist`](#deflist), [`tasklist`](#tasklist), [`strikethrough`](#strikethrough) |
| Names, classes and sizes | [`attrs_inline`](#attrs_inline), [`attrs_block`](#attrs_block), [`html_image`](#html_image) |
| Values used in many places | [`substitution`](#substitution) |
| Links without brackets | [`gfm_autolink`](#gfm_autolink), [`linkify`](#linkify) |
| Signs and quotes | [`replacements`](#replacements), [`smartquotes`](#smartquotes) |

Under the same `[myst]` stand the options that some of them have.

## dollarmath

LaTeX between dollar signs is a formula. A name in parentheses numbers it, so that you can
refer to it:

````{myst-example}
A tree of height $h$ needs a ladder of

$$
l = \sqrt{h^2 + 1}
$$ (ladder)

metres, see {eq}`ladder`. An apple costs \$2.
````

| Option | Default | Effect |
| --- | --- | --- |
| `dmath_allow_labels` | `true` | `$$ (name)` names a formula. |
| `dmath_allow_space` | `true` | `$ x $`, with a space inside, is a formula. |
| `dmath_allow_digits` | `true` | `1$x$2`, with a digit outside, is a formula. |
| `dmath_double_inline` | `false` | `$$x$$` in a sentence is a formula on a line of its own. |

With the defaults, `$5 and $10` holds the formula `5 and`. Set `dmath_allow_space` and
`dmath_allow_digits` to `false` if you write about money. With `dmath_double_inline = true`:

````{myst-example}
The ladder is $$l = \sqrt{h^2 + 1}$$ metres long.
````

## amsmath

A LaTeX environment on lines of its own is a formula. It gets a number, unless its name ends
with `*`:

````{myst-example}
\begin{align*}
a &= b + c \\
d &= e
\end{align*}
````

Nothing can link to its number. Use `dollarmath` for that. Some environments, such as
`alignat`, `flalign` and `eqnarray`, are shown as LaTeX, with a warning.

## colon_fence

A directive can stand between colons, so that an editor shows its content as text. The
outer fence needs more colons than the inner one:

````{myst-example}
::::{note}
Pick on dry days.

:::{tip}
Start at the **top**.
:::
::::
````

A name without braces is a class for your stylesheet: `:::sidebar` puts its content in a
`<div class="sidebar">`. `{eval-rst}` needs backticks.

`colon_fence_exact_match`, `false` by default, says whether a fence ends only at a line with
as many colons as it began with. Otherwise a longer line ends it, too.

## alert

A quote whose first line is `[!NOTE]` is a note, as on GitHub. So are `TIP`, `IMPORTANT`,
`WARNING` and `CAUTION`:

````{myst-example}
> [!WARNING]
> Look out for wasps.
````

## html_admonition

`<div class="admonition">` is an admonition, and Markdown is read in it. Other tools show it
as text:

````{myst-example}
<div class="admonition tip">
<p class="title">Before you pick</p>
Ask the <em>owner</em>, not the **wasps**.
</div>
````

There may be no blank line before the `</div>`. With one, it stays HTML.

## deflist

A line that starts with `:` and a space defines the term above it:

````{myst-example}
Apple
: A fruit with a core.

Pear
: Also a fruit with a core.
: The tree on which it grows.
````

## tasklist

````{myst-example}
- [x] Wash the apples
- [ ] Press them
````

With `enable_checkboxes = true`, as on this page, a reader can click the boxes. The page does
not remember it.

## strikethrough

````{myst-example}
The harvest is on ~~Monday~~ Tuesday.
````

With `strikethrough_single_tilde = true`, one `~` does the same.

(markdown-attributes)=
## attrs_inline

Braces directly behind an image, code or a link say more about it: `#name` gives it a name to
link to, `.class` a class for a stylesheet, and `key=value` sets an option. Brackets do the same
for any text:

````{myst-example}
Press the [red button]{#stop .danger}, see `print("off")`{l=python} and the manual
of [the maker](https://example.org/manual){target=_blank rel=noopener}.

![A red apple](../data/apple.svg){width="20%" align=center}

[What stops it?](#stop)
````

Next to a name and classes, these options exist:

| For | Options |
| --- | --- |
| Code | `language`, also `lexer` or `l`, for the colours |
| An image | `width` and `height`, also `w` and `h`; `align`, also `a`: `left`, `center` or `right`; `title` |
| A link | `title`; `target` and `rel` for one to the web |

- A length is written like `10em` or `80px`, and a width also like `50%`. A value with other
  characters than letters, digits, `_`, `-` and `:` needs quotation marks.
- With the class `external`, a link leads to its address as written, even if a page of the
  project has that name.
- `attrs_image`, the older extension for images alone, works too.

(markdown-attrs-block)=
## attrs_block

A line of its own in such braces is about the block below it:

`````{myst-example}
{#emergency .important}
Press the red button and leave the hall.

{style=lower-alpha start=3}
1. third step
2. fourth step

{lineno-start=10 emphasize-lines="2"}
```python
stop()
call("fire brigade")
```

{attribution="Anna, *gardener*"}
> Pick before the wasps do.

{.glossary}
early apple
: An apple that is ripe in July.

In an [emergency](#emergency), run. No {term}`early apple` keeps until winter.
`````

Names and classes are for paragraphs, headings, lists, quotes, tables, code and fences of
colons without a directive. These options exist:

| For | Options |
| --- | --- |
| Code | `lineno-start`, the number of the first line, and `emphasize-lines` |
| A numbered list | `start`, and `style`: `decimal`, `lower-alpha`, `upper-alpha`, `lower-roman` or `upper-roman` |
| A quote | `attribution`, who said it |

Under the class `glossary`, the list of definitions that [`deflist`](#deflist) reads is a
[glossary](../links/glossary.rst), as `{glossary}` makes one.

As in MyST-Parser, a class in braces stays as written, while `:class:` of a directive and the
class of `<img>` or `<div class="admonition">` turn `Foo_Bar` into `foo-bar`.

A directive has its own options, such as `:name:` and `:class:`. In `{table}` and `{figure}`,
a name above the table or the caption is that of the whole. An attribute that has no effect is
reported.

## html_image

`<img>` is an image like `![]()`: the build checks it and copies the file. `alt`,
`title`, `width`, `height`, `align`, `class`, and `name` or `id` count:

````{myst-example}
<img src="../data/apple.svg" alt="A red apple" width="60px">
````

(markdown-substitutions)=
## substitution

`{{ name }}` stands for a value that you write once, in the `rinx_parser.toml` or in the front
matter of a page:

~~~toml
[myst.substitutions]
product = "the *Acme* press"
released = 2026-03-01
fruits = ["apples", "pears", "quinces"]
press = { width = 60, colour = "red" }
warning = """
```{warning}
Unplug {{ product }} first.
```
"""
~~~

A value is read as Markdown where it is used, and may use others:

````{myst-example}
{{ warning }}

We ship {{ product }} since {{ released.strftime("%B %Y") }}. It is {{ press.width }} cm
wide and takes {{ fruits | join(", ") }}.
````

- A value with whole blocks, such as `warning`, stands alone on its line. In a sentence, a
  value holds words with their markup, or a single directive.
- Between the braces stands an expression of Jinja, with filters, but no statement (`{% … %}`).
- `env.docname` is the name of the page, and `env.metadata[env.docname]` holds the fields of
  its front matter.
- Nothing is replaced in code, in formulas and behind a backslash.
- The values of a page are added to those of the library.
- `sub_delimiters = ["|", "|"]` writes `|| name ||` instead. The default is `["{", "}"]`.

What cannot be replaced is reported and shown as you wrote it: a name without a value, a
mistake in the expression, or a value that uses itself.

## gfm_autolink

An address is a link without angle brackets, as on GitHub:

````{myst-example}
Ask anna@example.org, or look at www.example.org and https://example.org/apples.
````

It starts with `www.`, `http://`, `https://`, `mailto:` or `xmpp:`, or is a mail address.

## linkify

The same for more addresses: also `ftp:`, `//example.org` and those without anything in
front:

````{myst-example}
Everything is on example.org/apples.
````

A known ending is needed, such as `.org`, or any of two letters. That includes some names of
files: `README.md` in the text becomes a link to the web, so write it as code. To turn off
links like `example.org`, set `linkify_fuzzy_links = false`.

## replacements

````{myst-example}
(c) 2026 Acme (tm), all presses (r). Weight: 20 kg +- 1, and so on....
````

## smartquotes

Quotes are curly where one opens and another closes:

````{myst-example}
"Pick", said Anna, "the 'red' ones".
````

You rarely need this. rinx sets quotes and dashes in all pages by itself, unless
`smartquotes = false` stands above `[myst]`. See {ref}`typography`.

## Turning syntax off

`disable_syntax` does the opposite: it lists syntax that is read as text, for example
`["code"]` for text that is indented by four spaces. {ref}`parser-config` has the names.

## Differences from Sphinx

- `fieldlist` and `section_ref` do not exist, and fail the build.
- `substitution` has most of the filters of Jinja, but not all. `tojson`, `urlencode`,
  `center`, `wordwrap` and `xmlattr` are missing, and `truncate` takes its options by name.
- A substitution that puts a directive into a sentence ends the paragraph there. In a
  heading or in emphasis it is refused.
- `strikethrough` gives no warning. Sphinx warns that only HTML shows it.
- `amsmath` shows the number of a formula, one for the whole environment.
- `:::` may stand above text that starts with `---`. Sphinx takes this for front matter and
  leaves it out.
