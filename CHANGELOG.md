# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Before 1.0, a minor version bump may change the Bazel rules and the CLI in
incompatible ways.

## [Unreleased]

### Added

- A `rinx_site` can include the library of another Bazel module, as
  `deps = ["@extdocs//:docs"]`. Its pages are published below
  `_external/extdocs/`, and a path in its documents starts in its own
  repository, so the library builds the same in both places. A path names a
  file of another module as `extdocs:/guide`, in every construct that takes one
  and from either module. Before, a toctree
  in such a library failed the build, and its pages were written outside the
  site. Warnings name its files where Bazel has them, and the guide shows how to
  open these paths.
- Every `rinx_library` has a `namespace` for its labels, glossary terms, domain objects,
  options and equations, by default the name of its module, so a site and a module it
  includes can define the same name. From another namespace, it has the namespace
  in front: `` :ref:`extdocs:installation` ``, `` :py:func:`extdocs:setup.run` `` or
  `[](#extdocs:installation)`, as for an inventory. All roles, `:external:` and `inv:` links
  take it, and
  `` :external+extdocs:doc:`guide` `` names a page of the module. A name of a type listed in
  `unprefixed_types` needs no prefix and may then be defined only once in the site.
  `objects.inv` lists a name that several namespaces have with its prefix, but for that of
  the site's own module. The module index shows the namespaces of two modules with one name.
  In the editor, completion offers the names of other namespaces as they have to be written, and a
  rename changes the uses in all namespaces.
- `bazel build //docs:site --output_groups=+warnings` writes every warning of a
  site to `<name>.warnings.txt`, also those Bazel does not print again because
  nothing changed.
