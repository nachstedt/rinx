# Planned maintenance

This page is written in **Markdown**. The other pages of this site are written in
*reStructuredText*, and all of them share one navigation and one search.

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
