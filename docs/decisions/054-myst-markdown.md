# 54. MyST Markdown is a second input format

## Status

Accepted. Implemented step by step; `docs/dev/myst-roadmap.md` has the steps
and their status.

## Context

A Sphinx project can write pages in MyST Markdown through MyST-Parser. rinx
reads only reStructuredText, so such a project cannot use it, and rinx's own
decision records, which are Markdown, are missing from its documentation site.

The goal is that a `.md` document can do what a `.rst` document can: the same
directives, roles, cross-references, Bazel rules, language server and preview.

ADR-043 and ADR-044 prepared for this. A directive is interpreted from a
`DirectiveInvocation`, never from its source, and neither a `DirectiveSpec`
nor a `RoleSpec` says anything about the syntax it is written in.

Four questions were decided with the maintainer:

| Question | Decision |
|---|---|
| Reference dialect | MyST-Parser 5.2.1, by its source and its real output. mystmd is measured, not implemented |
| Grammar | Port the rules of markdown-it-py 4.4 and of the mdit-py-plugins 0.8 that MyST-Parser uses. `pulldown-cmark` only as a dev-dependency to compare with |
| Optional syntax | Off by default, as in MyST-Parser; turned on in a `[myst]` table of `rinx_parser.toml`, which `rinx init` fills in from `conf.py` |
| Footnotes | Not part of this work: shown as written, with a diagnostic. RST lacks them too; #708 covers both |

What this record says about MyST-Parser was read in its source and, where
behaviour was in doubt, checked against the output of Sphinx 9.0.4.

## Decision

### 1. A crate of its own reads the grammar into a tree

```
.rst ─► parser: blocks/, inline/ ─────────────┐
                                              ├─► directive and role interpreters ─► Document (.ast)
.md ──► rinx_markdown ─► parser: myst/ ───────┘
        (syntax tree)    (lowering)
```

`crates/markdown` (`rinx_markdown`) turns text into a syntax tree with source
positions. It knows that a fence has an info string and content, not that
`{note}` is a directive. It is a leaf crate: it does not depend on `rinx_ast`,
and does no I/O. `crates/parser/src/myst/` lowers the tree to `rinx_ast`.

Markdown gets a tree although RST is parsed straight into the AST, for three
reasons:

- **Blocks must be read before inlines.** `[text][label]` is a link only if
  `[label]: url` stands somewhere in the document, possibly further down.
  RST reads `` `text`_ `` as a reference without knowing its target.
- **The tree can be tested exactly.** The CommonMark suite, the comparison
  with `pulldown-cmark` and fuzzing all apply to the grammar alone. The
  `.ast` could not express their expectations: it has no node for a tight
  list, for one.
- **A fence marks its own end.** In MyST a directive's block ends where its
  fence does, whatever its name, so the grammar needs no directive table. In
  RST, how a block splits into argument, options and content depends on which
  directive it is (ADR-043), and the blocks inside can only be read once
  that is known. A generic RST tree would hold little more than indented text.

The price is an asymmetry: two front ends of different shape, and a second set
of node types. The tree exists only in memory, while one document is parsed.
It never reaches the `.ast`, and no later phase knows of it.

The rules keep markdown-it's names and order, so a rule can be compared with
its original. The ported code is MIT; `THIRD_PARTY.md` carries the notices.

What the crate offers, so that the lowering can rely on it:

- `parse` reads blocks, `parse_inline` a single run of text. Both take the
  enabled syntax and the nesting left, `parse_inline` also the link definitions
  known by then.
- `Options` name the syntax as a set of `Feature`s, one for each rule that
  `disable_syntax` can turn off, those of CommonMark included. `Options::commonmark`
  has only the latter, as the specification and markdown-it's tests want, and
  `Options::myst` has what MyST-Parser reads by default. An optional syntax
  becomes another `Feature`. Those of `myst` only add rules: MyST-Parser changes none
  of CommonMark's, and leaves HTML on. Front matter is one of them, so that it
  can be turned off for the content of a directive, which may start with `---`.
- Tables, front matter, comments, targets, block breaks, roles and footnotes are
  nodes of their own. A table row has the cells that were written: which are
  missing, and which exceed the header, is for the lowering to see. Inline
  footnotes (`^[...]`) are text, as in MyST-Parser.
- Each piece of inline markup has its span, a link also those of its text,
  destination, title and label. Emphasis and links deeper than allowed leave
  their content, and the place of the first is returned to be reported. A
  destination that markdown-it refuses (`javascript:`, `file:`) makes no link:
  the text stays as written, and the place of the destination is returned to be
  reported, for a link definition too.
- A reference shares its definition with the table (`Rc`), so that a directive's
  definitions can be entered while the inlines around it are still in use.
- Destinations are in the tree as written, unescaped. `normalize_link` gives the
  `href` markdown-it writes, percent-encoded and with an international host name
  in ASCII, and `normalize_link_text` what it shows for an autolink.
- A block carries its line range and the column it starts at. The text of a
  leaf block, a fence's content included, is a list of lines, each with its
  line number and the number of characters stripped in front of it. Where the
  indentation taken off a line ends within a tab, the line also says how many
  spaces are left of the tab. A table cell is such a text too. A `\|` in it takes
  it apart, since the backslash belongs to the table: the pieces are of one line
  and are joined without a line ending.
- `Text::of` makes a text of a string that stands nowhere in the document as it
  is, such as a directive's title, and `TextPositions::offset_of` finds the byte
  written at a place. With both, the `SourceMap` an interpreter has for its text
  also places the markup in it.
- Link definitions are returned beside the blocks, all of them in the order
  written, since the blocks do not depend on them. `LinkDefinitions` is the
  table the document's are entered in: labels are normalized, the first of a
  label counts, and the others are given back so they can be reported.
- The time to read a text grows with its length, whatever it holds.
  markdown-it needs quadratic time for quotes that end early (a fence in a
  quote, then a line without `>`, over and over), as each looks for its end
  before its content is read. Here the next quote uses what the last one found,
  and lines below a deep quote are looked at once, not once per level.
  Brackets are read once as well, and judged as they close, where markdown-it
  looks for the end of each one it opens. `[^a]` is a footnote unless a link
  starts there, and what follows is then read again; at most one waits for that
  at a time. `inlines/link.rs` lists the few contrived texts, such as a footnote
  in an image in what may be a footnote, that are read differently for it.

### 2. The lowering builds what the interpreters already read

