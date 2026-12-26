# Notes on `rinx_parser`

`parse(path, text, &ctx)` is the one entry point; it returns the `Document` and the `SourceMap` beside it. The crate performs no I/O: files are read through `ParseCtx`'s injected `ParseFileLoader`.

## Positions

- **Any code that dedents or re-slices lines before calling `parse_blocks` must rebase with `ctx.nested(line_offset, column_offset)`**, or every position inside that block is wrong by the amount trimmed. That is why helpers that trim return how much they trimmed.
- A construct's indented body is read through `blocks/indented_block.rs` (docutils' `get_indented` family), which dedents by the least indented line, never by the first, and rebases the context.
- Content with no source line (generated rows, imported needs) parses under `ctx.synthetic()` and reports positionless.
- Tabs are expanded (8 columns, or an include's `:tab-width:`) before a line is read, so parsers measure expanded columns and never see a tab, except in `rst_prolog`/`rst_epilog`. `ParseCtx::position` tells a column back in the file's characters: never compute a file column by adding to a `Span`'s. Editor code reading raw lines measures indentation with `indent_columns`.
- A Jinja-rendered source (`jinja = True`) moves lines and columns, so `ParseCtx::position` resolves every position through the `TemplateMap` last; it is not an offset and does not compose.

## Markdown

- A `.md` document is read by `rinx_markdown` and lowered in `myst/` (ADR-054). `parse_blocks` and `scan_inline_text` dispatch on `ParseCtx::format`; everything else is shared, so code that takes text out of a block hands it to the same functions in either format.
- One text's blocks are lowered by the methods of `Lowering`, spread over the files of `myst/`. Its context never moves: the grammar's places are those of the whole text, whatever quote or list a block stands in, and `places.rs` is the one conversion to `rinx_ast`'s, which count from 1.
- A fence naming a directive is split by `directives/fence_block/`, a port of MyST-Parser's `parse_directive_text` and `options.py`, into the same `DirectiveInvocation` as an RST block. `{eval-rst}` is `parse_embedded_rst`, whose positions go through `EmbeddedText`.
- `tests/twins/` writes every directive and role in both formats and compares the documents. The halves in `generated.rs` and `generated_roles.rs` follow the specs; a new directive, domain object, scope directive or role also needs a sample in `tests/twins/samples/`, or the test fails.
- A message naming a directive spells it with `ParseCtx::directive`; a fixed text (an option's advice, a `content_hint`) names it bare. A refused role is quoted in its message as its source has it. The twin test fails on a `.. name::`, a `:role:` or a `.. noqa:` in Markdown.
- Every `Text` of a tree is read by `read_inlines`. What it reports goes through `MarkdownState::report`, since inline text is read where no `Diagnostics` is at hand.
- Front matter is read in two halves: `front_matter/` gives YAML the types PyYAML gives it, on top of the events of `saphyr-parser`, and `myst/front_matter.rs` makes the document's metadata of them. An alias shares its value (`Rc`), so ask `YamlValue::extent` before writing one out.
- What a Markdown text is read with is `ParseCtx::myst_config()`: the library's `[myst]` table, or the page's own under `myst:`, read by `myst/page_head.rs` before the text is lowered. Never ask `parser_config().myst`. A setting is one arm in `parser_config/myst/settings.rs`; what is not supported stands in `refused.rs` next to it, and nowhere else.
- A tab stays a character in Markdown, and `rst_prolog`/`rst_epilog` are not added.
- What an include says about the headings and paths of a file is `ParseCtx::markdown_inclusion`, applied where headings, images and links are lowered, so the `.ast` holds what the page would have written. A new place that lowers a path must ask it, and what it adds counts against the document's budget (`MarkdownState::spend_on_path`). An option of Markdown alone is declared with `in Markdown` in its row.

## Nesting

- Every nested block is read through `parse_blocks`, whose check of `ParseCtx`'s nesting (`nesting.rs`) is the only thing keeping this and every later phase, which recurse over the tree, from overflowing the stack. A tree built without it (a line block's lines) asks `ParseCtx::nesting_left`. A new container joins `CONSTRUCTS` in `crates/worker/tests/integration/nesting_depth.rs`.

## Directives and roles

- Every directive with a fixed name has a `DirectiveSpec` beside its parser, listed in `directives/spec/registry.rs`'s `DIRECTIVES` with its interpreter; `directives/rst_block/reader.rs` is the one reader splitting a reStructuredText block into arguments, options and content (ported from docutils). Never split a block by hand.
- Only `directives/rst_block/` and `directives/fence_block/` know how a directive is written. A reader of any syntax asks `resolve_directive` what the name means, splits its block by the spec `with_spec` hands it, has `invoke_directive` (`shape.rs`) check it into a `DirectiveInvocation`, passes that to `interpret_directive` and records where the nodes were written with `record_where_written`. A substitution definition is read there too; `directives/substitution/` interprets the directive it embeds. An interpreter reads the invocation only: it never looks at the source, and takes an option's position from its `OptionLine`, never by counting the characters of `:name:`.
- Options are declared with `directive_options!`, one row per option, generating the enum the parser matches with no `_` arm, so an option listed but not read (or read but not listed) fails to compile. An option the reference implementation takes but this build does not is a `_ =>` row with advice (`directive.unsupported-option`); a row can name a type its value is parsed into, so interpreters never see a bad value.
- Roles work the same way: a `RoleSpec` beside each handler, one `ROLES` list pairing each spec with what its names mean. Whatever syntax a role is written in, its reader builds a `RoleInvocation` (name, text, source) and calls `handle_role`; a handler never sees the markup.
- A role's text is a `MarkedText`, in which only an RST escape is marked, so nodes are built alike from text with and without escapes. `unescape_node` removes the markers from every finished node; only a handler that interprets the text (a number, an index entry) unescapes it earlier.
- An unknown directive becomes `Directive::Unknown` and its body is not parsed; a recognized one whose content must be refused becomes `Directive::Malformed`. Both keep the block as written in `source`, which their visible error blocks show; build them through `error_node.rs`, which takes the indentation of the place off it, so that moving a directive up or down changes nothing (tabs are expanded by column, so another indentation can).
- A directive that splices several nodes into the enclosing block (`.. include::`, `.. if-builder::`, `.. needimport::`) parses under `DirectiveInvocation::spliced_content`, so headings, targets and toctrees inside it belong to the document. Don't wrap spliced content in a container node.
- **A new container directive needs an arm in every traversal that walks block content** (`ast`'s `for_each_child`, through which `walk_nodes`, the analyzer's `index_nodes` and the parser's `assign_index_ids` descend, and `for_each_inline_list`; `renderer`'s `render_nodes`), or targets written inside it silently vanish. Parse its body under `ctx.nested(...)`. An unreadable option never costs the container, and a misplaced child is reported and kept.
- Directives from extensions (sphinx-design, sphinx-needs, sphinx-simplepdf) are always available, since there is no `extensions =` config. Where we name a construct ourselves (`.. entity-table::`), the sphinx-needs name is an alias, with one node recording which was written.
