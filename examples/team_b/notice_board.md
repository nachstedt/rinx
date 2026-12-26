---
myst:
  enable_extensions: [gfm_autolink, linkify, replacements, smartquotes, substitution]
  linkify_fuzzy_links: true   # The default: example.org is a link, too.
  sub_delimiters: ["{", "}"]   # The default, too: {{ name }}.
  # Values of this page. Those of all pages are in rinx_parser.toml.
  substitutions:
    board: the board *beside the lathe*
    cleared: 2026-03-02
    shifts: [early, late, night]
    contact: {name: Ada, room: 12}
    rule: |
      ```{important}
      {{ contact.name }} clears {{ board }} on the first Monday of a month.
      ```

      Keep what you need before that.
---

# What to write on the notice board

Signs that are not on a keyboard are written with a few characters: (c) 2026
Team B(tm), a part weighs 5 kg +- 100 g, and so on... A notice that shouts!!!!!!
or asks too much???? is calmed down.

Quotes are paired, "one within 'another' too", and an apostrophe isn't one.
Nothing changes in code, `(c) "Team B"`, behind a backslash, \(c), or in a
formula, {math}`(c)`.

An address needs no brackets: https://example.org/parts?id=1, example.org/parts,
www.example.org, //example.org or team-b@example.org. The period behind it is not
part of it. Again, `example.org` in code stays as it is, and in a link,
[example.org](handover.md) is only its text.

## What the page says again and again

A name in double braces stands for a value. A value alone on a line may be any
blocks and use other values:

{{ rule }}

Within a sentence it is a part of it: {{ team }} looks after {{ board }}. A value
may have parts, as in "room {{ contact.room }}", and an expression makes something
of it: {{ shifts | length }} shifts ({{ shifts | join(", ") }}), last cleared on
{{ cleared.strftime("%d %B %Y") }}, on the page {{ env.docname.split("/") | last }}.

| Shift             | Looks at              |
| ----------------- | --------------------- |
| {{ shifts[0] }}   | {{ board }}           |
| {{ shifts.2 }}    | nothing, it is closed |

In code, `{{ team }}`, and behind a backslash, \{{ team }}, the braces stay.
