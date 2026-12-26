---
myst:
  enable_extensions: [deflist]
---

(markdown-includes)=
# Includes and reStructuredText

## Text from another file

`{include}` puts the text of another file in its place. In a Markdown page, the file is read
as Markdown:

`````{myst-example}
```{include} ../shared/storing.md
```
`````

`:start-after:`, `:end-before:`, `:start-line:`, `:end-line:`, `:literal:` and `:code:` choose a
part or show it as code. {doc}`../structure/includes` explains them.

**Bazel setup:** list the file in `parse_data`, and not in `srcs`, or it becomes a
page as well.

### A file from another folder

The headings of the file count as if they were written in the page, and its paths start
at the folder of the page. Three options change this, for a file that was written for another
place, such as a `README.md`:

~~~markdown
```{include} ../README.md
:heading-offset: 1
:relative-images:
:relative-docs: ..
```
~~~

`:heading-offset:`
: Moves the headings down by this many levels.

`:relative-images:`
: The paths of images start at the folder of the file.

`:relative-docs:`
: So do the paths of links that start with the text you give, such as `..` or `./`.

The front matter of the file is left out.

### A file in reStructuredText

`:parser: rst` says that the file is in the other format:

`````{myst-example}
```{include} ../shared/picking_rules.rst
:parser: rst
```
`````

In a reStructuredText page, write
{ref}`:parser: myst <includes>` for a file in Markdown.

## reStructuredText in a Markdown page

`{eval-rst}` reads its content as reStructuredText. Use it for what Markdown cannot
write, or for a piece that you do not want to convert:

`````{myst-example}
```{eval-rst}
.. |fruit| replace:: *Quince*

.. py:function:: press(fruit, times=1)

   Makes juice of a |fruit| or another fruit.
```
`````

Names, roles and substitutions that are defined there are known in the rest of the page:
`` {py:func}`press` `` leads to the function above. A `|fruit|` can be used in this block
and in later ones, but not in Markdown.

## Differences from Sphinx

- `:parser: rst` works. Sphinx accepts it and reads Markdown all the same.
- A substitution can be used in the block that defines it.
- With `:relative-images:` and `:relative-docs:`, the paths are also right in a file
  that the included file includes.
- Settings below `myst` in the front matter of an included file are reported, since they
  have no effect.