- Documents in MyST Markdown: `rinx_library` takes `.md` files in `srcs`, beside
  `.rst` ones. All of CommonMark, tables, comments and raw HTML work, and these
  pages are in the toctrees, the navigation and the search of the site.
  They can be Jinja templates, and hold doctests, diagrams and entities.
  Every directive rinx knows works in a fence such as ```` ```{note} ````, with
  its options as `:name: value` or in a YAML block, and `{eval-rst}` holds
  reStructuredText. So does every role, as `` {ref}`name` ``, and a
  `% noqa: code` comment suppresses diagnostics as `.. noqa: code` does. Front
  matter holds the settings of a page, such as `orphan: true`, and `(name)=` labels what
  follows it. Links lead to pages, headings, labels, declared `downloads` and into
  inventories: `[](page.md#heading)`, `[](#label)`, `<path:file.txt>`,
  `<inv:python#dict>`. `{include}` has MyST-Parser's `:heading-offset:`,
  `:relative-images:` and `:relative-docs:`. The `[myst]` table of a `rinx_parser.toml` takes
  MyST-Parser's `heading_anchors`, `heading_slug_func`,
  `heading_anchors_html_ids`, `all_links_external`, `links_external_new_tab`,
  `url_schemes` (`wiki = "https://wiki.example.org/{{path}}"`), `fence_as_directive`,
  `disable_syntax`,
  `number_code_blocks` and `title_to_header`, and a page sets its own under `myst:`
  in its front matter. `enable_extensions` turns on `alert` (`> [!NOTE]`),
  `colon_fence` (`:::{note}`, with `colon_fence_exact_match`), `deflist`,
  `strikethrough` (`~~old~~`, with `strikethrough_single_tilde`), `tasklist`
  (`- [ ] todo`, with `enable_checkboxes`, the box named by the task's text for
  screen readers), `dollarmath` (`$x^2$` and
  `$$x^2$$ (label)`, with the `dmath_*` settings), `amsmath`
  (`\begin{align}` without a fence), `replacements` (`(c)`, `+-`, `...`),
  `smartquotes`, and `linkify` (with `linkify_fuzzy_links`) and `gfm_autolink`,
  which link `https://example.org` and `example.org` without angle brackets.
  With `attrs_inline`, `[text]{#name .class}` and `![](a.png){width="50%"}` give texts,
  code, links and images a name, classes and options. With `html_image` and
  `html_admonition`, `<img>` and `<div class="admonition">` are read like their Markdown. With `attrs_block`, a line
  `{#name .class}` does the same for the block below it, and `{.glossary}` makes a
  list of definitions a glossary.
  `{figure-md}` makes a figure of an image written in Markdown and its caption.
  With `substitution`, `{{ name }}` stands for a value of `substitutions`, in the
  `[myst]` table or in the front matter, or for a Jinja expression using some.
- `:parser:` of `.. include::` and `{include}`, so that a page can include a file
  of the other format: `:parser: myst` or `:parser: rst`.
  `include.unknown-parser` reports a name that is neither.
- Every site has a search, as Sphinx sites do. `Ctrl+K` or `/` opens it on any
  page, and `search.html` lists all results. It finds pages, sections, glossary
  terms, API names, options, entities and index entries by name, and pages by
  their full text, with excerpts. The full text needs a web server; a site
  opened from disk is searched by name only. A page starting with `:no-search:`
  or `:nosearch:` is left out, but for the objects it defines, and
  so is every page of a library whose `rinx_parser.toml` has `search = false`.
  `search = False` on `rinx_site` turns the search off.
- The language server reads the Markdown of a Sphinx project whose
  `extensions` have `myst_parser` or `myst_nb`: by its `myst_*` settings, and in the files its
  `source_suffix` says are Markdown. Two files that would be one page, such as
  `a.rst` beside `a.md` or `a.txt`, are an error on both until one is deleted or
  renamed, when the other becomes the page at once. A Markdown file outside
  every project, such as a README, shows no diagnostics. Both the server and
  `rinx init` say when Markdown is not read as `myst_parser` may be missing.
- The language server completes Markdown as it does reStructuredText: directives with
  their closing fence, options, roles and their targets, and also links,
  substitutions, front matter with the values of its settings, and the languages
  of code. In both formats it now
  completes the path of a file, such as that of `.. image::`, and the codes of a
  `noqa` comment.
- The language server renames labels, equations and entities in Markdown, writes
  `% noqa:` as a quick fix, folds Markdown's blocks and follows `{{ name }}` to its
  value in the front matter. In both formats a label may be renamed to a name with
  a colon, and a rename is refused that would make the text read differently or any
  link of the project lead somewhere else than before, or that would break a link
  written in raw HTML, such as `<a href="#label">`.
- The VS Code extension and the configurations for Neovim, Emacs and Helix take the
  Markdown of a project, with preview and scroll sync in VS Code. A README and any other
  Markdown outside a project stays as it was: it starts no server in VS Code, Neovim and
  Emacs, and has no rinx preview.
- `language` in `rinx.toml`, Sphinx's setting of that name: the `lang` of every
  page, also given to templates, and the language whose word forms the search
  knows. `rinx init --from-sphinx` and the language server take it from
  `conf.py`.
- `.. rubric::`, a heading that is no section and so may stand inside an
  admonition or a table cell, with Sphinx's `:heading-level:`.
- `:class:` and `:name:` of admonitions and `.. seealso::`. A kind as class, such as
  `:class: tip` on `.. admonition::`, colours the box, and `dropdown` folds the text
  of any admonition but `.. seealso::`.
- `.. rst-example::`, sphinx-immaterial's directive showing a piece of
  reStructuredText as its source and as what it renders to, also under
  sphinx-toolbox's name `.. rest-example::`, and `.. myst-example::` for Markdown.
  `.. markup-example::` holds one of each and shows them in tabs, with the result once
  below. It warns when the two give different results. Choosing a format switches all
  examples and is remembered; a custom template has to load `tabs.script` for that.
- `list.bullet-no-blank-line`, `list.option-no-blank-line`,
  `list.definition-no-blank-line` and `list.field-no-blank-line` warn when a
  bullet, option, definition or field list ends without a blank line, as
  docutils does, and
  `table.grid.no-blank-line` and `table.simple.no-blank-line` when a table does;
  `explicit-markup.no-blank-line` and `literal-block.no-blank-line` do so for
  a directive, comment or target and for a literal block.
- `paragraph.unexpected-indentation` warns when an indented line directly
  follows the second or a later line of a paragraph.
- Quoted literal blocks: unindented lines after a `::` that all start with
  the same punctuation character, such as `>`, are a literal block, as in
  docutils.
- `literal-block.expected` warns when a paragraph ending in `::` is followed
  by no literal block.
- A domain-object or `:option:` reference that misses only by case suggests
  the defined spelling: "did you mean 'PyObject_Malloc'?".
- `target.duplicate-name` also warns when one document defines an explicit
  target name twice — two labels, a label and a `:name:`, or one name given
  two URLs — at the later definition, as docutils does.
- A glossary term, equation label, domain object or entity id defined twice
  in one document is warned at the later definition
  (`glossary.duplicate-term`, `math.duplicate-label`,
  `object.duplicate-description`, `entity.duplicate-id`), as Sphinx does. As
  for a name two documents define, it defines nothing: references to it
  report `link.ambiguous-target` instead of linking the last definition, and
  the page writes its anchor `id` only once.
- Inline internal targets: ``_`text` `` shows its text and makes it a target,
  which `` `text`_ `` and a titled `:ref:` link to, as in docutils. It was shown
  as written, without a warning.
- `emphasis.unclosed`, `strong.unclosed`, `literal.unclosed`,
  `interpreted.unclosed`, `target.unclosed` and `substitution.unclosed` warn
  about a start-string no end-string closes (`*foo`, ``` ``foo ```, `|foo`), as
  docutils does. The text after it, and after any other inline construct, is
  read as if it started there, so `|*x*` and `*foo_` hold emphasis and a
  reference, and `*x*:sup:`2`` a role.
- `heading.no-blank-line` warns about a section title directly below the text of
  a paragraph, which docutils reads as text without a word.
- `include.conflicting-options` warns when two options of
  `.. literalinclude::` contradict each other, such as `:start-after:` and
  `:start-at:` or `:diff:` and `:lines:`, which Sphinx refuses, and when
  `.. include::` has both `:literal:` and `:code:`. The message names the option
  that is ignored. It replaces `literalinclude.lineno-match-unusable` for
  `:lineno-match:` with `:diff:`.
- `glossary.no-blank-line`, `glossary.separated-terms` and
  `glossary.definition-without-term` warn about a misformatted
  `.. glossary::`, as Sphinx does, and `glossary.dropped-markup` about a
  directive or target between its entries, which Sphinx drops without a word.
- The sidebar shows the `:caption:` of each toctree of the front page, as
  Sphinx's themes do. A template of your own gets the captions in `nav_groups`;
  `nav_tree` still holds all entries.

### Changed

- **Breaking:** an inventory can no longer have the name of a namespace in the site, which by
  default is the `name` in your own `MODULE.bazel`. The build fails and says so. Give the
  `rinx_inventory` another `inventory_name`, and write that in front of its targets.
- **Breaking:** a reference finds a target in one of the site's `inventories` only
  with the inventory's name in front, such as `` :py:class:`python:dict` ``, or if the
  site lists the target's type as `unprefixed_types` in its `rinx.toml`: a whole domain (`py`)
  or a single type (`std:label`). Nothing is listed by default. This applies to `:any:`
  and Markdown links such as `[](#dict)` too, while `:external:` and `inv:` work as
  before. The warning for a missing prefix has the target to write and the type to list. To
  get the former behavior back, write
  `unprefixed_types = ["c", "cpp", "js", "py", "rst", "std"]`, and add the domains that
  other extensions define. `rinx init --from-sphinx` writes the list of the project, with
  every type if it reads Markdown, and the language server follows
  `intersphinx_disabled_reftypes` for the roles of a Sphinx project.
- A `:py:class:`, `:func:`, `:term:` or `:option:` reference, and any other role that shows its
  target, no longer shows the inventory's name in front of it: `` :py:class:`python:dict` ``
  reads `dict`, as in Sphinx. A title you give stays as it is.
- The warning for a `:doc:` role whose page only an inventory has says to write
  `external:doc`.
- A file of another module is named `extdocs:/guide.txt`. The former
  `/external/extdocs+/guide.txt`, which has Bazel's name for the repository, fails
  the build, and the message has the path to write. It remains for a file of a
  repository that is no module, such as an `http_file`.
- `<tel:/12>` in Markdown, where one slash follows the scheme, is read as a path in a
  module `tel` and reported as `link.broken-markdown`, as `[a](tel:/12)` was before. To
  keep it an address, list the scheme in `url_schemes` under `[myst]`, beside `https`
  and the others in use, as the setting replaces those known without it.
- A path that leads above the source root, such as `.. include:: ../note.txt` in a page
  at the root of the workspace, fails the build, in every directive, role and Markdown
  link that names a file. Before, the `..` was dropped without a word, and the page got
  the file of that name in the root, if there was one. Move the file below the root and
  change the path in the document; a copy in the root alone no longer helps. Pictures
  and downloads are reported as `image.above-source-root` and
  `download.above-source-root`, and a plain Markdown link as `link.broken-markdown`.
  The language server reports the same and reads no such file, also in a Sphinx project
  not yet migrated, where the root is that of the enclosing Bazel workspace, or else the
  directory of the nearest `conf.py`; in a folder with neither, paths are followed on the
  disk. `rinx init --from-sphinx` names these files, pictures and
  downloads included, and its `outside-source-root` findings have no `build_path`
  any more.
- `.. needimport::` of a name in `[import_keys]` names that key and its path as written
  when the file cannot be used. A URL behind a key warns as `needimport.remote-source`,
  like a URL in the page, where it failed the build as an unreadable file before.
- `rinx` refuses a flag a subcommand does not know, a stray argument, a flag without its value and one given twice that takes effect only once, naming it and the closest known flag, instead of ignoring it.
- A directive that needs content and is written without any warns as
  `directive.missing-content`, as Sphinx refuses it: the admonitions, `..
  seealso::`, `.. grid::`, `.. code::`, `.. table::`, `.. list-table::` and a
  `replace` substitution. Most of them were drawn empty without a report. The code
  replaces `table.directive.no-content`, and `table.data.not-a-bullet-list` for
  an empty `.. list-table::`, so change a `.. noqa:` naming one of these.
- A `.. versionadded::` and its siblings are labelled as Sphinx does: "Added
  in version 1.2: " (it was "New in version 1.2:") starts the first paragraph
  of the text, and without text ends with a full stop. The label is a
  `span.versionmodified`, so a stylesheet for `.versionmodified-label` or
  `p.versionmodified` needs updating.
- As every site now has a search, some need a change. A site built on a platform
  other than Linux and macOS needs `search = False`, and so does one whose
  workspace has a `search.rst` or a directory `_search` of documents in its
  root, unless these are renamed. The label `search` now leads to the search
  page, so where a site documents something of that name, such as a function or
  a term, `` :any:`search` `` is ambiguous: write the role of what is meant,
  such as `:py:func:` or `:term:`.
- Straight quotes and apostrophes in prose become curly ones (`“Quoted” text,
  it’s here`), as Sphinx shows them by default. Hyperlinks and the titles of
  `:ref:`, `:doc:`, `:term:`, `:index:` and `:pep:` take part in smart
  typography too, dashes and ellipses included. The new `smartquotes = false`
  in a library's `rinx_parser.toml` turns all of it off, as in Sphinx; the
  language server and `rinx init` take it over from `conf.py`.
- The classes in `:class:` and options like it are spelled as docutils and
  sphinx-design spell them: in lower case, without accents, with one hyphen for each
  run of characters other than letters and digits, and with no digit or hyphen in
  front. `Foo_Bar` becomes `foo-bar`, `block--mod` becomes `block-mod`, `12a` becomes
  `a` and `é` becomes `e`, the last now also in `.. role::`. The same goes for `<img>` and `<div class="admonition">` in Markdown,
  while a class in braces stays as written. A stylesheet that names such a class as it
  was written has to change. A name with nothing left, such as `123`, is left out and
  reported. `.. needtable::` keeps its classes as written, as in sphinx-needs, and now
  takes commas and semicolons between them.
- MiniJinja 3.1 renders pages with `jinja = True` and the templates of pages,
  diagrams and entities. Its results are closer to Jinja2's: `2.5|round` is `2.0`
  (was `3.0`), `["b", "P"]|max` is `P` (was `b`), `"don't"|title` is `Don't` (was
  `Don'T`), `7 // -2` is `-4` (was `-3`), and a division by zero is an error. Lists
  are written as `['a']` (was `["a"]`) and tuples as `(1, 2)` (was `[1, 2]`). A
  tuple no longer equals a list, so `(1,) == [1]` is false (was true), and
  `true is number` is true (was false). A mapping keeps the order it is written in.
- The findings that `rinx init --from-sphinx` prints as JSON have other kinds:
  `unsupported-suffix` in place of `not-re-structured-text`, now once for each
  suffix, and `configuration` in place of `unread-setting` for what the language
  server reports in `conf.py`, too.
- The language server reads a Bazel site's manifest only when the rules that
  wrote it are of the same version as the server; update the two together.
- Domain-object and `:option:` references match the name's case exactly, as in
  Sphinx, so `` :c:func:`pyobject_malloc` `` no longer links to
  `PyObject_Malloc`.
- Domain-object anchors keep the name's case (`#py:class:pkg.Greeter`, was
  `#py:class:pkg.greeter`), so hand-written links to the old lowercase fragments
  no longer reach their object.
