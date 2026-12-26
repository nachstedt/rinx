(markdown-text)=
# Text and blocks

The basics are those of [CommonMark](https://commonmark.org/), which most tools for
Markdown agree on.

## Words

````{myst-example}
A *ripe* apple is **sweet**, and ***very ripe*** ones are soft. Run `press --help` first.

A backslash makes a sign an ordinary one: \*not emphasized\*.
````

Lines that follow each other are one paragraph. A backslash at the end of a line starts a
new line, and so do two spaces:

````{myst-example}
Roses are red,\
apples are, too.
````

## Headings

The number of `#` is the level. A page starts with one `#`, its title:

```markdown
# Orchard

## Trees

### Pruning
```

A title may also have a line of `=` below it, and a heading of the second level a line of
`-`. Do not leave out a level on the way down: this is reported.

In a quote, a list or a directive, a heading starts no section of the page.

## Lists

````{myst-example}
- Apples
- Pears
  - Conference
  - Williams

1. Pick
2. Wash
3. Press
````

What belongs to an item is indented as far as its text. The first number counts, so a list
can start at 3. For check boxes, see [](extensions.md#tasklist), and for terms with
their definitions [](extensions.md#deflist).

## Quotes and lines

````{myst-example}
> An apple a day keeps the doctor away.
>
> > But only if you aim well.

---

Another subject.
````

## Code

A block of code stands between lines of three backticks. The word behind them is the
language:

`````{myst-example}
```python
def press(apples):
    return juice(apples)
```
`````

Use more backticks when the code has three of its own, or use `~~~`. For a caption, line
numbers and emphasized lines, write the directive
{doc}`code-block <../code/code_blocks>`:

`````{myst-example}
```{code-block} python
:caption: press.py
:emphasize-lines: 2

def press(apples):
    return juice(apples)
```
`````

Text that is indented by four spaces is code, too.

## Tables

The colons in the second line align a column:

````{myst-example}
| Fruit  | Colour | Weeks |
| ------ | :----: | ----: |
| Apple  |  red   |    20 |
| Pear   | green  |     8 |
````

A cell holds one line of text. Behind a backslash, a `|` is a sign of the text. For more,
use one of the directives {doc}`list-table <../tables/list_table>` and
{doc}`csv-table <../tables/csv_table>`. {doc}`table <../tables/table_directive>` gives a
table a caption.

## Images

The text in brackets says what the image shows. The path starts at the folder of the page:

````{myst-example}
![A red apple](../data/apple.svg "A title")
````

For a size, use the directive {doc}`image <../media/images>` or
[attributes](extensions.md#attrs_inline).

**Bazel setup:** list the file in the `images` of the library.

(markdown-figures)=
### Figures

`{figure-md}` puts a caption below an image. Its content is the image, a blank line and
one paragraph:

`````{myst-example}
```{figure-md} ripe-apple
:width: 200px

![A red apple](../data/apple.svg)

An apple that is *ripe*
```

{numref}`ripe-apple` shows a ripe one.
`````

`ripe-apple` is a name to [link to](links.md#markdown-targets), and may be left out. `:width:`, `:class:`
and `:align:` are about the figure. For the size of the image, write
[attributes](extensions.md#attrs_inline) or an `<img>`, which is an image here also without
the extension `html_image`. The directive {doc}`figure <../media/figures>` has more options,
and can hold more text below the caption.

## HTML

HTML goes into the page as you write it. rinx does not look into it, so it does not check
a link or copy an image there:

````{myst-example}
Press <kbd>Ctrl</kbd>+<kbd>C</kbd>.

<details>
<summary>The secret</summary>
Add a <em>quince</em>.
</details>
````

(markdown-comments)=
## Comments

A line that starts with `%` is not shown. A line of three `+`, which divides a page into
blocks for other tools, is not shown either:

````{myst-example}
Pick on dry days.

% Ask Anna whether this is true.

+++

Store in the dark.
````

`% noqa: code` {ref}`suppresses a warning <noqa-example>` of the block below it:

`````{myst-example}
% noqa: directive.unknown
```{secret-recipe}
Quinces.
```
`````

(front-matter)=
## Front matter

A page may start with fields between two lines `---`, written in YAML:

```markdown
---
orphan: true
author: Anna
myst:
  enable_extensions: [tasklist]
---

# Orchard
```

They are what a list of fields at the start of a reStructuredText page is: `orphan`,
`no-search`, and any others for a template. Below `myst` are settings of this page, by the
names in {ref}`parser-config`.

## Differences from Sphinx

- The title of an image is shown. Sphinx leaves it out.
- `{figure-md}` also takes its name from `:name:`, and reports text behind the image.
- The path of an image is taken as written, also with spaces: `![](<my apple.png>)`.
- A row with more cells than the table has columns is reported.
- Front matter that is no valid YAML is reported and shown on the page.
- `html_meta` in the front matter is not supported.
- An HTML comment suppresses no warning.
