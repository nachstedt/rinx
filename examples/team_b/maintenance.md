# Planned maintenance

This page is written in **Markdown**. The other pages of this site are written in
*reStructuredText*, and all of them share one navigation and one search.

```{toctree}
:caption: More about it
:maxdepth: 1

checks/index.md
```

## When

We look after the machines on the first Monday of a month:

| Machine | From  | To    |
| ------- | :---: | :---: |
| `mail`  | 08:00 | 08:30 |
| `build` | 09:00 | 11:00 |

```{warning}
Mail sent in that time arrives *late*.
```

## What you do

1. Save your work.
2. Wait for this answer:

   ```python
   assert is_running("build")
   ```

3. If it does not come, [tell us](https://github.com/nachstedt/rinx/issues).

A role is a name in braces before a text in backquotes. This one leads to another
page: {doc}`/examples/index`. It works *in {doc}`the emphasis </examples/index>`*
too, which reStructuredText does not allow, and in a table:

| What | How it is written |
| ---- | ----------------- |
| {sub}`low` and {sup}`high` | {code}`{sub}` |
| {math}`T = \frac{n}{2}` | {code}`{math}` |
| {pep}`8` | {code}`{pep}` |

(links)=
## Links

A link leads to a page, a heading, a label or a file. Without a text it shows the
title of what it leads to:

- To a page: [the start page](../index.rst), or [](../index.rst). The path may
  start at the root of the workspace: [](/examples/team_a/index.rst).
- To a heading of a page: [](#what-you-do) on this one, and
  [](maintenance_minutes.md#minutes-of-the-last-maintenance) on another.
- To a label, of this page or any other: [](#links), and [](#overview) of this team.
  One of another team has the name of that in front: [](#team_a:overview).
- To anything with a name of its own: [](maintenance_minutes).
- To a file the library declares: [the list of machines](machines.csv "As CSV"),
  or <path:machines.csv>.
- With the kind of target written out: <project:#links>,
  <project:maintenance_minutes.md>.
- By a name for the address, which stands below: [the issues][issues].

[issues]: https://github.com/nachstedt/rinx/issues

% A comment. The next one silences a warning about the paragraph below it.

% noqa: link.broken-ref

The minutes of the last time are {ref}`not written yet <maintenance-minutes>`,
those of the time before {doc}`are <maintenance_minutes>`.

````{dropdown} What we do meanwhile
:color: info

The boxes and the table below are directives. Their names and options are those
of reStructuredText, and their content is Markdown:

```{list-table}
---
header-rows: 1
widths: 30 70
---
* - Step
  - Command
* - Stop the queue
  - `queue stop`
* - Update, *then* restart
  - `apt upgrade`
```
````

```{eval-rst}
.. note::

   This box is written in **reStructuredText**, on the same page.
```

> It is never the network.

## Text from other files

A page can include a file. The paths in this one start at the folder it is in,
which the two options say:

```{include} snippets/machines.md
:relative-images:
:relative-docs: ..
```

The next one is written in reStructuredText, so it needs `:parser:`. The heading
of the last is moved two levels down, below that of this section.

```{include} snippets/when_slow.rst
:parser: rst
```

```{include} snippets/contact.md
:heading-offset: 2
```