**Directives.** ```` ```{name} argument ```` becomes a `DirectiveInvocation` in
the index space it has today: line 0 is the text after `{name}`, line *i* the
*i*-th line below the opening fence. The name is looked up as RST's is: a
domain object, an entity type, the registry, a scope directive, an entity
section, else unknown. Reading an RST block (`directives/rst_block/`) is
therefore apart from what every syntax shares: `resolve_directive` says what a
name means and by which spec its block is split, `invoke_directive` holds the
split block to that spec, and `interpret_directive` makes the nodes. A second
reader splits a fence as MyST-Parser's `parse_directive_text` and `options.py`
do:

- The argument is the opening line only. It never continues below, so a
  directive reading one entry per argument line (`{index}`, a domain object
  with several signatures) takes one per fence.
- Options are either the lines starting with `:` directly below, or a block
  between `---` lines. Values follow the small YAML subset of `options.py`,
  multi-line values and comments included.
- The reader records where each option's name and value stand (`OptionLine`).
  Computing it from the RST spelling `:name:` would be wrong for `name: value`.
- For a directive without arguments, text on the opening line is the start of
  the content. The first blank line above the content is dropped. Any further
  one is a line of code, counted by `:emphasize-lines:` and `:lineno-start:`,
  unless Pygments drops it, as it does for most languages but Python and C.
  Other content does not show them.
- Options that are no YAML of the subset are all ignored, with
  `directive.invalid-options`. A `#` that starts a comment among them is
  reported (`directive.option-comment`), as `:caption: Issue #5` loses text.
- Shape errors and unknown options have the codes ADR-043 gave them.

**Roles.** A `RoleInvocation` holds the name as written, the text, and the
source for a refusal to quote. The RST scanner builds one from
``:name:`text` ``, the lowering from ``{name}`text` ``, and `handle_role` does
the rest: `resolve_role` finds what the name means, its domain and `external`
prefix included, and the handler in `inline/roles/` gets the text alone. RST
text has escapes, while in a MyST role a backslash is a character like any
other. Both are a `MarkedText`, in which a marker stands for each escaping
backslash: one made with `MarkedText::verbatim` has none. Handlers, smart
typography and the final `unescape_node` therefore treat both alike. Where
MyST-Parser does not, section 12 says so.

**Quoting.** An error block shows a fence where a fence was written.
`Directive::Unknown` and `Directive::Malformed` therefore keep the source as
written beside the name, argument and body, without the indentation of the
place it stands in. Moving a directive up or down does not change its quote;
tabs are expanded by column, so another indentation can.
`InlineNode::RefusedRole` already does.

What is recognised but not implemented (a footnote) is
shown as written as well: a block as `Directive::RefusedSource`, a piece of a
text as `InlineNode::RefusedRole`. Footnotes have a diagnostic code of their own,
`footnote.unsupported`, the others share `markdown.unsupported` for as long as
there are any.

**What each construct becomes:**

| Markdown | AST |
|---|---|
| Paragraph, block quote, lists, thematic break, table | the nodes RST uses |
| ```` ```python ```` | `Directive::CodeBlock`; without a language it inherits the `{highlight}` in force |
| Indented code | a code block that is not highlighted, as MyST-Parser gives it `none` |
| `(label)=` | `Node::Target` without a destination, standing for what follows |
| `% comment`, `+++` | `Node::Comment` |
| `# x` in a quote or list | `Directive::Rubric` |
| HTML | `Node::RawHtml`, `InlineNode::RawHtml` |
| `**x**`, `*x*`, `` `x` `` | `Strong`, `Emphasis`, `Literal` |
| `![alt](file)` | `InlineNode::InlineImage`, in its paragraph |
| Front matter | the document's metadata, as a leading field list is |

**Front matter.** `render_front_matter` makes a field list of the YAML, which
docutils and Sphinx then read as any other. rinx has the metadata of a document
as texts, so each value becomes the text it has there: `str()` of a scalar,
`json.dumps()` of anything else. The types are those of PyYAML, which reads YAML
1.1: `yes` is `True`, `1.50` is `1.5` and `1:30` is `90`. `front_matter/` keeps
them, and where each value stands, for the settings that are read from it.

- An abstract and a dedication stay on the page, as in RST, and their text is
  Markdown.
- The keys `myst` and `substitutions` set up MyST-Parser and are read before the
  text. `html_meta` is `markdown.unsupported`, with its lines shown. `mystnb` is
  passed over, as by MyST-Parser.
- YAML with a mistake is reported where the mistake is
  (`front-matter.invalid-yaml`) and shown in full; the page below it is read.
- A value may stand for at most 100,000 others, MyST-Parser's own limit, and
  all of them together for 16 MB, since a few aliases can stand for billions.
  An alias shares the value it names, whose size is known without writing it out.
  Lists and mappings may nest 100 deep. The names of values may have 1 MB more
  than the text, since an alias or a `<<` repeats a long one.
- The front matter of an included file is dropped. It is about that file alone.
- An `{eval-rst}` at the head of the document may start with the field list
  instead, as with Sphinx.

### 3. `ParseCtx` knows the format of the lines being read

`ParseCtx` gains a `format: SourceFormat` (its field `syntax` is already taken
by the `SyntaxRecorder`). `parse_blocks` and `scan_inline_text` dispatch on it.
The second lies below every function reading inline text, those for titles
included, which also need their text from before smart typography. An
interpreter keeps calling them for its content, title or caption, and gets the
syntax it was written in. No directive is implemented twice. An interpreter asks
which format it is in only where the text itself differs: `{include}` for the
options that Markdown alone has, code for the indentation a fence need not have,
`{figure}` for an empty comment in place of a caption, and `{table}` for a title
going on below the opening line.

The format changes in three places only:

- `{eval-rst}` reads its content as RST.
- `:parser:` on an include names the format of the file. Without it a file is
  read in the format of the text including it, whatever its suffix, as in
  Sphinx.
- `rst-example` and its sibling `myst-example` (ADR-052) read the syntax their
  name says.

`{eval-rst}` shares the document's `DocumentRoles`, link targets and
substitutions with the rest of the document.

**Includes.** `:parser:` accepts docutils' names. `rst`, `restructuredtext`,
`rest`, `restx`, `rtxt` and `docutils.parsers.rst` mean RST; `myst`,
`markdown`, `commonmark`, `recommonmark`, `myst_parser.docutils_` and
`myst_parser.sphinx_` mean MyST, in any case. Any other name is reported
(`include.unknown-parser`) and ignored, as in MyST-Parser; docutils drops the
whole include. The front matter of an included file is dropped, and so is the
field list at the head of an RST file in a Markdown page.

A file whose format is named is a document of its own, as in docutils: it has
its own adornment order, link definitions and default role. Its targets,
substitutions and roles are the page's, and its headings get slugs numbered
with the page's. Only Markdown in Markdown is part of the page with or without
`:parser:`. `ParseCtx` carries what an include says about the headings and paths
of a file as a `MarkdownInclusion`, and the lowering applies it, so the `.ast`
holds paths as if they were written in the page.

Three options exist only in Markdown, and stay unknown in RST:

- `:heading-offset:` is added to the level of each heading.
- `:relative-images:` resolves the paths of images against the included file
  instead of the including one.
- `:relative-docs: prefix` does the same for links starting with `prefix`.

The last two go on in the files that the file includes; the first does not.

**Problems in inline text.** The inline scan returns nodes and has nowhere to
report. A refused role therefore travels on its node, in either format. What
leaves no node behind (a destination no link may lead to, markup nested too
deeply) is kept in the document's `MarkdownState`, beside the link definitions,
and reported after the block it stands in.

