---
myst:
  enable_extensions: [attrs_block, attrs_inline, colon_fence, deflist, html_admonition, html_image]
  fence_as_directive: [seealso]
  links_external_new_tab: true
  url_schemes:
    https: null
    law: "https://example.org/laws/{{path}}#{{fragment}}"
    sign:
      url: https://example.org/signs/{{path}}?colour={{query}}
      title: Sign {{path}}
      classes: [sign]
---

# Safety signs

Braces directly behind some markup, or on a line above a block, say more about it: a
name to link to, classes for a stylesheet, and options.

## In a sentence

The [red button]{#red-button .danger} stops every machine. Any text may have a name
and classes, also [one with *markup* in it]{.note .wide}, and code a language:
`stop(machine=3)`{language=python}, `halt 3`{.command #halt}.

A link may be more than its address:

- [The regulations](https://example.org/rules){.official title="In force since May"
  target=_self rel="noopener"} open in the same tab,
- <https://example.org>{title="The authority"} has a title,
- [the list of machines](machines.csv){.download} has a class.

With the class `external`, a link leads to its address as written, whatever that names
here: [the first page](index.html){.external}.

This page sets `links_external_new_tab`, so all other addresses open in a tab of their
own. Its `url_schemes` make short addresses of long ones: [the law on
machines](law:machines#section-3) leads to the page of the law, and <sign:P010?red>
shows the title that all signs have, as does [](sign:W001?yellow).

So may an image: ![The machines](snippets/machines.svg){#machine-plan width="60%"
align=center title="Every machine has a red button"}

- `width` and `height` are lengths, and the width may be a percentage. There are short
  names, too: ![Small](snippets/machines.svg){w=6em h=3em a=left}.
- `align` is `left`, `center` or `right`.

What has a name is found from anywhere: see [the red button](#red-button), {ref}`the
plan <machine-plan>` and [the command](#halt).

{#on-blocks .signs}
## Above a block

{#rule-one .important}
{.wide}
Read the signs before you start a machine. Classes add up over several lines.

{.compact}
- A list may have classes,
- which are on the list as a whole.

{#steps style=lower-alpha start=3}
1. A numbered list may start anywhere
2. and count in letters or Roman numerals.

{#motto attribution="The *safety* officer"}
> No product is worth an accident.

{#sign-colours .striped}
| Colour | Meaning |
|--------|---------|
| red    | stop    |
| blue   | do      |

{#stop-code lineno-start=10 emphasize-lines="2"}
```python
hall.warn()
hall.stop()
```

{.legend}

    code that is indented has classes, too

{.terms}
sign
: what tells you something without words

{#box .framed}
:::notice
A fence of colons without a directive.
:::

:::{table} Who may enter
{#entry .striped}
| Hall | Who      |
|------|----------|
| 3    | trained  |
:::

This page names `seealso` in `fence_as_directive`, so the directive needs no braces and
the attributes above it are its options:

{#more-signs .small}
```seealso
[](#red-button) and other things with a name.
```

These names work as well: [](#more-signs), [](#on-blocks), [the first rule](#rule-one), [the
steps](#steps), [the motto](#motto), [the colours](#sign-colours), [the
code](#stop-code), [the box](#box) and [](#entry).

## In HTML

Pages from elsewhere often hold images and admonitions as HTML. These are read as if
they were Markdown, so the build checks the image: <img src="snippets/machines.svg"
alt="machines" class="small" height="2em">

<img src="snippets/machines.svg" alt="The machines" width="50%" name="html-image">

<div class="admonition tip" name="html-tip">
<p class="title">Signs *and* sounds</p>
<p>Not everybody **sees** a sign.</p>
<p>Ring a bell as well.</p>
</div>

<div class="admonition dropdown">
Without a title it is a note, and `dropdown` folds it.
</div>

See [](#html-tip) and [the image](#html-image).