- The name of an `.. option::` ends at the first space or `=` also when it starts
  without a dash, as in Sphinx: `<file> ... <fileN>` is the option `<file>` at
  `#std:cmdoption:<file>` (was the whole line, no valid `id`), here and in
  `objects.inv`. So a result of the full-text search leads to it, not to the top
  of the page; a hand-written link to the old fragment no longer reaches it. Such an
  option no longer warns as `option.malformed-spec`. `--color[=WHEN]` is `--color`
  (was `--color[`). Two options of one program that differ only after the name, such
  as `<file> a` and `<file> b`, are now reported as `object.duplicate-description`,
  and a reference to either as `link.ambiguous-target`.
- `.. option::` separates names only at a comma with a space after it, as Sphinx
  does: `--mode={m1,m2}` no longer also describes an option `m2}`, and
  `-c,--compress` is one name; write `-c, --compress`.
- `:option:` takes a value after the name of an option of the current program:
  `` :option:`--color=auto` ``.
- The `id` of a label, a `:name:` or an equation is spelled as docutils and
  Sphinx spell it: `.. _My label:` is `#my-label` (was `#my label`, no valid
  `id`), `foo_bar` is `#foo-bar` and `3.4-changes` is `#changes`. `:ref:`,
  `name_`, `:eq:` and `objects.inv` follow; a hand-written link to an old
  fragment no longer reaches its place. Names made of lowercase letters, digits
  and single hyphens, starting with a letter, keep their `id`, except that one
  whose `id` another name of the page already has gets a number after it.
- A glossary term keeps its case in its `id` and in `objects.inv`, and its `id`
  is spelled as Sphinx spells it: `GIL` is listed as `GIL` at `#term-GIL` (was
  `gil` at `#term-gil`), and `>>>` is `#term-0`. A hand-written link to an old
  fragment no longer reaches its term. `:term:` takes the term spelled as
  written, else the one spelled so in another case, here and in other sites'
  inventories. So terms that differ only in case are no longer duplicates; a
  `:term:` that matches several of them only in another case reports
  `link.ambiguous-target`.
- Roles are found in one pass instead of one per role, so `rinx parse` takes
  about a third less time on CPython's documentation (4.1 s to 2.6 s for its 528
  documents). A paragraph with many roles glued to other markup
  (``*x*:sup:`2` ``) is no longer searched to its end at each of them: 500 lines
  of them take 16 ms instead of 1.4 s.
- The error block of a directive rinx does not know or cannot read quotes it as
  written, with its own indentation and spacing, instead of rebuilding it with
  three spaces.

### Removed

- `--parse-data` of `rinx init --from-sphinx`, which declared a copy of a file above
  the source root. Once the document names the copy, it is declared without.
- The diagnostic codes `table.grid.no-rows` and `table.grid.no-columns`, which
  no input could raise.

### Fixed

- The default theme no longer styles a definition list, option list or other
  list inside an object description, glossary or option list as the outer one,
  whose terms showed as signature boxes or glossary headings.
- A reference such as `` :py:func:`.run` `` or `` :any:`run` `` that finds only a name
  described twice is reported as `link.ambiguous-target`, not as broken
  (`link.broken-object`, `link.broken-any`); a `.. noqa:` for it needs the new code. An
  ambiguous `:any:` proposes `:eq:` for an equation, no longer a role that does not exist.
- `.. sourcecode::`, Sphinx's other name for `.. code-block::`, shows a code block instead
  of being reported as an unknown directive.
- `.. uml:: file.puml` draws the diagram in that file, as sphinxcontrib-plantuml does,
  instead of ignoring the file. The file must be in `parse_data`. One that cannot be
  read is reported as `uml.file-unreadable` and fails the build, also where the argument
  was meant as a title. An argument beside a diagram is reported as
  `uml.file-and-content`: that diagram is no longer drawn.
- A diagram with a name (`@startuml my-flow`) no longer fails the site build, and
  `:config:` applies to a diagram with a comment above its `@startuml`.
- The language server reports the problems of a page whose source another page shows with
  `.. literalinclude::`, or reads without including it. Before, it reported none. A
  README outside the project is left alone also when a page shows its source.
- The language server finds, follows, colours and renames a reference in the text of
  a `.. |name| replace::`, and finds and renames the label in an image's
  `:target: name_`. Before, a rename left both as they were, breaking the link. A
  broken reference in such a text is reported at its line, where `.. noqa:` reaches
  it.
- The cells of a `csv-table`, also those of its `:header:` and `:file:`, are now
  checked with file, line and column, so that `.. noqa:` before a table reaches those
  written on the page. In them, the language server hovers, follows, finds, colours
  and renames references. Before, a rename left them as they were, breaking the link.
- `` :target: `my label`_ `` of an image leads to the label `my label`, as in Sphinx,
  instead of being reported as broken.
- The language server finds and renames an entity id in a relation written over
  several lines, such as `implements: >` in Markdown or `:implements:` with more ids
  on the line below. An id that an escape of YAML writes is refused for that reason.
  In a file that an editor sends with its byte order mark, everything on the first
  line is found and edited where it stands. Before, a rename asked to save the file.
- The language server and `rinx init --from-sphinx` read a `conf.py` in the
  encoding Python would, by its byte order mark or coding cookie, and report one
  they cannot read (`conf.file-unreadable`) instead of silently using the default
  settings.
- One computed value, one computed key or a `**other` in `intersphinx_mapping`,
  `source_suffix`, `myst_url_schemes` or `myst_substitutions` of a `conf.py` no longer
  makes the language server and `rinx init --from-sphinx` drop the whole table: they
  use the entries they can read and report the others. A page that uses a substitution
  they cannot know shows it as written, and nothing calls it undefined. Nor does a
  computed key hide the roles that `extlinks` defines beside it.
- Nor does one computed item, a `*other` or a `+ OTHER` in a list, tuple or set of a
  `conf.py`, such as `extensions` or `exclude_patterns`, or one computed entry of a
  `needs_*` dict: the other items apply, and those that cannot be read are reported.
  Where not all of `extensions` can be read, `intersphinx_mapping`, `extlinks` and the
  `needs_*` settings apply although their extension is not seen. A need type, field or link
  whose name can be read is known whatever else is computed in its entry.
- `rinx init --from-sphinx --python` writes the same files on every run where `conf.py`
  has a set.
- A tuple or a set in `myst_substitutions`, or a `!!set` in front matter, is shown with
  Python's brackets instead of those of a list. Hovers and completion show values as
  the page does.
- `rinx init --from-sphinx` names, with its line, what it leaves out of `conf.py`: a
  setting that changes the site and that rinx does not have, such as `html_theme`, an
  extension that rinx does not know, and `setup()`. It said nothing of them.
  Nor did it name a file outside the directory of `conf.py` that a plain Markdown link
  leads to, such as `[License](../LICENSE.txt)`. Where `.txt` files are documents, it
  writes `rst_prolog` and `rst_epilog` without that suffix, so that Sphinx takes neither
  for a page.
- Where `conf.py` lies in a folder of a Bazel workspace, `rinx init --from-sphinx` finds
  images, downloads and links above that folder, such as `../images/a.png`, where the
  build looks for them. It gives the label to declare for each, instead of advice to copy
  the file. The language server shows these images in the preview and no longer calls
  such a link broken.
- `` :ref:`REQ_1` `` and `` :any:`REQ_1` `` show the title of the entity, or its id if it
  has none, as `` :entity:`REQ_1` `` does. They showed the id as it was written. An
  `objects.inv` lists the title too, so a reference from another site shows it.
- A page, image or download whose path holds `#`, `?` or `%`, such as
  `a#b 50%.rst`, is linked by an address that leads there, in the navigation,
  diagrams, the general index and `objects.inv` too. The addresses are
  percent-encoded as in Sphinx, which also writes a space as `%20` and `ü` as `%C3%BC`.
