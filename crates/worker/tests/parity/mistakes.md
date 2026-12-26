--- # a note beside the dashes
title: Mistakes
myst:
  enable_extensions: [substitution, amsmath, dollarmath, html_image, alert, colon_fence, colon_fences, deflist, tasklist, strikethrough]
  strikethrough_single_tilde: 1
  title_to_header: "ä"
  substitutions: {own: "ä {{ own }} [](nonesuch.md)", 1: a}
  heading_slug_func: gitlab
own: &own [*own]
abstract: |
  An abstract with ä before {nonesuch}`a role`
---

# Mistakes in Markdown

### A level left out

Text with ä and 😀 before {ref}`a role` and [a link](page.md), then
[one nobody may follow](javascript:alert(1)).

* A list item with [a footnote][^1] in it

  > and a quote in it, with	a tab before {py:func}`f`

A value {{ nonesuch }} and one that uses itself, {{ own }}.

{{ own | nonesuch }}

Money, $5 and $10, and an equation $\nonesuch{ä}$ on
two lines $\frac{1
}$ {eq}`nonesuch`.

$$
a = b

\begin{nonesuch}
$$ (twice)

$$ c $$ (twice)

> \begin{align}
> \nonesuch \label{twice}
> \end{align}

| One | Two |
| --- | --- |
| a   | b   | c |
| {pep}`x` | {nonesuch}``b `\| c`` |

- % noqa: nonesuch, interpreted.unknown-role

  A silenced {nonesuch}`role`, and {numref}`a <title
  without a number>`

```{note}
:no-such-option: 1

A role {ref}`in a box`, and

> ~~~~{list-table} A *title* with {doc}`one`
> ---
> header-rows: ä
> widths: 1 2 # not a comment
> ---
> * - a
>   - b
> * - ```{no-such-directive} c
>     ```
> ~~~~
```

- ```{image} a.png
  ---
  width: [
  class
  ---
  ```

```{eval-rst}
A table	with a tab, :nonesuch:`a` and

* .. image:: a.png
     :nonesuch: 1

.. include:: fragments/broken.rst
```

```{include} fragments/broken.rst
```

```{code-block} python
:caption: Some {nonesuch}`code`
:lineno-start: x

a
```

(label)=

- [x](file:///etc/passwd)

[^1]: Its text.

[twice]: https://example.org/a
[twice]: https://example.org/b

![]()

> [!WARNING]
> An ä in an alert with {nonesuch}`a role`
>
> ::::ä of a fence
> With	a tab before {ref}`in a fence of colons`
>
> :::{note}
> :nonesuch: 1
>
> A role {doc}`nonesuch`
> :::
> ::::

:::{eval-rst}
:nonesuch:`b`
:::

A term with ä and {nonesuch}`a role`
: A definition with [a link](nonesuch.md), ~~struck {ref}`as ä and this`~~ and

  ```{nonesuch}
  ```
: - [ ] a task with	a tab before {doc}`nonesuch`
  - [x] {nonesuch}`a role`
