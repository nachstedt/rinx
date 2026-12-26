# MyST Markdown roadmap

The steps to a `.md` document that can do everything a `.rst` document can.
The design is `docs/decisions/054-myst-markdown.md`. Each step is one pull
request, in one stack; a step that grows past about 1,500 changed lines, tests
not counted, is split in two.

**End state:** a project may write any page in MyST Markdown, with the
directives, roles, cross-references, Bazel rules, language server and preview
it has for reStructuredText. rinx's decision records are pages of its own site.

**Done when**, with where each point is checked and what remains:

1. Every entry of the `DIRECTIVES` and `ROLES` registries, and every
   domain-object, scope and entity directive, gives the same AST from its RST
   and its MyST spelling, without exceptions.
   *Checked* by `crates/parser/tests/twins`, which goes through the registries, so
   that an entry without a sample in both formats fails it. Nothing remains.
2. All CommonMark examples pass in `rinx_markdown`. Every MyST-Parser fixture
   passes or is listed with a reason.
   *Checked* by `crates/markdown/tests` and `crates/parser/tests/myst_*`, with the
   files left out named in `crates/parser/tests/myst/README.md`. Of what the lists
   name, footnotes (#708) and field lists (#709) remain.
3. `lsp_parity.rs` and `ast_round_trip.rs` cover `.md` files.
   *Checked* for every `.md` page of `docs/` and `examples/` with all extensions on,
   for a Sphinx project, a Bazel site and a preview. Nothing remains.
4. The decision records are pages of `//docs:site`, with `strict_links = True`.
   *Checked* by the build of `//docs:site` in CI, since `docs/decisions/BUILD.bazel`
   takes every `.md` file there. Nothing remains.
5. Both benchmark corpora build in CI, and every remaining warning is
   mystmd-only, unsupported in RST too, or a filed issue.
   *Checked* by `scripts/benchmark_myst.py` against its two whitelists. What remains
   is #571, #708, #709, #710, #831, #838 and #841 to #848; besides these the lists
   name mistakes in the pages themselves, and what rinx leaves out by decision, such
   as `autodoc` and directives of a project's own Python code.

What rinx lacks in RST stays out and is reported by name: footnotes (#708),
field lists (#709), `.. raw::` (#710), and so on. Raw
HTML in Markdown is in, as part of CommonMark.

## Status

A finished step's heading is marked ✅ with its pull request, a partly finished
one 🔶. No marker means the step has not started.

- **Done:** #1 to #24. All phases are complete.

Known gaps are GitHub issues. Those only Markdown has are small: #764, #817,
#819, #838, #852, #853, #863, #864, #867, #868, #871 and #881.

---

## A. Groundwork, without a change in behaviour

Steps 2 to 5 leave the HTML of both sites byte-identical.

### 1. Decision record and roadmap ✅ (PR #712)

- ADR-054 and this file
- Issues for footnotes (#708), field lists (#709) and `raw` (#710)

### 2. Source formats and docnames ✅ (PR #713)

- `SourceFormat` in `rinx_ast`: the format of a path, and its docname
- It replaces the `.rst` checks in `toctree`, `analyzer`, `renderer` and `lsp`
- A logical path ends in the canonical suffix of its format; `library.bzl` and
  `toctree/src/declared.rs` pass document names with their suffix
- A docname resolves against the known documents
- The index phase refuses `a.rst` beside `a.md`, naming both
  (`document.duplicate-name`)

### 3. Roles without RST spelling ✅ (PR #722)

- `RoleInvocation`, built by the RST scanner, in place of regular expressions
  over ``:name:`text` `` in every handler in `inline/roles/`
- `resolve_role` looks a name up in the role table, the schema and the document

### 4. Directives without RST spelling ✅ (PR #740)

- `directives/rst_block/` reads an RST block; `dispatch.rs` and `shape.rs`
  resolve, check and interpret an invocation whatever it was read from
- `OptionLine` holds the positions of name and value as the reader found them,
  instead of computing them from `:name:`
- `Directive::Unknown` and `Directive::Malformed` get a `source` field with the
  block as written, which the error blocks show. Theirs is the one HTML that
  changes, where a directive is not indented by three spaces

### 5. Nested inline content ✅ (PR #743)

- `Emphasis`, `Strong` and `Hyperlink` hold `Vec<InlineNode>`. The `.ast`
  stores a lone text as a string, as before, so RST's does not change
- `inline_nodes` and `for_each_inline_node_mut` walk into it; every phase uses
  one of them
- `limit_inline_nesting`: 20 levels, a limit of rinx's own, reported as
  `inline.depth-exceeded`. A substitution's markup counts on top of what is
  around its reference, and an `.ast` that nests deeper is refused
- A link's text is drawn without links of its own: the outer link stays.
  `RenderCtx::links` says whether one is open, and `link.rs` in the renderer
  is the one place that writes an `<a>` for inline content

---

## B. The grammar: `rinx_markdown`

Each step fuzzes for 10 minutes and tests that long pathological inputs parse
in linear time.

### 6. Blocks ✅ (PR #744 and PR #745)

- The crate, its `BUILD.bazel` and publishing metadata
- All CommonMark block rules, with positions through nested quotes and lists,
  and link definitions, which markdown-it reads as blocks
- The blocks of all CommonMark examples, compared with those of markdown-it-py
- A `markdown` target for `fuzz/run.sh` and CI
- `THIRD_PARTY.md`: the ported code (MIT) and the examples (CC-BY-SA, not in
  the published crate)

### 7. Inlines ✅ (PR #746 and PR #747)

- All CommonMark inline rules, with the place of each node, its markers,
  destination and label
- The CommonMark suite, through an HTML writer in the tests, and
  `normalize_link`, the form in which a page writes a destination
- Property tests against `pulldown-cmark`; the `markdown` fuzz target reads
  inlines too
- Growth tests with repeated and nested markup on one long line

### 8. What MyST always enables ✅ (PR #748)

- Tables, front matter, roles, `(label)=`, `% comment`, `+++`, compared with the
  tokens of MyST-Parser's own parser
- Footnotes, recognised in order to be refused. No link stands around one
- A table cell with `\|` is a `Text` of several slices of one source line, joined
  without a newline: `Text::lines` is not always one entry per line.
  `TextPositions::end_at` finds the end of a node before the `\|`
- `Options` say which syntax is read. A directive's content is to be read without
  `Extension::FrontMatter`, as it may start with `---`

---

## C. The front end: `parser/src/myst/`

From here on, inserting lines above a document's text must change nothing in
its `.ast` but the positions allowed there. Markup that is not lowered yet is
shown as written and reported, never dropped.

### 9. Plain Markdown pages, end to end ✅ (PR #750, PR #751, PR #755, PR #756, PR #757)

Five pull requests:

- **#741, first (PR #750):** a heading that holds a link gets no link back to the
  `.. contents::`, as in docutils, instead of an `<a>` in an `<a>`
- **The page model, second (PR #751):** what the AST and the phases after the parser lack
  for Markdown. No document can write it yet
  - `RawHtml` (block and inline), `LineBreak`, `ImageOptions::title` and
    `TableCell::align`
  - `HyperlinkTarget::Uri`, a link that names nothing and may have a title.
    `HyperlinkTarget::Embedded` makes the link's text a target, as RST does
  - `HyperlinkTarget::Autolink`, whose text smart typography leaves alone
  - `for_each_image` sees `InlineImage`, so that `![a](x.png)` is checked,
    bundled and embedded
  - A broken reference inside a link keeps the `broken-link` class
- **Section levels, third (PR #755):** `SectionLevels`, one type for the levels of the
  titles in either format. It knows RST's adornments so far
- **The lowering, fourth (PR #756)**, in the parser alone: `crates/parser/src/myst/`. What
  is not implemented yet is `markdown.unsupported`, footnotes for good
  `footnote.unsupported`. `scan_inline_text` reads Markdown already, for the
  directives of step 10
- **`.md` files accepted, fifth (PR #757):** by `rinx_library`, the search, the tests over
  this repository's documents and the `parse_markdown` fuzz target. What an
  author's raw HTML says to Pagefind is taken out of the file it reads
  (ADR-053 §5). `crates/parser/tests/myst_fixtures.rs` lists the fixtures of
  MyST-Parser that differ

The lowering and what follows it:

- `ParseCtx` carries the format; `parse_blocks` and `scan_inline_text` dispatch
  on it
- `SectionLevels` knows Markdown's open headings too
- One function converts the grammar's `ZeroBasedPosition` to the position of
  `rinx_ast`, which counts from 1
- Headings, lists, code, quotes, tables, links to URLs, images
- The lowering fills missing cells, with a limit on how many a short text can
  add, and joins neighbouring `Text` nodes in a cell with `\|`
- A destination no link may lead to (`javascript:`, `file:`) becomes a
  diagnostic, from `refused_destinations` of the grammar's `Document` and
  `Inlines`. That of a link definition can be in both, at the same place
- A limit on what references to one long destination add to the `.ast`: the
  grammar shares the definition, but each node gets a copy, so that 1,000
  references to 1 MB would make 1 GB
- The id of a heading is MyST-Parser's, made of docutils' `clean_astext`: an
  image, raw HTML and a line break give nothing, so `# ![x](b.png) Project` is
  `project`. The lowering sets `Heading::name` to that text wherever the plain
  text of the title differs, so that links from outside survive a migration
- A title without plain text (`# <img src="logo.svg">`) shows an empty link in
  the navigation. That is #749, not part of this step
- `rinx parse` and `rinx_library` accept `.md`; `rst_prolog` and `rst_epilog`
  do not apply to it; `rinx_library` fails on `a.rst` beside `a.md`
  (`fail()` in `library.bzl`)
- `ProjectModel::source_path` keeps a document's format: today it gives an
  unlisted `a.md` the project's first suffix
- MyST-Parser's fixtures run in a test, with a list of those that do not pass
  and why. Each later step shortens the list and adds the files about its syntax
- The CPython benchmark shows RST is no slower

### 10. Directives ✅ (PR #762 and PR #763)

- Backtick and tilde fences; `:option:` lines and `---` blocks, ported from
  `options.py`; nesting; `{eval-rst}`, whose positions are right with tabs
  inside a quote
- One helper on `ParseCtx` spells a construct in a message by the format of the
  text; the renderer does the same for the role it suggests
- The twin test, driven by the registry: `crates/parser/tests/twins/`. Its
  samples, texts in both formats, have no roles or targets until steps 11 and 12
  add them; the generated half needs nothing for a new directive
- A snapshot of the link definitions is cheap (`LinkDefinitions`), so that many
  directives defining links take linear time
- MyST-Parser's fixtures for directives and options run in
  `crates/parser/tests/myst_fixtures.rs` and `fence_block/fixture_tests.rs`

### 11. Roles, comments, `noqa` and front matter ✅ (PR #765, PR #768 and PR #769)

- All roles, through the twin test
- A role's name follows MyST's grammar, `[a-zA-Z0-9_\-+:]+`: `resolve_role`
  must not apply RST's, by which `a__b` finds no entity role
- The lowering records a role's tokens and the ignored roles itself:
  `record_inline_syntax` reads them off the RST markup
- `% noqa: code`
- Front matter as document metadata (`orphan`, …), and the YAML reader:
  `front_matter::read_yaml` keeps the type and the place of each value, for the
  overrides of step 14 and the substitutions of step 16. The key `html_meta` is
  `markdown.unsupported`

### 12. Links and targets ✅ (PR #774 to #779)

- `(label)=`, `[text](#label)`, `[](page.md#heading)`, `<project:…>`,
  `<path:…>`, `<inv:…>`, links to files as downloads
- The `MarkdownLink` node, resolved in the renderer
- The index records slugs, the ids of title headings and the files that links
  name; `rinx index` gets a flag with the paths of the declared downloads, which
  `site.bzl` passes
- The `[myst]` table, with the heading anchors and `all_links_external`
- What only the page being rendered knows, a label it shares with another
  document and the ids of its rubrics, is in the renderer's `LinkPlaces`
- For step 13: a link in an included file is resolved from the including
  document, as `:doc:` is; `:relative-docs:` changes that
- For step 22: hover, go to definition and find references know the links.
  Renaming a label that one uses is refused, and completion knows none of them.
  The labels of `[](#…)` are found by `MarkdownLinkResolver`

### 13. Mixing formats ✅ (PR #786 to #790)

- Toctrees across formats; `literalinclude`, Jinja, doctests, diagrams and
  entities from `.md`
- Includes in both directions: the accepted `:parser:` names,
  `:heading-offset:`, `:relative-docs:` and `:relative-images:`
- A `.md` case in each matching `tests/test_*.sh`, on the library
  `//examples/team_b/checks`
- `mixed_formats.rs` runs one document in both formats through every phase and
  compares the bytes. What a later step adds to a phase belongs in there too
- For step 14: an option of one format only is declared with `in Markdown` in the
  option table, and the completion leaves it out in the other
- For step 22: completion offers `:heading-offset:`, `:relative-images:` and
  `:relative-docs:` nowhere yet, as it knows no Markdown

---

## D. Optional syntax: the `[myst]` table

### 14. The rest of the configuration, and structure ✅ (PR #795, PR #796 and PR #797)

- Every field and extension of ADR-054's tables is read or refused by name
- Overrides in a document's front matter
- `Syntax` holds CommonMark's rules too, and footnotes are two entries, for
  `disable_syntax`
- `colon_fence`, `deflist`, `tasklist`, `strikethrough`, `alert`
- For steps 15 to 17: a setting or extension comes with its row taken out of
  `parser_config/myst/refused.rs`, an arm in `settings.rs` or an entry of
  `EXTENSIONS_READ` in `names.rs`, and a `Feature` of `rinx_markdown` with the
  name MyST-Parser gives it. A feature that only changes how another reads goes
  into `MystConfig::variants`
- For step 17: `DefinitionList` and `Directive::Container` have `classes`
  already; a definition list with the class `glossary` is a glossary
- For step 21: the server reads the front matter's settings, but the `myst_*` of
  a `conf.py` not yet

### 15. Math ✅ (PR #804, PR #805, PR #806 and PR #807)

- `dollarmath`, `amsmath` and the `dmath_*` settings
- Both become the nodes of `math`, the directive and the role. What only they can
  say is `display` of the inline node and `is_numbered` of the block
- For step 16: a `$` is taken before anything between it and the next is read, so
  neither quotes, replacements, links nor substitutions are looked for in math
- For step 17: attributes on math need `classes` on `InlineNode::Math`; the block
  has them
- For step 22: the lines of a block and its label are recorded, and the span of
  inline math holds its dollar signs

### 16. Text ✅ (PR #812, PR #813, PR #814, PR #815 and PR #816)

- `linkify`, `gfm_autolink`, `replacements`, `smartquotes`
- `substitution`: `rinx_template` evaluates the expression, and
  `myst/substitutions.rs` reads what it gives as Markdown
- For step 17: attributes behind a substitution, `{{ a }}{.b}`, belong to nothing
  in MyST-Parser. `Lowering::block` gives any number of nodes since then
- For step 21: a `myst_substitutions` in a `conf.py` holds Python values, of which
  `TemplateValue` has all that TOML and YAML can write
- For step 22: a substitution is recorded as a token. What is in it is recorded
  nowhere, since it is written elsewhere; completion of the names and going to a
  value are not there

### 17. Attributes and HTML ✅ (PR #820, PR #821, PR #822, PR #823, PR #824, PR #825, PR #826, PR #827, PR #828 and PR #829)

- A shared `classes` field on the nodes MyST-Parser puts classes on, written on
  the element itself
- `attrs_inline`, `attrs_block`, `html_image`, `html_admonition`
- `url_schemes`, `links_external_new_tab`, `fence_as_directive`. With these, a name
  that `parser_config/myst/refused.rs` still has is one rinx will not support
- For step 21: `myst_url_schemes` in a `conf.py` may hold `None`, which TOML writes
  as `{}`

---

## E. Documentation, examples and measurement

### 18. Example project and feature pages ✅ (PR #832 and PR #833)

- A third team in `examples/`, written in MyST, linking to the RST teams and
  linked from them; `ast_round_trip.rs` covers its `.md` files
- `docs/features/markdown/`, itself in MyST, with every variant beside its
  result, for which `myst-example` joins `rst-example`
- One section in `docs/compatibility.rst` with every extension and setting, which a
  test checks; `.md` in getting started and the
  rules page

### 19. The decision records on the site ✅ (PR #835, PR #836 and PR #837)

- `docs/decisions/` as a library with an `index.md`, in a new "Development"
  chapter; its links keep working on GitHub
- Left out of the search by `search = false`, a new setting of `rinx_parser.toml`
- `docs/dev/` stays off the site
- `CLAUDE.md` no longer says the records are not pages

### 20. Benchmarks ✅ (PR #850 and PR #851)

- `scripts/benchmark_myst.py` on `benchmark_common.py`, with two pinned
  corpora: the documentation of MyST-Parser and of mystmd, its navigation
  generated from `myst.yml`
- Supported and unsupported constructs by category, timings, stale whitelist
  entries; part of `benchmarks.yml` and the showcase page
- For step 21: `rinx init` replaces `myst_parser_project` and `write_project`
  in `scripts/myst_corpora.py`
- For step 24: the two whitelists list every gap with its class and issue

---

## F. Editors

### 21. Language server: projects ✅ (PR #859, PR #860, PR #861 and PR #862)

The settings of `conf.py` are in the project's parse configuration, and
`MystConfig::to_table` writes them for `rinx init`. The files that plain links lead to
are the index's `linked_files`.

- `.md` documents in discovery, `lsp_manifest.json` and `lsp_parity.rs`
- Each suffix in `source_suffix` maps to a format, and a document gets that
  format's canonical suffix; `a.rst` beside `a.md` is a diagnostic
- `a.rst` beside `a.txt`, both reStructuredText, is that diagnostic too: today
  both are named `a.rst`, and the second is dropped silently
- Messages that name only `.rst` name both formats: `migration/finding.rs`,
  `sphinx_conf.rs`
- The extension's language ids, `restructuredtext` alone in `client.ts`,
  `preview.ts` and `package.json`, become one list (step 23 activates Markdown)
- Files on disk count as declared downloads in a project without a manifest
- `myst_*` from `conf.py`; `rinx init --from-sphinx` writes `[myst]` and
  `.md` sources
- `rinx init` declares the files that plain links lead to: `required_declarations`
  knows `[x](path:file.txt)` but not `[x](file.txt)`, as only the disk tells that
  this is a file
- A Markdown file outside every project, such as a README, gets no diagnostics

### 22. Language server: features reading the text ✅ (PR #872, PR #873 and PR #874)

- Completion of all that completes in reStructuredText, and of links,
  substitutions, front matter and languages: done. `completion/markdown/` finds what
  the characters before the cursor may open, and a parse of the text above with
  that markup finished says whether it is that
- Rename writes a name as its place spells it, a link's address included, whose
  place the source map keeps, and parses each changed file again before it
  offers the edit
- The `% noqa:` quick fix; the sites are recorded by the parser as in RST
- Folds, outline and colours come from the same recorded places in both formats;
  `BlockKind::Region` is what only Markdown folds
- `{{ name }}` shows its value and leads to the front matter

### 23. VS Code, Neovim, Emacs and Helix ✅ (PR #875 and PR #876)

- Activation, preview and scroll sync for Markdown; the snippets, their tests
  and the pages about them
- VS Code starts the server for Markdown only in a workspace with a `conf.py` or a
  Bazel module naming rinx (`projects.ts`). Which files are pages it asks of the
  server, with `rinx/documentProject`
- The server answers nothing about Markdown that no project holds and no document
  includes (`server/foreign.rs`), and refuses to preview it
- Outside VS Code, Markdown is read in Sphinx projects alone, as only VS Code hands
  the server a Bazel site's manifest

---

## G. Closing the gaps

### 24. Parity audit ✅ (PR #877 to PR #884)

As many pull requests as it needs.

- Go through the list at the top and both corpora, and fix every gap RST does
  not share; file an issue for each of the rest
- Decided: `{figure-md}` works. `{sub-ref}` (#838) and the `section_ref` extension stay
  out, ADR-054 says why
- A page that another includes is no orphan, in either format (#839)
- The fixtures of MyST-Parser about settings, about nodes as Sphinx has them and
  about reported lines are run whole. A preview of Markdown is compared with the
  build's page
- Tried on a Sphinx project of others, the documentation of nbgitpuller (seven
  pages in Markdown, three in RST): `rinx init` writes a build that needs no edit, and
  the pages have the content and the ids they have with Sphinx, but for `raw` (#710)