- The default theme no longer makes a whole page scroll sideways over one long
  line. On a phone the text column keeps the width of the screen, and a long
  word, URL, literal, glossary term, button label or inline formula wraps or
  scrolls on its own, and a figure or chart with a set width shrinks to fit.
- A table wider than the text column scrolls sideways on its own instead of
  taking the page with it. The default theme does so with a
  `<div class="table-wrapper">` around every table. With a `css =` of your own,
  add `.table-wrapper { overflow-x: auto; }`; a selector such as
  `.document > table` no longer matches. Printing wraps long code lines instead
  of cutting them off.
- The label of a `.. button-link::` no longer holds a link where a `|name|` in it
  stands for an image with a `:target:` or for text with a reference; both warn as
  `button-link.nested-reference`. A reference in a label shows the title it resolves
  to instead of its target, and one that leads nowhere is reported as broken, which
  fails a build with `strict_links`.
- The default theme indents the definitions of reStructuredText definition lists
  and the descriptions of `.. option::`, as it does the definition lists of
  Markdown pages.
- A page or section whose title shows no text, such as only an image without
  `:alt:`, no longer gives empty links in the sidebar, toctrees, the contents and
  references. A page goes by its document name (`guide/logo`), a section by its
  `id`, and a `:ref:` shows the label.
- The pages of a `.. toctree::` are listed and numbered where it stands among the
  sections of its page, as in Sphinx: those in section 1.1 count from 1.1.1, not
  after the last section. Several top-level titles of a page stand side by side, a
  page without a title leaves its place to the pages it lists, which were missing,
  and `:titlesonly:` keeps pages listed inside a section. `:numbered: 2` numbers no
  page below the second level, and `self` takes no number.
- With `numfig_secnum_depth` above 1, a figure in a section too deep for
  `:numbered:` takes its number from the section around it, as in Sphinx, not from
  the page.
- A heading in the content of a domain object, such as `.. py:class::`, has an `id`
  like any other, so references, links and the search lead to it. A later heading
  of the same title gets a number: `usage-1`. Toctrees and `.. contents::` list
  those in a `.. py:module::`, and the first may be the title of the page, as in
  Sphinx.
- A `!` in front of the text of `ref`, `term`, `option`, `eq` and entity roles shows
  that text without a link, as in Sphinx: `` :ref:`!later` ``. The link was reported as
  broken or, with a `<target>` that exists, led there and showed the `!`. `any` shows
  all of `` :any:`!text <target>` ``, not `text` only, and an escaped `\!` no longer
  has this effect in the roles of Python and C.
- An entity schema declaring a role, type or section whose name no document can
  write, such as a role `a b`, is refused. It was accepted, and the role showed
  as text wherever it was used.
- A role that refuses its text, such as `` `abc`:pep: ``, is shown as it is written.
  One after its text, or left out for the default role, was shown as
  `` :pep:`abc` ``.
- `.. default-role::` and the `default_role` of a `rinx_library` find an entity role
  the schema declares as `Title`, `T` or `Title-Reference`. Bare text was read as a
  title reference.
- A transition (`----`) directly below a section title is reported as
  `transition.at-document-start`, as in docutils. One directly below the `:orphan:`
  or other fields at the top of a page no longer is.
- A transition at the edge of an included file, a substitution, an `{eval-rst}`
  block, the content of a `py:module` or a page with an `rst_prolog` or
  `rst_epilog` is reported only where the page with all of these begins or ends
  there, or where it stands below a title or another transition, as in docutils.
- The tooltip of an entity's attribute that directives set differently names
  `entity-update` in no format's spelling. A page in Markdown showed that of
  reStructuredText.
- Completing the target of a role that is not closed yet leaves the text up to the
  next role or literal on the line. It was deleted.
- No roles or targets are offered in an ``` ``literal`` ``` that starts on a line above.
- The quick fix writing a `.. noqa:` for a finding inside a `.. figure::`,
  `.. table::`, `.. rst-example::` or `.. myst-example::` writes it above the
  directive. Inside, it took the place of the caption, made the table malformed or
  was shown in the example. In a file with Windows line endings it ends its lines
  with them.
- The language server and `rinx init` no longer warn about a setting of `conf.py`,
  such as `smartquotes`, that a `rinx_parser.toml` decides, and read a `conf.py`
  that starts with a byte order mark.
- A page that another page includes is no longer reported as
  `toctree.orphan-document`, as in Sphinx.
- Pages in no toctree are reported when `root_doc` names no page, such as when the
  front page is `docs/index.rst` and `rinx.toml` does not say so. The front page is
  reported with them until `root_doc` names it. A page marked `:orphan:` or included
  by another is no longer taken for a front page there: it gets no "previous" and
  "next" links, its toctrees are not in the sidebar, and its figures get no `numfig`
  number.
- A page that only an orphan or a cycle of toctrees lists is no longer said to be in
  no toctree, but in none that the navigation reaches.
- A pattern in a `.. toctree::` with `:glob:` no longer lists a page a second time
  that stands above it in the same toctree.
- A figure with `:align: center` has its picture in the middle, not only its caption.
- Many short expressions on a page with `jinja = True` no longer end the build or
  the language server, nor run without end: `''[::-1]`, `1 in [2] * 10**15` or a few
  thousand `|upper`. Most templates that need too much work or memory, or have too
  much nested in them, are reported instead, and `jinja.undefined-value` names what
  is undefined. So is a key to `format` with other than ASCII characters, as in
  `'%(é)s'|format(…)`, which ended the build too, also in the template of a page, a
  diagram or an entity.
- The template of a diagram, an entity or a page that needs too much work or memory
  is reported, such as nested loops over `range(9999)` or `'%9999999999999s'|format(1)`.
  Before, the build or the language server ran without end or ended.
- So is a filter in a template that would write out or compare far too much, such as
  `([[0] * 10**5] * 10**5)|upper`, or `sort` on a list that holds a long text many
  times. `sum` no longer adds up texts, as in Python; use `join`.
- On a page with `jinja = True`, `{% include %}` and its relatives find a file whose
  name stands on the next line or right behind the keyword.
- A `.. toctree::` inside another block, such as an admonition or a grid card,
  now counts for the sidebar, the page order, section numbers and the strict
  dependency check. Before, only its own list was shown.
- `:local:` on a `.. contents::` inside another block lists the section around
  it instead of the whole page.
- A section title that holds a link keeps it on a page with `.. contents::`,
  and does not lead back to the list, as in docutils. It was a link in a link
  before, which browsers take apart.
- A `:width:`, `:height:` or `:figwidth:` without a unit, such as `:width: 200`, counts
  in pixels, as with Sphinx. Browsers ignored it.
- An image or a `:download:` that names a directory fails the build, as a missing file
  does. It was accepted before and led nowhere.
- The text of a role splits into title and target as in Sphinx: at the first `<`
  that is not escaped, if a title stands before it and the `>` ends the text.
  `` :meth:`http_error_\<nnn\>` `` and `` :meth:`<protocol>_open` `` keep all of
  their text, and `` :ref:`<x>` `` is reported instead of making a link without a
  text. An entry `<x>` of a `.. toctree::`, or one with text behind the `>`, has no
  title either.
- A byte order mark at the start of a file is no text. It hid the `:orphan:` of a
  document and stood in its title.
- A `:filter:` of `.. needimport::` that cannot be read is reported at the
  character it breaks at, as for the other directives, not at the whole option.
- A diagnostic about an option whose value runs on over several lines underlines
  the option to its end in the editor, instead of stopping at a column past
  the end of its first line.
- The `:linenothreshold:` of `.. highlight::` also numbers the lines of `::`
  literal blocks and of the doctest directives, as in Sphinx.
- A quoted `.. csv-table::` cell after a space, as in `Quince, "one, two"`, is
  read as one cell, also across lines. CSV tables and the captions of drawn
  tables look like those of list tables, and `:align:` moves a drawn table.
- The default theme shows line blocks in the size and colour of other text,
  keeps the rows and columns of matrices and aligned equations apart, gives
  code that is a link the colour of a link, and wraps the caption below a figure
  with `:figwidth: image`.
- A `:ref:` to a diagram shows the diagram's caption instead of its label, as in
  sphinxcontrib-plantuml.
