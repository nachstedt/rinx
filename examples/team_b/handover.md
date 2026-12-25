---
title: Handing over a shift
# How this page is read. The rest of the library is not touched.
myst:
  title_to_header: true         # The title above is the first heading.
  number_code_blocks: [bash]    # The lines of these have numbers.
  disable_syntax: [html_block]  # A line may start with <b> and be text.
  enable_extensions:            # What is not Markdown everywhere.
    - alert
    - colon_fence
    - deflist
    - strikethrough
    - tasklist
  strikethrough_single_tilde: true  # ~One~ will do, too.
  enable_checkboxes: true           # The boxes can be clicked.
---

This page sets options of its own, under `myst:` in its front matter. A library
sets them for all of its pages in a `rinx_parser.toml`.

```bash
check mail
check build
```

> [!IMPORTANT]
> Hand over in person. A quote that starts like this is a callout, as on GitHub.

:::{tip}
A directive may stand between colons, and an editor still shows its content as
text.
:::

::::{admonition} What to say
:::{note}
One around others has more colons than they have.
:::
::::

:::shift-notes
Without braces, the word names a class of the box around this text.
:::

Before you leave:

- [x] Read the log.
- [ ] Say what is open, in this order:

  1. [ ] what fails
  2. [ ] what may fail
- Take your cup with you.

The words of the log:

open
: Nobody looks at it yet.

taken
: Somebody does, whose name stands beside it.
: ~~Somebody will.~~ That is ~taken~ *open*.
