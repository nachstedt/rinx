---
myst:
  enable_extensions: [attrs_inline]
---

# Safety signs

Braces directly behind some markup say more about it: a name to link to, classes for
a stylesheet, and options.

## In a sentence

The [red button]{#red-button .danger} stops every machine. Any text may have a name
and classes, also [one with *markup* in it]{.note .wide}, and code a language:
`stop(machine=3)`{language=python}, `halt 3`{.command #halt}.

A link may be more than its address:

- [The regulations](https://example.org/rules){.official title="In force since May"
  target=_blank rel="noopener"} open in a tab of their own,
- <https://example.org>{title="The authority"} has a title,
- [the list of machines](machines.csv){.download} has a class.

With the class `external`, a link leads to its address as written, whatever that names
here: [the first page](index.html){.external}.

So may an image: ![The machines](snippets/machines.svg){#machine-plan width="60%"
align=center title="Every machine has a red button"}

- `width` and `height` are lengths, and the width may be a percentage. There are short
  names, too: ![Small](snippets/machines.svg){w=6em h=3em a=left}.
- `align` is `left`, `center` or `right`.

What has a name is found from anywhere: see [the red button](#red-button), {ref}`the
plan <machine-plan>` and [the command](#halt).