- The default theme draws a coloured `.. button-link::`'s label in a readable
  colour and its border on all sides, gives `hint`, `attention` and `error`
  admonitions a colour, and no longer draws a second box around the title of
  `.. deprecated::`. The icon and marker of a dark `.. dropdown::` bar take the
  title's colour, emphasis in an admonition's title keeps the spaces around
  it, and a long code line no longer widens the page.
- A section title's `id` and name, and the `id` of a `.. contents::`, are made
  of the title as it is written, as in Sphinx, not of what smart typography or a
  substitution shows: `` `a -- b`_ `` links to its section, `a--b` has the id
  `a-b` instead of `ab`, and `|x| guide` the id `x-guide`.
- The title of an `.. admonition::`, `.. table::`, `.. list-table::`,
  `.. csv-table::` or `.. contents::` and the `:caption:` of a code block or a
  `.. uml::` are inline markup, as in docutils and Sphinx, instead of being
  shown as written. A reference there is a link, is checked and renamed, and an
  anonymous one takes its target, so later ones no longer link to the wrong
  place. A broken reference in a `.. dropdown::` title is reported at its line.
- A term of a `.. glossary::` is inline markup, as in Sphinx, instead of being
  shown as written, and is named by its text without the markup:
  `` :term:`big term` `` finds `*big* term`, whose anchor is `term-big-term`. An
  index key (`term : key`) is no longer shown as part of the term. An anonymous
  reference in a `:sorted:` glossary takes its own target.
- The terms of a `.. glossary::` are listed in the general index, as main
  entries linking to the term, and an index key (`term : key`) is the heading a
  term is filed under, as in Sphinx.
- The general index files a term starting with a non-ASCII letter under that
  letter, without its accent, and one starting with `_` under `_`, as Sphinx
  does, instead of under "Symbols", and puts the main entries of a term first.
- A comment between the entries of a `.. glossary::` is no longer shown as a
  term, and a `.. noqa:` there covers the entry below it.
- Blocks nested several hundred levels deep no longer crash `rinx parse` or the
  language server, nor does a long chain of substitutions. Blocks past 32
  levels are reported as `block.depth-exceeded` and shown as written, and
  substitutions as `substitution.depth-exceeded`.
- A formula whose LaTeX nests thousands of levels deep, or defines a macro that
  does, no longer crashes the build or the language server. Past 32 levels it is
  reported as `math.invalid-latex` and shown as written.
- `\LaTeX` and `\TeX` in a formula draw the logos, and `\mbox`, `\hbox`,
  `\textnormal` and `\textup` set text, as in MathJax, instead of being reported
  as `math.invalid-latex`.
- Substitutions that each use the next one several times no longer fill the
  memory: past 16 MiB of inserted content a document's references are reported
  as `substitution.total-exceeded` and shown as written.
- A document with about 20 to 32 blocks inside each other builds. Before, it
  was parsed and then failed the build with "recursion limit exceeded".
- `.. include::` and `.. literalinclude::` search the end marker below the
  start marker, so one text may mark both ends, instead of refusing the
  selection. `.. literalinclude::`'s `:lines:` counts within the marked lines,
  as in Sphinx, and shows the lines there are when some are past the end.
- `.. include::` cuts the file at the very characters of `:start-after:` and
  `:end-before:`, as docutils does, keeping the text beside a marker on its
  line. With `:literal:` or `:code:` that shows the `..` of an `.. END`; write
  `:end-before: .. END`. `:start-line:` and `:end-line:` may be negative.
- A file may include another part of itself, or show itself with `:literal:` or
  `:code:`, as in docutils, instead of being refused as `include.cycle`. A
  document including all of itself no longer shows its text twice. Files
  included over and over are cut off with `include.total-exceeded`.
- `:start-after:` and `:end-before:` of `.. include::`, `:prepend:` and
  `:append:` of `.. literalinclude::` and `:header:` of `.. csv-table::` keep
  the line breaks of a value written over several lines, as docutils does, so
  a marker may span lines and a table have several header rows that way.
- `.. literalinclude::` keeps the selected lines' indentation unless
  `:dedent:` is given, and blank lines at their edges, as Sphinx does, so
  `:lineno-match:` numbers them right.
- `:start-after:`, `:end-before:`, `:start-at:`, `:end-at:`, `:prepend:` and
  `:append:` written without a value are reported and ignored. An empty
  `:start-after:` of `.. literalinclude::` used to drop the first line silently.
- `:emphasize-lines:` accepts open-ended ranges (`3-`, `-5`), as Sphinx does.
- The field list a document opens with is read whole, as in Sphinx: a field's
  body may stand below its marker, and blank lines may separate the fields, so
  neither appears on the page any more and an `:orphan:` after them counts. A
  leading `:abstract:` or `:dedication:` is no longer dropped but shown. It may
  stand below a comment, such as a licence header, a target, a substitution
  definition or another block that shows nothing, and in or below an
  `.. include::`.
- A field directly above a run of punctuation (`:a: b` over `=====`) is no
  longer read as a section title, as in docutils, and a field list ends at the
  first unindented line that is no field, instead of being joined to it.
- A grid table directly followed by text or an indented line ends at its bottom
  border and is kept, as in docutils. It used to be refused as a whole and shown
  as a paragraph.
- Grid and simple tables are measured in display columns, as in docutils: an East
  Asian wide character takes two and a combining character none, so a table that
  lines up on screen is read rather than refused. A simple table whose wide
  characters reach out of their column is reported.
- A simple table's border directly above a run of `-` is no longer read as a
  section title, nor is a line between two lone `-` or `|`.
- A title and its underline directly below the text of a paragraph belong to
  that paragraph, as in docutils, and no longer start a section. So does a `::`
  there, which introduces a literal block. An overlined title is measured with
  its indentation when its adornment is checked for being too short.
- An indented block after an empty comment (`..` followed by a blank line) is
  shown as the block quote it is, as in docutils, rather than dropped as the
  comment's text. In a figure's body, the text directly below a bare `..` is a
  comment and no longer shown as legend.
- An indented line directly below a paragraph's second or later line ends the
  paragraph, as in docutils: it is read as a block quote, with any list or
  directive in it, or as the literal block a `::` introduces. It used to be
  joined to the paragraph.
- The text after the version of a `.. versionchanged::` and its siblings is
  always one paragraph, as in Sphinx. Lines of it indented unevenly were read
  as a definition list, and it was lost when the version stood on the line
  below the marker.
- An indented block whose first line is indented further than a later one is
  read whole, dedented by its least indented line, as in docutils: a literal
  block, definition, block quote, glossary definition, entity section, or the
  body below a bullet or enumerator alone on its line. It used to end at the
  later line, or lose text there. A line-block line continues at any
  indentation.
- Directive, role and option names are matched in any letter case, as in
  docutils and Sphinx: `.. Note::`, ``` :PEP:`8` ```, `:Alt:`. So are the values
  `:collapsible: Open` and `:backlinks: None`. An `ignored_roles` entry differing
  from a role rinx implements only in case is therefore refused.
- A role may have any name docutils allows, such as `:a.b:`, `:é:` or
  `:2py:`: `.. role::` defines it, `ignored_roles` lists it, and an unknown one
  is reported rather than silently shown as text. A name ending in a joiner,
  as in ``` :s-:`x` ```, is text before interpreted text.
  ``:external+py:`x` ``, which names no role after the inventory, is reported
  right after other markup too.
- A `.. ` line is a directive only when a directive's name stands before its
  `::`, as in docutils, so `.. see std::vector` and `.. For example::` are
  comments and `.. _std::vector: https://…` is a target, rather than unknown
  directives. A substitution's name may hold `::` or `|`.
- `directive.unknown` asks "did you mean 'code-block'?" for a name that differs
  from a directive's only in blanks, punctuation or case, such as
  `.. code block::` or `.. code_block::`.
- A malformed substitution definition, such as `.. |name| some text` or
  `.. |name replace:: text`, is reported as `substitution.malformed` and shown
  on the page rather than silently dropped as a comment, as is one whose
  `replace` holds no text.
- A substitution definition's name may wrap over lines, its directive may stand
  on the line below, and the arguments of its `image` and `unicode` may continue
  there; before, all of these were silently lost.
- A `unicode` substitution keeps text that is no character code, so
  `.. |x| unicode:: BogusMegaCorp U+2122` shows "BogusMegaCorp™" rather than
  dropping the word with a warning, and reads its codes in any letter case
  (`u+2122`). A code naming no character is still reported, and now shown.
