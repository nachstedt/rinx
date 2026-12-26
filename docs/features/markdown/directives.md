---
myst:
  fence_as_directive: [tip]
---

(markdown-directives)=
# Directives and roles

Every directive and role that rinx has works in Markdown, with the same options, except
`default-role`, which has no effect. Only the way to write them is another. Most examples on
the pages about the [features](../index.rst) show both. This table turns reStructuredText
into Markdown:

```{list-table}
:header-rows: 1
:widths: 50 50

* - reStructuredText
  - Markdown
* - ~~~rst
    .. tip::

       Water the *trees*.
    ~~~
  - ~~~markdown
    ```{tip}
    Water the *trees*.
    ```
    ~~~
* - ~~~rst
    .. figure:: apple.svg
       :width: 80

       An apple
    ~~~
  - ~~~markdown
    ```{figure} apple.svg
    :width: 80

    An apple
    ```
    ~~~
* - ~~~rst
    :ref:`trees`
    ~~~
  - ~~~markdown
    {ref}`trees`
    ~~~
* - ~~~rst
    :ref:`the trees <trees>`
    ~~~
  - ~~~markdown
    {ref}`the trees <trees>`
    ~~~
* - ~~~rst
    :py:func:`press.start`
    ~~~
  - ~~~markdown
    {py:func}`press.start`
    ~~~
* - ~~~rst
    .. _trees:
    ~~~
  - ~~~markdown
    (trees)=
    ~~~
* - ~~~rst
    .. A comment
    ~~~
  - ~~~markdown
    % A comment
    ~~~
* - ~~~rst
    .. |fruit| replace:: apple

    An |fruit|.
    ~~~
  - [Substitutions](extensions.md#substitution), or `{eval-rst}`
* - ~~~rst
    ``code``
    ~~~
  - ~~~markdown
    `code`
    ~~~
* - ~~~rst
    `apples <https://example.org>`_
    ~~~
  - ~~~markdown
    [apples](https://example.org)
    ~~~
```

## Directives

A directive is a block of code whose language is a name in braces. What follows the name is
the argument, and what stands between the fences is the content:

`````{myst-example}
```{admonition} Before you *pick*
Look out for wasps.
```
`````

Options stand directly below the first line, each between colons:

`````{myst-example}
```{image} ../data/apple.svg
:width: 60
:alt: A red apple
```
`````

Many options read better as YAML between two lines `---`:

`````{myst-example}
```{list-table} When to pick
---
header-rows: 1
widths: 30 70
---
* - Fruit
  - Month
* - Apple
  - September
```
`````

Text that starts with a colon, but is no option, needs a blank line above it.

### A directive in a directive

The fence around it needs more backticks than the one within:

``````{myst-example}
````{note}
Pick on dry days.

```{warning}
Never on Sundays.
```
````
``````

Fences of `~~~` work as well. With the extension
[`colon_fence`](extensions.md#colon_fence), a directive can stand between colons.

### Without braces

Other tools that show Markdown do not know what `{uml}` means. With
`fence_as_directive = ["uml"]` under `[myst]`, a fence with `uml` behind it is read like
one with `{uml}`:

`````{myst-example}
```tip
Water the trees **before** noon.
```
`````

This page sets `fence_as_directive: [tip]` in its front matter.

## Roles

The name stands in braces, directly in front of the text in backquotes:

````{myst-example}
Stop {program}`press` first. A tree of height {math}`h` needs a ladder, see
{doc}`the math page <../media/math>`.
````

A role goes on in the next line, if the text does. In the text, a backslash is a sign like
any other, so {math}`\sqrt{h}` needs no second one.

## Examples and their results

`{myst-example}` shows Markdown as it is written, and as what it renders to. All examples of
these pages are made with it. It has the options of
{doc}`rst-example <../code/rst_example>`, and either one works in pages of both formats.
{ref}`markup-example <markup-example>` shows an example in both formats at once.

## Differences from Sphinx

- An unknown directive or role is shown as you wrote it.
- In the options, a `#` starts a comment and is reported, because it is easily taken for a
  part of the value. Put the value in quotation marks to keep it.
- An option that is on when it is there, such as `:hidden:`, stays on with the value
  `false`. This is reported.
- The names of options may be in any case.
- Lists of fields, such as `:param x:` in the description of a function, are shown as
  text. The same goes for reStructuredText.
- `>>>` starts an example that is run as a test only in `{doctest}`, as in Sphinx.