**Messages** name a construct in the format of the text: `{rubric}`, not
`.. rubric::`. One helper on `ParseCtx` spells it, through `SourceFormat`, and
fixed texts such as an option's advice name a directive by its bare name. The
renderer, which suggests a role for an ambiguous `{any}`, takes the format from
the node: the document's path does not tell that of an included file or of an
`{eval-rst}`.

**Link definitions** are state of the document, in a table on `ParseCtx` like
`DocumentRoles`. The document's own are all entered before anything is
lowered, so a directive's content may use one written further down. The same
holds for the text inside a directive: its definitions are entered first, and
the directives after it can use them. The text around the directive cannot,
because all inlines of one text are read against the table as it stood once
that text's own definitions were entered, before any of its directives is
interpreted. MyST-Parser's shared environment has the same effect.

### 4. Positions

The lines of a directive inside a block quote may each have lost a different
prefix: `> text` two characters, `>text` one. The indentation of a fence is
also taken off each line only as far as the line has it. One column offset, as
`ParseCtx::nested` takes, cannot say that. `LineShifts` can: it holds a shift
per line, is keyed by the lines of the parsed text and adds up when nested. It
exists for table cells and is used here:

- The lowering enters a fence's content with `nested(line, 0)` and a
  `LineShifts` made from the characters stripped off each line. The argument on
  the opening line is placed with `hanging`, as in RST.
- Inline text is placed by the `SourceMap` of `inline/source_map.rs`, one
  segment per line.

Markdown text is **not** tab-expanded before it is read, unlike RST: a tab in
code is content, and Markdown's tab stops are 4 apart, not 8. The content of an
`{eval-rst}` is expanded when it is entered, as an included file is. A tab stop
there counts from the start of the fence's content, not of the line in the
file. A column is therefore taken back through the expansion first, and only
then placed in the text around, with the shift of its line there
(`EmbeddedText`).

As in RST, where something was written is recorded in the source map beside the
document. Only the spans a later phase reports at stay in the `.ast`.

### 5. Blocks and inline content both have a nesting limit

`parse_blocks` counts one level per call, but `rinx_markdown` reads all quotes
and lists of a text in one call. It is therefore given `ctx.nesting_left()`,
and returns what lies deeper as one refused block, which becomes the
`RefusedSource` and `block.depth-exceeded` RST has. The lowering takes
`one_level_deeper` for each quote and list item it enters, so that the content
of a fence starts at its real depth and not at zero. markdown-it drops the text
beyond its limit of 20 silently.

Inline content can now nest as well, and every later phase recurses into it.
The parser limits it to 20 levels: what is deeper keeps its text, loses its
effect and is reported as `inline.depth-exceeded`. The limit is rinx's own and
a deliberate deviation. markdown-it's `maxNesting` of 20 counts the link texts
and image descriptions inside each other, but not emphasis, which it nests
without end. A substitution's markup counts on top of the markup around its
reference, and both count towards the length of a chain of substitutions, so
that the two limits do not multiply on the stack. The lowering stops at 20
levels too, so its own recursion is bounded. A container refuses to be read
from an `.ast` that nests deeper. New containers join
`crates/worker/tests/integration/nesting_depth.rs`.

Two more limits keep a short text from making a large document, each 16 MiB per
document, as for includes and substitutions. A link through a definition copies
its address and title into the `.ast`, and is charged what they take there: a
link that no longer fits is shown as written (`link.total-exceeded`). A table row may leave out cells, which the
lowering fills in, as every later phase expects a row to be complete: a row whose
cells no longer fit stays short (`table.markdown.total-exceeded`). markdown-it ends a table
after 65,536 missing cells, but does not count over several.

### 6. Heading levels

The parameter `adornment_order: &mut Vec<Adornment>` becomes one type for both
formats, which knows the RST adornments in order, the Markdown headings that
are open, and the level of the section being read.

- **RST in RST** is unchanged: an included file shares the adornment order,
  unless `:parser: rst` makes it a document of its own.
- **Markdown** levels are depths, not counts of `#`. `# A` followed by `### B`
  gives levels 1 and 2, and a document starting with `##` starts at level 1.
  Both are reported, as MyST-Parser does.
- **Markdown in Markdown**: an included file counts its `#` with the page's
  own, after adding `:heading-offset:`. Its `# Part` is a sibling of the page's
  `# Title`, not a section of it.
- **RST in Markdown** (`{eval-rst}`, or an include with `:parser: rst`): a
  fresh adornment order for each block or file, whose first level lies one
  below the section around it.
- **Markdown in RST** (`:parser:`): the first `#` lies one below the section
  around the include.
- **The content of a domain object** is read the same way: its first heading
  lies one below the section around the object. When the object ends, the open
  sections are again those from before it.