- An image inside a substitution definition reports `:align:` `left`, `center`
  and `right` as `image.invalid-align` rather than applying them, as docutils
  refuses them there.
- A hyperlink target or substitution definition after more than one space
  (`..  _name:`) is read rather than dropped as a comment.
- Diagrams on macOS are measured with the bundled DejaVu fonts, as on Linux,
  rather than with the host's, so a diagram no longer changes with the machine
  that builds it.
- A grid table's cells are found by tracing their borders, as in docutils, so
  a `|` or `+` in a cell's text, such as ``` ``a | b`` ```, no longer splits the
  cell or adds a column. A table whose first row holds only `|` characters is
  no longer read as a section title.
- A definition list ends at a line that opens another block, such as a
  directive, comment, target, list, line block or doctest, as in docutils. The
  line was read as the next term when an indented line followed it, so a
  `.. versionchanged::` or `.. index::` between two definitions was shown as
  text and had no effect.
- A doctest whose output is indented (`>>> f()` above `    1`) is a doctest
  block rather than a definition.
- A flag in a doctest directive's `:options:` that starts with a non-ASCII
  character, such as an em dash (`—ELLIPSIS`), is reported as
  `doctest.flag-missing-sign` rather than crashing the parser.
- A start-string between an opening and its matching closing bracket or
  quote, as in `"*"` or `(*)`, opens no inline markup, as in docutils, so
  `"*" and *a*` no longer emphasizes `" and *a`.
- The backquote ending a role's text or a phrase reference must be followed by
  whitespace or punctuation and not follow whitespace, as in docutils. So
  ``:sub:`2`s`` and `` `name`_s`` report `interpreted.unclosed` instead of
  closing inside a word, and a role's text may hold a backquote that closes
  nothing, such as an escaped one.
- A role or reference that is reported and shown as its source keeps the
  source's backslashes, as in docutils.
- An embedded URI ending in an underscore (`` `x <https://x.org/a_>`_ ``) is no
  longer read as the name of a target, and an email address given as a link's
  destination becomes a `mailto:` link, as in docutils.
- An explicit target's name ends at a colon followed by a blank, and may be
  escaped or backquoted, as in docutils: `.. _py:mod: url` names `py:mod`
  rather than `py`, so `py:mod_` links to it. `target.malformed` warns at a
  `.. _` line that is no target.
- A hyperlink target's name and destination may wrap onto indented lines, as
  in docutils, and an anonymous target may be written `__ https://…`. Before,
  the rest of a wrapped URI became a block quote, and the short form was shown
  as text.
- A target without a destination directly above another target leads where that
  one does, as in docutils: with `.. _a:` above `.. _b: https://…`, `a_` links
  the URL instead of its own place on the page, and `a` is no longer a label
  that `:ref:` or `objects.inv` knows.
- A label keeps the title and number of the section or figure below it when an
  `.. index::`, `.. program::`, `.. py:currentmodule::` or `.. c:namespace::`
  stands between them, as in Sphinx; `:ref:` showed the label's name.
- `:ref:`, `:numref:` and `:any:` reach an indirect target of a label or
  section (`.. _a: b_`), and `objects.inv` lists it, as in Sphinx. Two documents
  defining one such name are therefore reported as `target.duplicate-name`.
- An anonymous target without a destination, `.. __:` or `__` on a line of its
  own, leads its reference to what follows it, as in docutils, rather than
  being read as a label named `_` or shown as text. `target.malformed` warns at
  a target name starting with an underscore (`.. __a: url`), which is written
  `` .. _`_a`: url ``. A target directly below a malformed one is read rather
  than joined to its text.
