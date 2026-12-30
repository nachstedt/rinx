# 55. `.. markup-example::`: one example in both formats

## Status

Accepted.

## Context

rinx reads reStructuredText and MyST Markdown (ADR-054), but its documentation showed
most examples in the first only. A reader who writes Markdown had to translate each.
`.. rst-example::` and `.. myst-example::` (ADR-052) show one format each. Writing both
for every example would show the result twice, define each label, entity and index
entry twice, and let the two drift apart.

Sphinx has extensions for tabs whose choice is shared by a page: `tab-set` of
sphinx-design and `group-tab` of sphinx-tabs. Neither knows that two tabs hold the
same thing, so they have the same three problems.

## Decision

A directive of rinx's own, `.. markup-example::`, holds one `.. rst-example::` (or
`.. rest-example::`) and one `.. myst-example::`. The page shows the sources in two tabs
and the result once below them.

- **One result.** The body of the node `Directive::MarkupExample` is that of the
  reStructuredText. The Markdown is parsed for its diagnostics and for the comparison,
  and then only its source is kept. It is read apart: it knows the roles defined above the
  example and, in a Markdown page, the link definitions of the page, but nothing that the
  reStructuredText beside it defines. What it defines ends with it. Every later phase
  therefore sees a single example.
- **The two are compared.** `markup-example.results-differ`, at the Markdown, says
  where the results first differ. `rinx_ast::comparable_nodes` takes out what differs between
  the formats without showing: positions, how an error block quotes its source, and the
  id of an entity that has none in its source. The twin test of the parser uses the same
  function. So the same mistake in both sources counts as equal and is reported at both.
  Comments do not count, nor does where a parser splits a text, as at an ignored role.
- **What an error block quotes is compared by what it says.** The content of an unknown
  directive is kept as text, in which a `.. note::` is spelled as its format does. Where the
  two texts differ, each is read in its own format and they are equal if they give the same.
  So are the argument, that of a directive with a mistake included, and each option. This
  reading is for the comparison alone: it reports nothing, opens no files and leaves nothing
  in the document. Leaving the content out instead would hide a real difference in it.
- **Links are compared by their address.** How reStructuredText says it does not show, so
  these equal `[a](b)`: an embedded address, Markdown's `<b>` where the text is the
  address, a `.. _a: b`, the anonymous `a__` with its `__ b`, an alias of any of them, and
  a name that an embedded address defined. Only what the example itself defines is looked
  up.
- **Who says what.** The caption, `:name:`, `:class:` and `:output-prefix:` are about
  the example, so they belong on the outer directive. `:emphasize-lines:`, `:dedent:` and
  `:force:` are about one source. Anything on the wrong one is reported
  (`markup-example.misplaced-option`).
- **`:no-result:`** shows the sources alone and parses neither. It is for what cannot
  stand in a directive, such as section titles.
- **Mistakes cost no content.** A single source is shown as if it stood alone, and
  anything else in the directive is reported and shown below the example.
- **The HTML is sphinx-design's**: `sd-tab-set` with a radio button, a label and a
  content for each tab, in the container of `.. rst-example::`. A style sheet for that extension
  fits, and the tabs switch without a script.
- **One choice for all.** `assets/tabs.js` checks the tabs with the same `data-sync-id` in
  every set of the same `data-sync-group`, and remembers the choice of each group in
  `localStorage`. The set that was used keeps its place on the screen. The next page
  applies the choice before it is shown: the default template loads the script with `defer`
  and `blocking="render"`. Only a page with such tabs loads it, through the template
  variable `tabs`. `rinx_site` copies the file into every site, as it cannot read the pages.

## Consequences

- A captioned example is numbered by `numfig` once, as a code block.
- `markup-example` is not available as the name of an entity type or section.
- The language server answers about names in the result, so not in the Markdown source.
  Renaming a label changes the reStructuredText only, and the difference is then reported.
- Two results that look alike but have different nodes are reported, such as a `::`
  block beside a fence.
- Some links to one address are reported all the same: by a name that is defined outside the
  example, and the `:target: name_` of an image. So is a link to a place or a page, by a
  name, `__`, `:ref:` or `:doc:`, beside a `[a](#b)` or `[a](b.md)`, which is another node.
  A name with two addresses is ambiguous and stays a difference too.
- The content of an unknown directive is read without the page around it. A `[name]` there
  whose definition stands elsewhere on the page is a difference to a link with its address.
  Since rinx cannot know whether the content is markup, two texts are also equal that only
  read the same as markup: `*a*` and `_a_`, or more blank lines between two paragraphs.
- The content of a directive with a mistake does not count, so a difference in it is not
  reported. Inside an unknown directive, files are not opened for the reading, so of an
  `include`, a `literalinclude` or a `csv-table` with a `:file:` only the argument is
  compared. Nor does what gives no node count there: a comment, or an option that the
  directive does not know.
- Substitutions are resolved only when the whole page is read, so after the comparison. A
  `|name|` beside the text it stands for is reported.
- The tabs are a named group for a screen reader. The `sd-tab-set` element has the role,
  because it alone surrounds both radio buttons, so the sources are in the group as well.
- `tab-set` and `tab-item` themselves are still missing.
- The browser shows a page with tabs only once `tabs.js` has arrived or failed to. The
  template loads it before the other deferred scripts, which the page would wait for as well.
- A browser that does not know `blocking="render"` may show the first tab for a moment. A
  custom template without the script has tabs that switch one by one, as has the preview
  of the VS Code extension.
- Other open pages of the site do not follow a choice until they are loaded again.
- What needs a browser is tested by `tests/test_tabs_browser.sh`, in the Chrome of the
  machine, as for the search (ADR-053).

## Deviations

There is no such directive in Sphinx. A project that moves back has to replace it.