Behind an `{eval-rst}` or a file read with a parser of its own, the page goes
on in the section around it. The headings of a document are a flat list, from
which a later phase could not tell that. If the text leaves a section open, the
parser therefore writes a `Node::SectionEnd` behind it, with the level to go
back to. Nothing else has one, so the `.ast` of an RST document without
`:parser:` is as before. Whatever asks what a section holds (the outline, the
numbering, the renderer, the search and the editor's outline and folding) walks
the headings with `rinx_ast::OpenSections`, which reads the node.

Where a section may not stand, in a list or most directives, a Markdown
heading is a rubric, without a report, as in MyST-Parser. Its `heading_level`
stays `None`, as MyST-Parser writes `<p class="rubric">`. It has an id made of
its text, as a section does, and no name `:ref:` would find. RST reports
`heading.unexpected` there, as docutils does.

### 7. Changes to the AST

`Emphasis`, `Strong` and `Hyperlink` hold `Vec<InlineNode>` instead of a
`String`, for `` **bold `code`** `` and `[*x*](url)`. A link written inside a
link is drawn as its text, as in a button's label.

New, each added by the step that first needs it:

| Node or field | For |
|---|---|
| `Node::RawHtml`, `InlineNode::RawHtml` | HTML, passed through unchanged |
| `InlineNode::LineBreak` | a hard line break |
| `HyperlinkTarget::Uri`, with a `title` | `[a](b "title")`; unlike `` `a <b>`_ `` it names nothing |
| `HyperlinkTarget::Autolink` | `<https://example.org>`, whose text is an address and no prose |
| `title` on `ImageOptions` | `![a](b "title")` |
| `align` on `TableCell` | `:--:` columns |
| `InlineNode::MarkdownLink` | a destination only the index can resolve (section 9) |
| `Node::SectionEnd` | the end of an embedded text (section 6) |
| `slug` on `Node::Heading` and `Rubric` | `heading_anchors` |
| `checkbox` on `ListItem` | `tasklist` |
| `further_definitions` on `DefinitionListItem`, `classes` on `Node::DefinitionList` | `deflist` |
| `is_numbered` on `Directive::Math` | a number without a label, `amsmath` |
| `display` on `InlineNode::Math` | `$$x$$` within a text, `dmath_double_inline` |
| `InlineNode::Strikethrough` | `strikethrough` |
| `Directive::Container`, `InlineNode::Span` | `:::name` without braces, `[x]{.class}` |
| `attributes` on `HyperlinkTarget::Uri` and `Autolink`: classes, `target` and `rel` | `[a](https://b.org){target=_blank}` |
| `source` on `Directive::Unknown` and `Malformed` | the block as written (section 2) |
| `classes` on the nodes named below | `attrs_block`, `attrs_inline` |

**Attributes** (`{#id .class key=value}`) become what the AST can already say,
where it can:

- `#id` is a `Node::Target` before the block. Before an inline it is an
  `InternalTarget` without text. Either can be linked to, as in MyST-Parser.
- `.class` goes into a `classes` field, written on the element itself, and left
  out of the `.ast` when empty. An inline literal with a class is an
  `InlineNode::Code`, which has the field for `.. role:: name(code)`.
- A key that an option of the node expresses sets that option: `language` on a
  literal, `lineno-start` and `emphasize-lines` on a code block, `width`,
  `height` and `align` on an image, `start` and `style` on a list,
  `attribution` on a quote.
- Above a block, `myst/block_attributes.rs` sets them on the node that the block
  became, so that the lowering of each kind of block need not know of them. The
  classes of a heading are on its `<h2>`, for the page has no element for a section.
- Anything else is reported as `attribute.unused`, and a value that the option does
  not take as `attribute.invalid-value`. MyST-Parser leaves out most of it without a
  word.

Attributes cannot make a page do more than its links and images do. Only what an
element asks for by name reaches the page, so an `onclick=` or `style=` never does,
nor does an `href=` or `src=` replace the address that was judged. Every value is
escaped. An author who wants a handler writes HTML, which stands in the page as it
is anyway: this is no protection from the author, but keeps a page free of what
nobody expects of such a short notation, as when its text comes from elsewhere.

Raw HTML is not checked or cleaned, as in MyST-Parser: the authors of a site
are trusted. It is left out of titles, labels and other plain text, where a
`<br>` is a space, as a hard line break is.

`html_image` and `html_admonition` make an image and an admonition of the HTML for
them, the same nodes as `![]()` and `{admonition}`, so that the `images` attribute is
checked. The HTML is read by a tokenizer that knows quotes, comments and elements
like `<script>`, in one pass. It converts a piece of HTML only if that holds nothing
else.

An `<a>` in raw HTML is the author's own, so it is written even inside a link.
Only the link rinx adds itself gives way: a heading that holds an `<a>` gets no
link back to the `.. contents::`.

### 8. Document names

`SourceFormat` in `rinx_ast` answers both questions about a path: which format
it has, and what its docname is. It replaces the `.rst` checks spread over
`toctree`, `analyzer`, `renderer` and `lsp`.

- The project knows a document by its logical path, which ends in the canonical
  suffix of its format: `.rst` or `.md`. Under Bazel that is the file's own
  suffix, which the rules must stop stripping. The language server maps the
  suffixes of a project's `source_suffix` to a format, so with
  `{'.txt': 'markdown'}` the file `intro.txt` is `intro.md`. Today it names
  every document `.rst`.
- A docname is resolved against the known documents instead of by appending
  `.rst`. A toctree entry or a `:doc:` may name either format. An entry written
  with a suffix (`intro.md`) names that document, and a glob with one
  (`api/*.md`) matches documents of that format. The lookup tries the name as
  written and then once per format, so it costs the same in a project of any
  size. A docname stays a plain string: it lives only between the path it is
  taken from and the lookup or message it is used in, so a type of its own
  would guard nothing.
- `a.rst` beside `a.md` is an error naming both files, since both would write
  `a.html`. `library.bzl` calls `fail()`; Bazel would only complain about two
  actions with one output. The index phase refuses a pair from two libraries or
  from a build without Bazel (`document.duplicate-name`), whatever a `noqa`
  says. In the language server it is an error on both documents, and so is a pair
  in one format, such as `a.rst` beside `a.txt`, of which only the first is
  read. There a link to `a` leads to `a.rst`, so that the one mistake is not also
  reported at every link.

### 9. Links

What a destination means is split between the phases by what each can know. The
parser sees only the text: it does no I/O, and nothing about other files may
enter the `.ast`, which would then change when they do. The renderer has the
index.

**The parser** classifies, in MyST-Parser's order (`render_link`):

| Destination | Becomes |
|---|---|
| any, with `all_links_external` or the class `external` | `Hyperlink` |
| `#name` | `MarkdownLink`, a name |
| a scheme in `url_schemes` (`http`, `https`, `mailto`, `ftp`) | `Hyperlink` |
| `inv:key:domain:type#name` | `MarkdownLink`, an inventory filter |
| `path:file` | `MarkdownLink`, a file |
| `project:#name`, `project:page.md#name` | `MarkdownLink`, a name or a document |
| `<scheme:…>` with any other scheme | `Hyperlink` |
| anything else | `MarkdownLink`, a path |

**The index** gains three things. As with inventories, it keeps only what the
documents write, so a site without Markdown has the same index as before.

- *Slugs*: the slug, id and title of each heading of a Markdown document that
  has a slug.
- *Section ids*, of documents in either format, are already in
  `document_outlines`, except that of a lone title heading. It is added for
  each document that a Markdown link names with a fragment.
- *Files*: which declared downloads a Markdown path names. `rinx index` gets
  the paths of the declared downloads in a flag, never their contents, so
  editing a file does not index the site again. A project without a manifest
  declares none; there the language server supplies the files on disk.

The pruning of the inventories has to keep whatever an `inv:` filter matches,
wildcards included.

**The renderer** resolves, through `ReferenceResolver`, so hover and
go-to-definition agree with the page:

- *A name*: an explicit target of this page, a heading slug of this page, then
  whatever `:any:` finds in the project and the inventories, last a section id
  of this page.
- *A document*: the document, by its path with the suffix. A fragment is a slug
  of it, a section id of it, or a label in it.
- *A path*: a document as above; else a declared download file; else, taken
  whole, whatever `:any:` finds (`[](label)`, `[](page)` without a suffix).
- *A file*: a download. `validate_assets` checks that it is declared, as it
  does for `:download:`.
- *An inventory filter*: the one URL its matches have. Several matches with the
  same URL count as one. With different URLs the link resolves to nothing, and
  the message names the candidates as `inv:key:domain:type#name`.

What `:any:` finds is decided by the code of `:any:`, inventories included:
there the first listing wins, without a report.

A link without text shows the title of what it reaches. One that resolves
nowhere is reported. A path or `#name` then links to the destination as
written; `project:`, `path:` and `inv:`, which no browser can follow, leave
only the text. For a path that names no document, the message mentions
`downloads`.

No link or image leads to a script, a local file or a page made of data, however
that is written. The grammar judges a destination as markdown-it does, by how it
starts. That is not enough once percent-encoding is undone: browsers drop tabs
and line endings anywhere in an address, and control characters and spaces around
it, so `java%09script:` decoded is a script. Hence an address that Markdown writes
reaches a page only as a `LinkAddress`, whose constructor encodes it and judges
the result; a link that has none keeps only its text. The type is in `rinx_ast`,
since the `.ast` holds such addresses too and judges them when it is read. So the
renderer need not know the grammar. Directives, roles and raw HTML are not
covered: `:target: javascript:…` is what the author wrote, in either format and
with Sphinx.

A reference inside a link's text shows its title and is reported when it leads
nowhere, but is no link of its own: the outer one stays. One that leads nowhere
is still marked as broken, in a `<span class="broken-link">`. MyST-Parser writes
an `<a>` inside the other, which HTML forbids and browsers take apart. Whatever
renders inline content writes its links through the renderer's `link.rs`, which
knows whether one is open.

Slugs follow `slugs.py`, with its three presets. They are computed while
parsing, from the heading's text before smart typography, and numbered within
the document. Text and code count, in emphasis and links as well, but no role,
image or HTML; a line ending gives nothing, not even a space. A slug is an
additional id beside the section's own, unless the page already has an element
with that id.
`heading_anchors_html_ids = false` leaves the slug out of the page, and links
go to the section's id, or to that of a rubric.

### 10. Configuration

`rinx_parser.toml` gets a `[myst]` table. Its keys are MyST-Parser's names
without `myst_`. The defaults are MyST-Parser's, so all optional syntax is off.
An unknown key, and every field or extension marked *refused* below, is an
error when the file is loaded, naming the key and the reason. Ignoring one
would change what a page says without a word.

Some of the settings only affect HTML and could live in `rinx.toml`. They stay
together because a document may override them in its front matter, under
`myst:`, which only the parser reads. `heading_slug_func` is the exception, as
in MyST-Parser. A wrong value in front matter is a diagnostic, not an error.

The number is the roadmap step that added the field. What is refused will stay so,
for the reason given.

| Field | Support |
|---|---|
| `enable_extensions` | 14, the extensions below |
| `disable_syntax` | 14; the names of the ported rules |
| `all_links_external` | 12 |
| `links_external_new_tab` | 17 |
| `url_schemes` | 17; the default schemes from 12. `javascript`, `vbscript`, `data` and `file` are refused also when listed, in any case |
| `fence_as_directive` | 17 |
| `number_code_blocks` | 14 |
| `title_to_header` | 14 |
| `heading_anchors` | 12 |
| `heading_slug_func` | 12, the presets `docutils`, `github`, `gitlab`. A Python import path is refused: rinx runs no Python |
| `heading_anchors_html_ids` | 12 |
| `substitutions`, `sub_delimiters` | 16 |
| `linkify_fuzzy_links` | 16 |
| `dmath_allow_labels`, `dmath_allow_space`, `dmath_allow_digits`, `dmath_double_inline` | 15 |
| `enable_checkboxes` | 14 |
| `strikethrough_single_tilde` | 14 |
| `colon_fence_exact_match` | 14 |
| `commonmark_only`, `gfm_only` | refused: without directives and roles a page cannot use rinx |
| `ref_domains` | refused: rinx has four domains, and an ambiguous link is reported with the roles that settle it |
| `html_meta` | refused: rinx has no `.. meta::` either |
| `footnote_sort`, `footnote_transition` | refused, with footnotes (#708) |
| `words_per_minute` | refused: rinx counts no words |
| `update_mathjax`, `mathjax_classes` | refused: math is MathML, without MathJax (ADR-004) |
| `suppress_warnings` | refused: MyST-Parser reads it only without Sphinx; use `% noqa:` |
| `highlight_code_blocks`, `inventories` | refused: read only without Sphinx, where rinx has settings of its own |

| Extension | Support |
|---|---|
| `alert`, `colon_fence`, `deflist`, `strikethrough`, `tasklist` | 14 |
| `amsmath`, `dollarmath` | 15 |
| `gfm_autolink`, `linkify`, `replacements`, `smartquotes`, `substitution` | 16 |
| `attrs_block`, `attrs_inline`, `html_admonition`, `html_image` | 17 |
| `attrs_image` | 17, for images alone. MyST-Parser says to use `attrs_inline` instead |
| `fieldlist` | refused: rinx reads no field lists outside a document's head (#709) |
| `section_ref` | refused: not implemented. It needs a rule of the grammar for `§1.2`, a node, the numbers of the page's sections beside those of `sectnum`, and a diagnostic for a number without a section |

rinx's own `smartquotes` setting applies to `.md` as well: Sphinx sets quotes
and dashes in every document, whether or not the MyST extension of that name is
on. The extensions `smartquotes` and `replacements` are rules of the syntax and
come first. What they set is a character like any other then, which Sphinx's
quotes leave alone, so nothing is quoted twice. A quote the extension finds no
partner for is still straight, and Sphinx's set it.

**Which endings make a link.** Without a scheme, `linkify` knows an address by the
end of its host. linkify-it-py contains the full list of top-level domains, but
uses it only when told to, and MyST-Parser does not. What applies is its short
default: seventeen common endings, `рф`, those of two letters assigned to
countries, and `xn--…`. rinx has the same as a constant in
`crates/markdown/src/linkify/host.rs`. The full list would need updates, and
would link more file names: `.zip`, `.sh` and `.py` are domains, of which the
short list has the last two already.

A Markdown file that is no document shows no diagnostics in the language
server: one outside every project, one that the project leaves out, and any in a
Sphinx project without `myst_parser`. A README is written for another reader. An
`.rst` file is checked in any case.

`rinx init` and the language server read `myst_*` from `conf.py`. There a
refused field is reported and left out rather than failing, unless it has
MyST-Parser's default, where nothing is lost. A `rinx_parser.toml` beside it
decides instead, and nothing is said of these settings any more.

`myst_nb` counts as MyST-Parser, which it extends: it reads `.md` files as MyST
Markdown with the same settings. That rinx runs no code cells and reads no
notebooks is one finding on `extensions`.

A project may add `myst_parser` to `extensions` in code that rinx does not run.
Its Markdown is then not read, which is reported: rinx does not guess that the
code runs.

**Substitutions.** `{{ … }}` is an expression, whose value the parser reads as
Markdown in its place. `rinx_template` evaluates it (`ExpressionEvaluator`), with
the MiniJinja that renders templates, and the parser does the rest
(`myst/substitutions.rs`).

- A value keeps the type it has in TOML or YAML. The text of the result is what
  Python's `str()` writes: `True`, `1e+20`, `[1, 'a']`. Within an expression, in
  `x ~ y` or `x | string`, MiniJinja writes the text, which differs for a few
  numbers (deviation 52). A date is an object with `strftime`, `year` and so on.
  The methods of Python's texts, lists and mappings come from
  `minijinja-contrib` (Apache-2.0, `pycompat`).
- MyST-Parser gives the expression Sphinx's whole environment as `env`. rinx has
  no such thing while it parses one page: `env.docname` and `env.metadata` of the
  page itself are there, anything else is reported by name.
- The page's values are added to the library's. The key `substitutions` beside
  `myst` works, and is reported as deprecated, as by MyST-Parser.
- A value is written elsewhere than it is read, or in no file. Everything about
  it, a mistake in it, a link that leads nowhere, is therefore reported at the
  `{{ … }}` of the page, and an editor sees no markup there. A pinned `Origin`
  does this, as for generated cells.
- A substitution is a level of nesting, for blocks and markup alike, and uses the
  budget of 16 MiB and the codes that RST's substitutions have. A value that is
  used while it is replaced is `substitution.circular-reference`.
- An expression is the author's own, but must not stop an editor: opening
  somebody else's page evaluates it. MiniJinja's fuel, which since 3.1 pays for
  memory and the work of operators and filters, is limited to 4 MB, and an
  expression to 1,000 characters, since a syntax tree that deep fits on the
  stack of a thread. Fuel does not see a value that stands in a list many times:
  `x ~ [y] * 10**8` writes out all of it before it pays. An expression has few
  ways to such a list. So `*` refuses lists, and `map`, `batch`, `slice` and
  `format` pay for each use of a value (`expression_limits.rs`).
- What an expression gave is kept, also that it has no value, and counts for
  the 16 MiB: a value with its length and 4 KiB, a failure with 64 KiB. So a page
  of many expensive expressions ends as well.

### 11. What else differs from RST

- **`rst_prolog` and `rst_epilog` do not apply to `.md`.** Sphinx adds them in
  `RSTParser.decorate`, which MyST-Parser does not go through. They do not
  reach an `{eval-rst}` either.
- **`% noqa: code`** is `.. noqa: code`: same codes, same scope, the next
  block, or the link definition directly below, which is no block. MyST-Parser
  joins adjacent comment lines into one; each is read on its own here. An HTML
  comment suppresses nothing: it is raw HTML, which the page keeps.
- **There is no default role.** Single backquotes are code. `default_role`
  affects only `{eval-rst}`.
- **What rinx lacks in RST it lacks here.** A footnote is recognised, since
  MyST always enables it, then shown as written and reported (#708). An unknown
  directive or role (`{raw}` (#710), `{only}`, `{kbd}`) is reported as in RST.

### 12. Deliberate deviations from MyST-Parser

1. `:parser:` on an `{include}` is honoured. MyST-Parser accepts it and reads
   the file as Markdown regardless.
2. A substitution defined in an `{eval-rst}` can be used, there and in later
   ones. MyST-Parser reports it as undefined even in the block defining it.
3. A heading in a domain object's content stays there, as in RST. MyST-Parser
   takes the section out of the object and puts it where its count of `#`
   belongs among the sections open around it. So toctrees and `{contents}` list
   it there, but not in rinx, as in RST.
4. A fragment naming a section id that exists (`page.rst#section`, or a heading
   below the `heading_anchors` depth) resolves. MyST-Parser links it but warns,
   as it knows slugs only.
5. A name that is ambiguous within the project resolves to nothing, as with
   `:any:`, and so does an `inv:` filter matching several URLs. Both name the
   candidates. MyST-Parser takes the first and warns.
6. A link to a file needs the file declared in `downloads`; MyST-Parser looks
   at the disk. A path to an undeclared file is reported as a broken link,
   since the renderer cannot tell it from a typing error. So is a path above
   the source root, also to a file that is there (ADR-049).
7. A flag may have a value, as MyST-Parser allows, but one that says no
   (`:hidden: false`) is reported: the flag applies all the same.
8. `a.rst` beside `a.md` is an error. Sphinx warns and builds one of them.
9. An unresolved `project:`, `path:` or `inv:` link always leaves its text.
   MyST-Parser does so for `project:missing.md`, but drops the text of an
   `inv:` link and gives `project:missing` a link to `project:missing`.
10. A backslash the author wrote stays: ``{sup}`a\-b` `` shows `a\-b`, and so
    does `a\\-b` in ordinary text. MyST-Parser drops one before `"`, `'`, `.`,
    `-`, `` ` `` and another backslash, since docutils' smart quotes read it as
    an RST escape.
11. An image has the title the author gave it. Sphinx's HTML writer drops it.
12. Smart quotes look past raw HTML: `<b>"x"</b>` gives “x”. Sphinx takes the
    `>` for the character before the quote and gives ”x”. Nor does a line
    ending end the text a quote is set in, as in RST: it matters only for a
    quote standing alone.
13. An address in an autolink is shown as written. Sphinx sets dashes in it, so
    `<https://example.org/a--b>` shows an address that does not exist.
14. The path of an image is taken as written: `![a](<my image.png>)` shows that
    file. MyST-Parser percent-encodes it, and Sphinx looks for `my%20image.png`.
15. An image's `alt` holds the text in backticks too, and a space for each line
    ending. MyST-Parser leaves out the first and joins the lines.
16. `![a]()` is shown as written and reported. Sphinx writes an `<img>` without
    a source and reports the unreadable file.
17. What MyST-Parser drops or refuses without a word is reported: cells for which
    a table has no column, and a destination no link may lead to.
18. A transition in a quote or a list is not reported, as in RST. docutils calls
    it an error there, and draws it all the same.
19. An option's name may be in any case, as in RST, where docutils lowers it.
    MyST-Parser refuses `:Name:`.
20. Text beside the name of a directive without arguments ends a paragraph when
    options follow it. MyST-Parser lets that go on in the content below, and
    warns. rinx keeps the option lines as blank ones, so that each line of the
    content has the number it has in the source, by which problems are placed.
21. A block value (`|`, `>`) has no line ending at its end. MyST-Parser hands it
    over, which gives a CSV header an empty row, as further blank lines above
    the data of a `{csv-table}` do.
22. The content of a directive may start with `---`, below a blank line or the
    options. MyST-Parser takes that for front matter and drops all up to the next
    `---` without a word.
23. Front matter that is no YAML or no mapping is shown on the page, and so is a
    field that is too large. MyST-Parser leaves them out. Text beside the `---`
    above it, which it drops without a word, is shown and reported.
24. What only YAML 1.2 allows is read, such as `...` on the first line or a tab
    between two values. Sphinx reports a malformed document. The tags `!!binary`,
    `!!omap` and `!!pairs` are refused: a text is all a field can hold.
    The other way round, YAML 1.2 and `saphyr-parser` refuse some of what PyYAML
    reads: a quoted text, list or mapping that goes on at the start of a line
    (indenting the line helps), a comment right behind a `]` or `}` (`[a]#c`), an
    emoji written as two escapes (`"\ud83d\ude00"`), and a `?` with no name
    behind it. The page says so and shows the front matter.
25. The text of an `Abstract` is Markdown as that of an `abstract` is. MyST-Parser
    compares the names by case and docutils does not, so there it is code.
26. `[](<#my heading>)` does not find a heading by its text, only by its slug or
    id. MyST-Parser finds it when written in lower case, the name that docutils
    makes of the text.
27. A link to a label that has no title, in another document, shows the name.
    MyST-Parser reports it unless the link has a text.
28. A document that has no such place is linked to the destination as written
    and marked as broken. MyST-Parser links to `page.html#name` all the same.
29. The tooltip of an `inv:` link is that of any reference into an inventory,
    `(in Python v3.14)`. MyST-Parser writes `Python 3.14`.
30. A title is shown on a link to a file, where Sphinx drops it.
31. `:relative-images:` and `:relative-docs:` on an include within an included
    file count from the page, so the paths are right. MyST-Parser counts them
    from the file around, and has forgotten the outer ones when the text goes on
    behind the inner include. A link starting with `/` stays as it is, whatever
    `:relative-docs:` says.
32. A file that an included file includes is looked for in the folder of the file
    naming it, as docutils does and rinx does in RST. Sphinx looks in the folder
    of the page.
33. The field list at the head of an RST file in a Markdown page is left out, as
    front matter is, and so is the front matter of a Markdown file in an RST
    page. docutils shows it, or takes it for the page's when nothing stands
    above.
34. Of a list under `myst:` with a wrong name in it, the right ones apply.
    MyST-Parser reports the name and ignores the list. In the `rinx_parser.toml`
    a wrong name in `disable_syntax` is an error; MyST-Parser says nothing.
35. The settings under `myst:` in an included file have no effect, which is
    reported once for the file. MyST-Parser reads them in a file included with
    `:parser: myst` from reStructuredText, and passes over them in one included
    from Markdown without a word.
36. `number_code_blocks` takes a fence without a language for `default` where no
    `{highlight}` stands above it. Sphinx takes the project's
    `highlight_language`, which is in the `rinx.toml` that no parser sees.
37. A fence of colons that names no directive may start with `---`, as the
    content of a directive may (22).
38. Struck text is drawn without a warning. MyST-Parser says at each that only
    HTML shows it, which is all rinx writes, and the warning gets into the id of
    a heading and the navigation. Quotes at its start are set as in emphasis; for
    Sphinx it is raw HTML (12).
39. Whitespace beyond ASCII before and behind the line that closes `$$` takes
    nothing off the math. The plugin counts the length of the stripped line from
    the start of the one with the whitespace, and loses characters.
40. A link to an equation shows the text the author gave it: `[that](#euler)`.
    Sphinx replaces it with the number, as it does for `{any}`.
41. `$$x$$` within a text is a `<span>` in the paragraph. With
    `dmath_double_inline` MyST-Parser puts a block there, a `<div>` in a `<p>`,
    which browsers take out of it.
42. The id of a numbered environment of `amsmath` is `equation-0`, `equation-1`
    and so on. MyST-Parser makes a random one for each build. The page shows
    its number, one for the whole environment. LaTeX numbers each row, and
    Sphinx's page shows none, though Sphinx counts it.
43. Where markdown-it-py departs from CommonMark by a slip, rinx follows
    CommonMark. The plugin for front matter reads the `---` of `- a---` in a
    list item as its start, and `[a](1 (b)\[c]` loses a part of its text.
44. `smartquotes` leaves the quotes in the address of an autolink as written, for
    the reason of 13. MyST-Parser curls them.
45. `linkify` finds `example.org` in `example.org<br>`. markdown-it asks first
    whether the paragraph can have any address, and misses this one unless there
    is another.
46. `gfm_autolink` ends an address within open brackets at the next bracket.
    mdit-py-plugins knows by then whether the brackets are a link, whose text has
    no address, and otherwise reads up to the next space. They differ for
    `[www.example.org/a[1]]` without a link.
47. The description of an image shows the text of a substitution in it.
    MyST-Parser leaves it out.
48. A substitution in a paragraph or a cell that gives a directive ends the
    paragraph, and another follows it. MyST-Parser puts the directive into the
    `<p>`, which browsers end there as well. In a heading, a link or emphasis it
    is `substitution.misplaced-directive`; MyST-Parser writes HTML that is not
    valid.
49. A substitution that cannot be replaced is shown as written. MyST-Parser
    leaves it out with a warning.
50. Between the delimiters stands one expression. MyST-Parser puts it between
    braces and renders that as a template, so with other `sub_delimiters` a
    page could end the expression and write statements. rinx reports it.
51. `strftime` writes English names and knows only what does not depend on the
    machine. Python uses the language of the machine that builds.
52. An expression has the filters, tests and methods of MiniJinja, not all of
    Jinja's and Python's. One that is missing is
    `substitution.invalid-expression`. So are a list repeated with `*`, whole numbers
    beyond 128 bits, more than 1,000 characters, `debug()`, and `int` or `float` of a
    text that is no number, which is 0 in Jinja. What Jinja shows as a
    `<generator object …>` or `range(0, 3)` is a list, and a date in a list is
    `2026-03-01`, not `datetime.date(2026, 3, 1)`. In a part of an expression that
    is made a text, `1e20` has all of its digits, `1e-05` is `0.00001` and `nan` is
    `NaN`.
53. A link in the value of a substitution that stands in a link keeps only its
    text. MyST-Parser writes an `<a>` in an `<a>`, which HTML does not allow.
54. `sub_delimiters` work within a text whatever they are. markdown-it does not
    stop at every character, `|` for one, so MyST-Parser replaces `|| name ||`
    only alone on a line, or directly behind other markup.
55. With `sub_delimiters: ["$", "$"]` and `dollarmath`, `$$ w $$` alone on a line is
    a substitution. MyST-Parser reads a formula.
56. A value in quotation marks within attributes may go on over the end of a line.
    The plugin keeps only its first line.
57. A line with anything behind the `}` of its attributes, `{.a} b {.c}`, is a
    paragraph. The plugin takes the attributes and drops the rest.
58. The text of a link is read with its attributes. markdown-it looks for the end
    of the text without them, so the `]` in `` [`a`{b="]"}](/u) `` ends it there.
59. Attributes an element does not take, and those replaced by a later one, are
    reported. MyST-Parser does so for the values of `width`, `height`, `align` and
    `emphasize-lines` alone.
60. The id of a link to an address can be linked to. Sphinx does not find it.
61. The `title` of an image's attributes is shown, as that of the image is. That of a
    link can be written as `title`, not as `reftitle`, docutils' own name for it.
62. Attributes above a block that MyST-Parser gives none are reported: a transition,
    a formula, HTML, a comment, a label, an alert, a directive. So are those that no
    block follows. For a formula they do not become options, for it has a label.
63. A numbered list keeps its numbers when `style` names none docutils has, or one
    that cannot write the first number. Sphinx writes `start=…` as it stands, even if
    it is no number.
64. A wrong entry of `emphasize-lines` leaves out itself, as in a directive, and a
    `lineno-start` below 1 is reported. Sphinx leaves out all the lines for the
    former, and says nothing about the latter.
65. Attributes above the caption of a `{figure}`: the id is that of the figure, and a
    class is reported, where docutils drops both. A `(label)=` above it or the table of
    `{table}` does the same.
66. An `<img>` or `<div class="admonition">` is converted only as a whole element. One
    whose end is missing stays HTML: the end usually stands below a blank line, with
    Markdown between them. MyST-Parser ends the box at the blank line, and
    leaves a `</div>` over that closes something else of the page.
67. An `<img>` without `src` is reported and stays HTML, where MyST-Parser puts an
    error in its place. So does, without a report, one whose address no image of
    Markdown may have (`javascript:`).
68. Attributes of these two that have no effect are reported. The `id` counts, and
    the `title` of an `<img>`, which MyST-Parser leaves out. An empty title of an
    admonition is "Note", as no title is.
69. What an admonition in HTML holds is written otherwise than it is read, so all
    reports about it point at its opening tag. So do references and definitions in
    the editor, and a name used or defined in there cannot be renamed: the rename is
    refused, saying so, as it is for a use in what a `{{ substitution }}` inserts.
70. `url_schemes` takes no `javascript`, `vbscript`, `data` or `file`, in whatever
    case, and says so. In MyST-Parser listing one does nothing, as markdown-it
    takes no link to it, but a template such as `{{path}}` leads to one after all:
    `<ab:javascript:…>`. Here what a template gives is a `LinkAddress` like any
    other, encoded first and then judged, so no way of writing it gets past. Such
    a link is reported (`link.refused-destination`) and shown as written.
    Pictures in `data:` stay allowed, as without the setting.
71. Something under `url_schemes` that is no scheme, or a key other than `url`,
    `title` and `classes`, is reported. TOML has no `null`; `{}` says the same.
72. What the templates of `url_schemes` give counts towards what the links of a
    document may repeat (section 5), since each may take in a long address many
    times. Beyond it a link is reported and shown as written.
73. An attribute above a fence of `fence_as_directive` that an option in the fence
    replaces, or for which the directive has no option, is reported where it
    stands. MyST-Parser says nothing of the first.

## Alternatives considered

**An existing parser** (checked 2026-12-23):

- **`pulldown-cmark` 0.13.6** (MIT, maintained). Its grammar is fixed. Its
  `:::` containers know only the spoiler kind, and it cannot be given a rule
  for `(label)=`, `%` or `+++`. Cutting these out beforehand means finding
  block boundaries, which is the parser's job. Good to compare with, so it is
  a dev-dependency.
- **`markdown-it` 0.6.1** (MIT). A Rust port of the same original, and
  extensible, but its last commit is from July 2024. We would adopt it and
  still write every MyST rule.
- **`comrak`** (BSD-2-Clause) is outside the MIT or Apache-2.0 rule.
- **`markdown` 1.0** (MIT, last release April 2025) cannot be extended.

**Translating Markdown to RST text** and parsing that. Positions would be lost,
errors would quote text nobody wrote, and RST cannot express nested inline
markup.

**Lowering while reading**, without a tree. Link definitions would need a pass
of their own over the same block structure, and the CommonMark suite could
only test the result through the renderer.

**A syntax tree for RST too**, for symmetry. It would rewrite a parser that
works, for a tree that says little (section 1).

**Resolving links while parsing**, as MyST-Parser does with files. The parser
would read the directory, and a page's `.ast` would change when another file is
added.

**A YAML crate that gives values** (checked 2026-12-24). What reads front matter
has to give the types of YAML 1.1, the place of every value for a diagnostic,
and an alias without a copy of what it names.

- **`saphyr-parser` 0.4.1** (MIT or Apache-2.0, released November 2026) gives
  events with their places and leaves types and aliases to us. It does not
  recurse, and limits how deep `[` may nest. It is the one used: the types are
  a few hundred lines ported from PyYAML, and only the syntax can differ. It is
  young, with a dozen releases since October 2026, three of them breaking, so
  only `front_matter/compose.rs` uses it.
- **`saphyr`** and **`serde-saphyr`** give values with types of their own choice,
  after YAML 1.2, where `yes` is a text. An alias is copied out.
- **`granit-parser`**, beneath `serde-saphyr`, gives events as well, but is three
  times the code.
- **`yaml-rust2`**, which `saphyr` was forked from, says where an event starts
  but not where it ends, and gains nothing over the fork.
- **`serde_yaml`** is deprecated, and `serde_yaml_ng` had no release since 2024.
- **The reader of directive options** (`fence_block/yaml`) knows one level of
  `name: value`, no lists. MyST-Parser has two readers as well.

## Consequences

- Every directive and role works in `.md` when it works in `.rst`. A new one
  needs no Markdown code, and fails a test if it has no MyST spelling.
- The `.ast` of an RST document does not change for nested inline content, and
  neither does its HTML: content that is one text, all that RST writes in
  emphasis or a link, is stored as a string, and only other content as a list.
- The parser depends on `saphyr-parser` for front matter (see above), which
  brings `arraydeque`; `thiserror` was there.
- A project mixing formats can move one page at a time.
- MyST-Parser's own directive `{figure-md}` is in the registry of directives, and
  so works in RST too, where MyST-Parser refuses it. It makes the node that
  `{figure}` makes. Its content is read with `html_image` on, by
  `ParseCtx::with_html_images`.
- MyST-Parser's role `{sub-ref}` stays unknown (#838). It is docutils' `|name|`
  as a role, but in Markdown the only names it finds are `version`, `release`,
  `today`, `wordcount-words` and `wordcount-minutes`: a definition in an
  `{eval-rst}` does not reach it. rinx has none of the five. The parser does not
  know the version, a date would change the site with every build, and rinx
  counts no words.

### How parity is measured

1. **The twin test.** Driven by the registries, not by a list of its own: each
   directive, role, domain object, scope directive and entity directive is
   written in RST and in MyST, and must give the same AST, positions aside. It
   has no list of exceptions.
2. **The CommonMark suite.** Every example of the specification passes in
   `rinx_markdown`, through an HTML writer that exists only in the tests. The
   examples are CC-BY-SA, so they stay out of the published crate.
3. **MyST-Parser's fixtures.** Each passes, or is listed with a reason.
4. **Property tests and fuzzing.** The tree is compared with
   `pulldown-cmark`'s; no input may panic, and long pathological ones must
   parse in linear time.
5. **Two corpora in CI**: MyST-Parser's documentation, the reference dialect,
   and mystmd's. Each remaining warning is classified as mystmd-only,
   unsupported in RST too, or a filed issue.
6. **The build and the editor agree.** `lsp_parity.rs` and
   `ast_round_trip.rs` cover `.md` files.

## Amendment: the decision records are pages

These records are the pages of `docs/decisions/`, a library of its own, below
"Development" in the navigation. They stay ordinary Markdown for GitHub:

- A record links to another by its relative path, ending in `.md`, and to a
  source file or a note in `docs/dev/` by its URL on GitHub.
- The toctree of `index.md` gives each record a short name and ends in `*`, so a
  new record is on the site without being listed.
- The library's `rinx_parser.toml` leaves them out of the search
  (ADR-053, §7).

`docs/dev/` is not on the site.