- An anonymous reference pairs with its target by the order both are written,
  as in docutils. A target in a figure's legend, an entity's section or an
  `.. entity-update::` was not counted. A reference the page shows out of
  order, twice or not at all (an entity's reordered or templated sections, a
  hidden `.. entity-update::`, a button's label) made later ones link to the
  wrong target.
- A hyperlink target's URI ending in an underscore (`.. _a: https://x.org/b_`)
  is no longer read as the name of another target, and an escaped blank in a
  URI is kept as a space, as in docutils.
- A label written directly before a section of the same name, such as
  `.. _Sec:` before `Sec`, no longer writes the section's HTML `id` a second
  time: the heading carries it, as in docutils.
- No two elements of a page share an HTML `id` when a section's title and a
  label, a `:name:`, a glossary term, an equation, an entity or an index entry
  would give the same one. As in docutils, the section or label written first
  keeps the plain id and the other gets a number after it (`setup-1`);
  `:ref:`, navigation and `objects.inv` link to each one's own. The entries of
  several `.. contents::` on one page are numbered through.
- An `.. entity-update::`'s justification shown through an entity type's
  `template` links what it links where it is written: domain-object, `:any:`
  and `:option:` references keep their module, namespace and program, and, from
  another document, `name_` and anonymous references, `:doc:`, `:download:` and
  images are found, and captions keep their number. It no longer takes its
  `id`s and general-index anchors from the original, changes the page's
  highlight language or reports its broken links a second time, and one holding
  the updated entity itself no longer crashes `rinx render`.
- With `show_entity_updates = false`, a broken link or other mistake in an
  `.. entity-update::`'s justification is reported at its own line, where a
  `.. noqa:` covers it, whether or not an entity's `template` shows it. It was
  reported for the page of the entity, or not at all.
- An entity type's `template` gets an `anchor` of its own
  (`entity-REQ_001-1`) for a second entity declared under one id in a document,
  so a template writing `id="{{ anchor }}"` no longer puts the id on the page
  twice.
- A paragraph ending in a `::` after a space or on a line of its own drops the
  whole `::`, as in docutils, instead of keeping a `:`.
- A paragraph ending in an escaped `\::` keeps both colons and introduces no
  literal block, as in docutils.
- An option's description continues on lines indented less, or more, than
  the text after its option, and may start below a blank line, as in
  docutils; such lines no longer end the option list.
- The language server places a code block's `:name:` label on its
  `.. code-block::` line rather than its first line of code: go to
  definition lands there, find references lists it as the declaration, and
  finding references from that line works, as for every named directive.
- Find references lists, and a rename rewrites, a label's name in an anonymous
  target (`.. __: name_`, `__ name_`) and in an anonymous reference embedding it
  (`` `text <name_>`__ ``). A rename left the old name there, breaking the link.
  A broken embedded one is now reported at its line, where `.. noqa:` reaches it.
- Completing the `:align:` of a figure, a block-level image or a chart no
  longer offers `top`, `middle` and `bottom`, which only an image inside a
  substitution definition takes; there completion offers only these, and no
  longer `:name:`, which is refused there.
- Completing an entity relation that takes one target — any relation not
  declared `multiple = true` — no longer treats its value as a
  comma-separated list: an id replaces the whole value, and nothing is
  offered after a comma.
- The editor preview no longer leaves every diagram as its PlantUML text when the
  page is updated while the drawing engine is still loading.
- The editor preview scrolls through the blocks an `.. include::` brings in
  with the editor's `.. include::` line, and a double-click on one puts the
  cursor on that line, rather than skipping the fragment as if unwritten.
- The editor preview shows an image lying outside every workspace folder, or
  generated by a Bazel rule, embedding its bytes in the page instead of
  drawing it missing.
- The editor preview shows an image, or a `rinx_site`'s stylesheet, template or
  entity template, edited on the disk at once, rather than the version from
  before the edit until the page was loaded or rendered again.
- The language server notices when a file that a Markdown link leads to, or a
  `:loading: embed` image, is created, deleted or renamed. Before, a missing one
  stayed reported, and a deleted one unreported, until a document was edited. It also
  notices when an edit corrects only how many `../` a link out of the project has.
- The language server catches up with files changed before the editor began to
  report changes, such as one renamed while VS Code was still starting, instead
  of showing references as they were until the file changed again.
- A `rinx/preview` request without a `resourceRoot`, as a client other than
  VS Code may send, embeds a `:loading: embed` image's bytes in the page, as the
  build does, instead of drawing it blank or linking it.
- The language server no longer reports `image.embed-unavailable` for a
  `:loading: embed` image whose file exists in a project without a Bazel
  manifest, such as a Sphinx project; a missing file is still reported.
- A `:loading: embed` image left out of the library's `images` attribute
  fails the build with `image.undeclared` at the directive, as the language
  server reports it, rather than with an untyped error from the embed step.
- A `:loading: embed` image generated by a Bazel rule is embedded in the page,
  rather than linked with an `image.embed-unavailable` warning.
- A `parse_data` file generated by a Bazel rule is read, by the build and the
  language server, rather than failing the build with advice to declare it. The
  `[import_keys]` of a generated `entity_schema` resolve beside its path in the
  workspace. The language server also accepts a file in a directory declared in
  `parse_data`, and a document reading itself.
- A document in `srcs` generated by a Bazel rule is named by its path in the
  workspace, so other documents can link it and the images, files and toctree
  entries it names are found. A mistake in a generated `rst_prolog` or
  `rst_epilog` is reported at its path in the workspace too.
- `.. literalinclude::`'s `:lines:` accepts open-ended ranges (`3-`, `-5`),
  as Sphinx does.
- A role glued to the word before it (``word:func:`x` ``) or escaped
  (``\:func:`x` ``) is no longer read as a role, and a phrase reference glued
  to a word (``word`text`_``) no longer as a link: as in docutils, they stay
  text, and the role's backquoted text is read in the default role.
- The language server matches `exclude_patterns` and `include_patterns`
  against file names normalised to NFC, and names documents so, as Sphinx
  does: a file macOS saved decomposed (NFD) is excluded by a pattern, and
  found by a toctree entry, written composed.

- A domain object, entity, `.. index::` entry or captioned figure written in a
  block quote, an option list's description or a glossary definition is
  indexed, so a reference to it resolves. Before, it was rendered but a link to
  it was reported broken.
- `:std:ref:`, `:std:term:` and `:std:option:`, the `std`-domain spellings
  Sphinx accepts, are read as the roles they name, and the language server
  completes their targets. Before, they were left as text.
- `.. std:option::`, `.. std:cmdoption::`, `.. std:program::` and
  `.. std:glossary::` are read as the directives they name, and completed.
  Before, they were reported as unknown.
- The bare name of another domain's role, such as `:macro:` where `py` is the
  default domain, is reported as `interpreted.unknown-role`, as in Sphinx,
  suggesting `c:macro`. It was shown as written, without a warning. A
  `.. role::` may now define such a name, and `ignored_roles` may list it;
  `.. default-role::` refuses it.
- `:std:download:` is reported as an unknown role, as in Sphinx, whose
  `download` belongs to no domain. Write `:download:`.
- A lone carriage return (classic Mac line endings) ends a line, as in
  docutils and the editor, in documents, included and other read files, and
  `rst_prolog`/`rst_epilog`. Before, `rinx parse` read such a file as one long
  line.
- A form feed or vertical tab in a document or an included fragment is read as
  a space, as in docutils, so `-` or `..` followed by one opens a list item or
  a directive.
- A tab in a document or an included fragment reaches the next multiple of
  eight columns, as in docutils, instead of counting as one: `-`, `1.` or `..`
  may be followed by one, it separates a simple table's columns, and text
  indented by tabs lines up with text indented by spaces. Literal and code
  blocks, and a file shown with `:literal:` or `:code:`, show spaces for it.
  Warnings and the editor still count the file's own characters.
- `:tab-width:` of zero or less drops the tabs, as in docutils and Sphinx;
  only `.. include::` with `:literal:` or `:code:` keeps them for a negative
  width.
- A warning inside a file included with `:tab-width:` names the column in the
  file rather than in its tab-expanded text, so the editor underlines the
  right characters.
- `.. include::` searches `:start-after:` and `:end-before:` in the file as it
  is written and expands tabs to `:tab-width:` afterwards, as docutils does. A
  marker spelling the expanded spaces no longer matches a tab.
- `.. literalinclude::` applies `:tab-width:` to both files of a `:diff:`, as
  Sphinx does.
- A label one document defines twice no longer links to its last definition:
  a `:ref:` or `name_` to it reports `link.ambiguous-target`, and the page
  writes its anchor `id` once.
- Domain objects and options whose names differ only in case, such as
  `PyObject_MALLOC` and `PyObject_Malloc` or `-X` and `-x`, are distinct objects
  with their own anchors and `objects.inv` entries. Before, one could be
  published under the other's name, or both reported as a duplicate
  description.
- A line of only `+` characters, such as a section overline, is no longer
  read as the top border of a grid table.
- A line opening a bullet list, an option list, a line block or a doctest
  block, such as `- Title`, is no longer a section title when an underline
  follows it. As in docutils, the block ends there and the underline becomes a
  transition.
- A `::` followed by no literal block no longer renders an empty one.
- A literal block after two or more blank lines no longer starts with a blank
  line.
- Simple references (`name_`, `name__`) read names as docutils does: in any
  script, with single `+` and `:` joining parts too (`größe_`, `py:mod_`), and
  never a name that starts or ends with a hyphen, period or underscore. They
  are recognized only where docutils allows inline markup, so `x=foo_` stays
  text. Roles written after interpreted text and the language server's
  rename apply the same rule to names.
- In a Jinja-templated document, a warning, hover or go-to-definition to the
  right of a `{{ … }}` on the same line points at the column it was written
  at, rather than being off by the length the substitution changed.
- In a Jinja-templated document, a diagram's template error is reported on the
  line it was written on even when an `{% include %}` renders lines into the
  diagram's body, rather than on a line counted from the body's first.
- The language server's link from a diagnostic to its code's documentation, and
  the project report's links to the compatibility page, open the published page
  instead of a 404.
- A highlighted code line that ends in a comment is no longer followed by an empty
  line.
- Two equations of a page whose labels ask for one `id` (`a_b` and `a b`) no longer
  share it, which led `:eq:` and `:any:` to the first for both: the later one is
  `#equation-0`, `#equation-1`, …, and so is one whose label has no ASCII letter
  or digit (`公式`, was `#equation-公式`). The permalink of an equation in a
  copied `.. entity-update::` justification leads to the original, and the copy
  of an equation without a label (`\begin{align}` in Markdown) shows its number.
- An equation with `:label:` and `:nowrap:` counts and has its anchor, as in
  Sphinx, so that `:eq:` links to it. It shows its number, and an environment such
  as `align` in a labelled equation no longer writes one of its own beside it.
- Renaming with the cursor on a use of an alias (``:ref:`docs` `` with
  `.. _docs: install_`) is refused, saying why, rather than renaming the label
  the alias leads to. Rename Symbol now also works on a `:name:`, `:id:` or
  `:label:` option, where editors that ask first were told nothing is named.
- `:number-lines:` on an `.. include::` numbers the lines from the number given,
  rather than always from 1, and a value that is no positive integer is
  reported as `code-block.invalid-integer`.
- A `:sorted:` glossary no longer sorts a typed dash, ellipsis or curly quote as
  if it were `--`, `...` or a straight quote.
- An image substitution without an `:alt:` has its name as alternative text, as
  in docutils, instead of the image's path.
- A closing bracket nothing opened in a C declaration (`.. c:member:: int a = x ]`)
  is reported as `c-decl.unparsed` instead of crashing the parser. Brackets and
  commas in a character or string literal (`char c = ']'`) and in a braced
  initializer (`int a[] = {1, 2}`) no longer keep a declaration from being read.
- A C declaration with thousands of `[]` or `()`, a `:filter:` with thousands of
  `and`, `or` or `not`, or a `conf.py` with thousands of nested brackets no longer
  crashes the build or the language server.
- ``:func:`print` `` and ``:meth:`m` `` show `print()` and `m()`, as in Sphinx,
  also in a heading or glossary term, which are referenced by that text. The new
  `add_function_parentheses = false` in `rinx_parser.toml` turns it off; the
  language server and `rinx init` read the setting from `conf.py`.
- The editor preview no longer stays empty when it is closed and opened again
  while VS Code is still loading it for the first time: a page that has not
  loaded after five seconds is shown in a new panel, and once more if that one
  stays empty too.
- Flowcharts, sequence diagrams and architecture diagrams show the relations and
  fields that an `.. entity-update::` changed, as tables already did.
- The default stylesheet no longer draws an empty band in an entity without a
  text and a bar before a link to an entity. It frames an `.. entity-update::`,
  and keeps a chart within the width of the text.
- A delimiter such as `\Big|` or `\middle|` keeps its size in a formula behind
  `\mathrel` or a command like it. It was drawn small, and ended a debug build of
  rinx, such as the language server that `bazel build @rinx//:rinx` makes.
- A faulty formula with several lines or equations is shown as it was written,
  without an added `\begin{aligned}`, and a backslash at the end of a line is
  reported in a message on one line.
- An equation that ends in a comment (`a % note`) is drawn when it has several
  lines or another equation follows, instead of being reported as faulty.
- An `\eqref` in a formula to a `\label` of another formula, or to none, is
  reported as `link.broken-eq` and drawn as a broken link. It was a dead link
  without a warning.
- `ref` finds the `:name:` of a `math` directive, as in Sphinx. An equation with
  both `:label:` and `:name:` has both, `:label:` for `eq` and `:name:` for `ref`,
  instead of the last one alone.
- `.. code-block::`, `.. rst-example::` and the doctest directives show content
  that is indented further than their options with the rest of its indentation, as
  in Sphinx. In Markdown, the doctest directives keep all of it. A `testoutput`
  written so expects its output indented; code is still run without it.
- A very long line is read in time proportional to its length. One of 320 kB with
  many roles, links or tabs took up to five seconds, and now takes 0.2 at most. The
  same goes for a line of many expressions on a page with `jinja = True`.
- A page of many includes is read in time proportional to their number, also when
  a file includes itself again and again. A file named by several directives of a
  page is read only once.

## [0.2.1] - 2026-12-14

### Fixed

- Diagrams build on hosts without system fonts, such as minimal Docker images
  and remote-execution workers, and no longer change with the fonts a Linux
  host has: PlantUML draws with a bundled DejaVu font.

## [0.2.0] - 2026-12-14

### Added

- Roles: `:any:`, `:doc:`, `:download:` (with a `downloads` attribute on
  `rinx_library`, bundled under `_downloads/`), `:numref:` (with `numfig`,
  `numfig_secnum_depth` and `numfig_format` in `rinx.toml`), `:code:` and
  `.. role:: name(code)`, `:pep:`, `:rfc:`, `:cve:` and `:cwe:` (with
  `pep_base_url` and `rfc_base_url`), docutils' `:pep-reference:` and
  `:rfc-reference:`, `:index:`, and `:sub:`/`:sup:`.
- A default role: `.. default-role::`, suffix roles (`` `text`:role: ``) and a
  `default_role` attribute on `rinx_library`.
- `see` and `seealso` entries in the general index.
- The Python Module Index, with `:mod:` tooltips, package folding and
  `modindex_common_prefix`; the site's `domain_indices` attribute decides
  whether it is written.
- `rst_prolog` and `rst_epilog` attributes on `rinx_library`, and
  `parse_config`, a `rinx_parser.toml` whose `ignored_roles` are shown as
  their text.
- The default theme's sidebar folds every branch off the current page's path,
  and `collapse_navigation` in `rinx.toml` trims it to that branch as Sphinx
  does.
- A version switcher for the default template: `[version_switcher] json_url`
  in `rinx.toml` names a pydata-sphinx-theme-style `versions.json`, and every
  page gets a menu of the published versions plus a banner on any version
  other than the preferred one. A page finds its version by its own address,
  so builds stay identical across the directories they are published to.
- `rinx init --from-sphinx <dir>` migrates a Sphinx project into a rinx build:
  its `BUILD.bazel`, `rinx.toml`, `entities.toml`, prolog and epilog files and
  `MODULE.bazel` dependency. Editors offer the same as a source action. A project
  with MyST-Parser gets its `.md` files in `srcs`, the files that plain Markdown links
  lead to in `downloads`, and its `myst_*` settings in `rinx_parser.toml`. A setting
  that cannot be carried over is named with its line in `conf.py`, and documents
  with another suffix than `.rst` or `.md` are named once for each suffix.
- `rinx needs_schema` converts a sphinx-needs configuration (a
  `ubproject.toml` or `conf.py`'s `needs_*` settings) into an entity schema.
- A language server, `rinx lsp`, for plain Sphinx projects (reading `conf.py`
  without running it, or by running it in a trusted workspace when allowed)
  and for Bazel sites (through `rinx_site`'s new `lsp_manifest` output group):
  - the build's diagnostics as you type, `.. noqa:` honoured, each code linked
    to its documentation, including those inside included fragments and the
    index phase's; their severity follows the project's declared extensions;
  - intersphinx inventories, `rst_prolog`/`rst_epilog`, sphinx-needs schemas
    and Jinja-templated Bazel libraries;
  - completion of role targets, role names, directive names, options and
    option values, and an entity relation's ids;
  - hover, go to definition, find references, rename of labels, entity ids
    and equation labels, workspace symbol search, the document outline,
    folding and semantic highlighting;
  - quick fixes adding a missing toctree dependency to `BUILD.bazel` and
    inserting a `.. noqa:`;
  - `rinx lsp --check <folder>`, the same analysis from the command line;
  - configurations for Neovim, Helix and Emacs, tested by CI.
- The VS Code extension runs the language server: its preview is rendered by
  the server, shows images and diagrams (PlantUML compiled to JavaScript, no
  JVM), follows links and scrolls together with the editor, and opens from the
  editor's title bar. *Rinx: Analyse Project* lists what a project writes that
  rinx does not support, and `npm run package:bundled` bundles the binary into
  the VSIX.

### Changed

- A name two documents define — label, glossary term, domain object, equation
  label or entity id — now defines nothing: every claimant is warned and a
  reference to it is `link.ambiguous-target`. Before, the last document merged
  won, depending on the order of the index action's inputs.
- Diagrams are laid out with ELK instead of a host Graphviz, PlantUML runs on
  a pinned JDK 21, and an error picture PlantUML draws with exit code 0 fails
  `validate_assets`.
- Hyperlinks are read as docutils reads them: a relative embedded URI
  (`<#anchor>`, `<page.html>`) links as written, and aliases and indirect
  targets resolve within their own document.
- A directive's diagnostics are reported on its marker or first content line.
- Unknown roles are reported, as `interpreted.unknown-role`, or as
  `interpreted.unsupported-role` for a docutils or Sphinx role rinx lacks.
- rinx no longer adds a Python toolchain to the builds depending on it:
  `rinx_doctest_tests` runs on the build's default Python.
- rinx is built with rules_rs instead of rules_rust's crate_universe, and
  registers no Rust toolchain for the builds depending on it. Bazel 8.7 or
  later is required.

### Removed

- The `preview` subcommand. The editor's preview is now served by `rinx lsp`.

### Fixed

- `:no-index:` is honoured on every domain object.
- Admonition content written on the directive line is kept.
- Malformed and misplaced section titles are reported.
- A lone `\r` line ending no longer shifts diagnostics below it in the editor,
  and the inline parser no longer panics on some non-ASCII text before `-_`.

## [0.1.0] - 2026-09-26

The first public release. The documentation is at
<https://nachstedt.github.io/rinx/>.

### Added

- Bazel rules `rinx_library`, `rinx_site`, `rinx_inventory` and
  `rinx_doctest_tests`. Parse, index and render each run as a separate,
  cacheable action, and a toctree that points at an undeclared library fails
  the build.
- reStructuredText: sections, bullet, enumerated and definition lists, grid and
  simple tables, `list-table`, `csv-table`, admonitions, substitutions,
  `include`, `literalinclude`, images and figures.
- Sphinx: `toctree`, `:ref:` and `:term:`, glossaries, the Python, C and
  standard domains, the general index, and sphinx-simplepdf's
  `.. if-builder::`.
- `objects.inv` output, and intersphinx linking between sites through pinned
  inventories.
- Code blocks highlighted at build time, math rendered to MathML, and doctests
  executed by `bazel test` rather than during the build.
- Entities: project-defined directives declared in a schema, with typed
  attributes, relations and derived back-links, listed and drawn by
  `entity-table`, `entity-flow`, `entity-sequence`, `entity-pie` and
  `entity-bar` (with the sphinx-needs spellings as aliases), and
  `needimport` for sphinx-needs' `needs.json`.
- PlantUML diagrams, opted into per library.
- Jinja templating of sources, and sphinx-design's `dropdown`, `grid` and
  `button-link`.
- A `preview` subcommand and a VS Code extension for live preview.

[Unreleased]: https://github.com/nachstedt/rinx/compare/v0.2.1...HEAD
[0.2.1]: https://github.com/nachstedt/rinx/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/nachstedt/rinx/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/nachstedt/rinx/releases/tag/v0.1.0
