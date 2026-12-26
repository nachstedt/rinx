.. _rules:

Bazel rules
===========

The rules are loaded from ``@rinx//:defs.bzl``:

.. code-block:: python

   load(
       "@rinx//:defs.bzl",
       "rinx_doctest_tests",
       "rinx_inventory",
       "rinx_library",
       "rinx_site",
   )

They work like ``cc_library`` and ``cc_binary``. A ``rinx_library`` parses a
set of documents, and a ``rinx_site`` assembles libraries into one HTML site.
Each document is parsed and rendered by an action of its own, so Bazel rebuilds
only what an edit affects.

.. _several-teams:

Several teams, one site
-----------------------

A small project needs one library and one site, in one ``BUILD.bazel``: see
:ref:`getting-started`. In a larger one, everyone keeps their documents beside
their code. The project in `examples/
<https://github.com/nachstedt/rinx/tree/main/examples>`__ shows how. It is
`published, too <../example-site/examples/index.html>`__.

.. code-block:: text

   examples/
     BUILD.bazel          the site
     index.rst            its front page
     rinx.toml            its name and version
     team_a/
       BUILD.bazel        the library of team A
       index.rst
     team_b/
       BUILD.bazel        the library of team B
       index.rst
       maintenance.md     a page in Markdown
       checks/
         BUILD.bazel      a library with other settings
         index.md
     team_c/
       BUILD.bazel        the library of team C, which writes Markdown only
       index.md
       rinx_parser.toml   how its pages are read

Each team has a library, with the settings that it likes:

.. literalinclude:: /examples/team_a/BUILD.bazel
   :language: python
   :caption: examples/team_a/BUILD.bazel
   :end-before: # Shown in the documentation

The front page belongs to a library as well. Its toctree lists the pages of the
teams, so it depends on their libraries. The site needs only this one:

.. literalinclude:: /examples/BUILD.bazel
   :language: python
   :caption: examples/BUILD.bazel
   :end-before: # Shown in the documentation

``bazel build //examples:site`` builds everything, and ``bazel build
//examples/team_a:docs`` checks the documents of team A alone.

- **A toctree needs a dependency.** If you list a page of another library, add
  the library to ``deps``. If you forget it, the build fails and names the
  library. The editor can :ref:`add it for you <vscode>`.
- **A link does not.** The teams link to each other's pages as they like, without
  depending on each other.

rinx_library
------------

Parses a set of documents, in reStructuredText or :ref:`MyST Markdown
<compatibility-myst>`. Its output is a parsed form of each document that a
``rinx_site`` renders, not HTML.

.. list-table::
   :header-rows: 1

   * - Attribute
     - Description
   * - ``srcs``
     - The ``.rst`` and ``.md`` documents this library owns. Each becomes a page
       of the site, at its path in the workspace, so ``a.rst`` and ``a.md``
       cannot both be there. A document a Bazel rule generates
       has the path it would have beside its source, and what it names, such as
       an image or a toctree entry, resolves relative to that.
   * - ``deps``
     - Other ``rinx_library`` targets whose documents this library's
       toctrees include. Only toctrees need this: cross-references and links
       between documents are resolved across the whole site without it. A
       toctree naming a document that no library in ``deps`` provides fails
       the build.
   * - ``parse_data``
     - Files the documents read while they are parsed: the file behind a
       ``.. csv-table:: :file:``, the sources ``.. include::`` and
       ``.. literalinclude::`` splice in, and the templates a Jinja
       ``{% include %}`` reads. A path resolves relative to the file the
       directive is written in, or to the source root with a leading ``/``.
       A file a Bazel rule generates is named by its path in the workspace,
       as if it lay beside its source.
       A document included this way must not also be in ``srcs``, or it
       is published as a page of its own too.
   * - ``images``
     - The pictures ``.. image::`` and ``.. figure::`` show. They are copied
       into the site's ``_images/`` directory. An image a document shows but
       that is not declared here fails the site's build.
   * - ``downloads``
     - The files the ``:download:`` role and links in Markdown lead to. They are
       copied into the
       site's ``_downloads/`` directory, keeping their path from the workspace
       root, and are read by nothing else, so editing one re-renders no page.
       A file a document links but that is not declared here fails the site's
       build as ``download.undeclared``. A Markdown link to a path without
       ``path:`` in front is a broken link then (``link.broken-markdown``), since
       it might be meant for a page.
   * - ``diagrams``
     - Whether the documents may hold PlantUML diagrams (``.. uml::``,
       ``.. plantuml::`` and the entity diagrams). Off by default, so a library
       without diagrams pays nothing for them. A diagram in a library without
       it fails the build, naming this attribute. Keep diagram documents in a
       library of their own to keep the cost on them.
   * - ``entity_schema``
     - The project's entity schema, which declares directives such as
       ``.. req::``; see :ref:`entities`. Every library of a site and the site
       itself must name the same file.
   * - ``jinja``
     - Whether the sources are rendered as Jinja templates before they
       are parsed, the transform a Sphinx project gets from a ``source-read``
       hook. Off by default, since ``{{`` and ``{%`` are ordinary text in most
       documents. A document holding no Jinja delimiter is not rendered at all.
   * - ``jinja_context``
     - A dictionary of names a Jinja-rendered document may read, like Sphinx's
       ``html_context``. A name that nothing binds is reported rather than
       rendered as the empty string.
   * - ``default_domain``
     - The domain unprefixed directives and roles such as ``.. function::``
       belong to: ``"py"`` (the default) or ``"c"``.
   * - ``default_role``
     - The role text in single backquotes is read as when no role is written,
       like Sphinx's ``default_role``: any role rinx knows, such as ``"any"``,
       ``"py:func"`` or an entity role. Empty (the default) keeps docutils'
       ``title-reference``, shown as a citation. A ``.. default-role::``
       overrides it for the rest of its document; an unknown name fails the
       build.
   * - ``rst_prolog``
     - A reStructuredText file parsed at the start of every ``.rst`` document,
       after its leading field list, like Sphinx's ``rst_prolog`` (which is a string
       in ``conf.py``). Typically substitutions, ``.. role::`` definitions and
       link targets every page shares. A mistake in it is reported at its own
       line in this file. It must not also be in ``srcs``, and editing it
       re-parses every document of the library. An ``.. include::`` in it
       resolves against the document, as in Sphinx.
   * - ``rst_epilog``
     - The same, parsed at the end of every ``.rst`` document, like Sphinx's
       ``rst_epilog``.
   * - ``parse_config``
     - The library's parse configuration, conventionally
       ``rinx_parser.toml``: what it tells the parser beyond these attributes
       (see :ref:`parser-config`). Editing it re-parses every document of the
       library, and only that: the site's ``rinx.toml`` is a separate file,
       read when rendering.

.. _parser-config:

Parse configuration
~~~~~~~~~~~~~~~~~~~

A ``rinx_parser.toml`` holds these settings, each of them optional:

.. code-block:: toml

   # The roles this library's documents write that rinx does not implement —
   # a Sphinx extension of the project's own would provide them.
   ignored_roles = ["issue", "cite:p"]

   # Whether quotes, dashes and dots in prose become typographic ones.
   # The default is true.
   smartquotes = false

   # Whether "()" follows the name a :func: or :meth: reference shows.
   # The default is true.
   add_function_parentheses = false

   # How Markdown is read.
   [myst]
   heading_anchors = 3

An ignored role is shown as its text, as docutils shows a role it has no
meaning for: ``:issue:`4321``` reads ``4321``, and it is not reported. A role
rinx neither implements nor ignores keeps the source it was written as, and is
reported as ``interpreted.unknown-role`` (``interpreted.unsupported-role`` for
one Sphinx defines). A role a ``.. role::`` defines
or the entity schema declares is never ignored, and listing a role rinx
implements whatever the default domain, an unknown key or a name no role is written with fails the build.

``smartquotes`` is Sphinx's setting of the same name (see :ref:`typography`). The
quotes are English ones, so turn it off for documents in a language quoting
differently.

``add_function_parentheses`` is Sphinx's setting of the same name too: by
default ``:func:`print``` is shown as ``print()``. Turned off, a ``()`` the author
wrote is left out as well. A title of the reference's own is never changed.

The settings under ``[myst]`` are those of MyST-Parser, without the ``myst_``
they have in a ``conf.py``. They apply to the library's Markdown documents:

``heading_anchors``
   Down to which level headings get a *slug*, by which a link names them, such as
   ``[](#my-heading)``. The default is 0, for none. The slug is an id on the page
   as well, unless something else has that id.
``heading_slug_func``
   How a slug is made of the heading's text: ``"github"``, the default,
   ``"gitlab"`` or ``"docutils"``, which gives the same ids as in
   reStructuredText. A Python function cannot be named, since rinx runs no
   Python.
``heading_anchors_html_ids``
   Set to ``false``, the slugs are only for links between the pages of the site
   and no ids. The default is ``true``.
``all_links_external``
   Set to ``true``, every link leads to its address as written, whatever that
   names in the project. The default is ``false``.
``links_external_new_tab``
   Set to ``true``, a link to an address opens in a tab of its own, with
   ``target="_blank"`` and ``rel="noreferrer noopener"``. The attributes of a link
   (see :ref:`markdown-attributes`) may say otherwise. The default is ``false``.
``url_schemes``
   The schemes of the addresses that ``[text](address)`` leads to. The default is
   ``["http", "https", "mailto", "ftp"]``, which your own list replaces. A table
   instead of a list says what becomes of an address. See
   :ref:`markdown-url-schemes`.
``fence_as_directive``
   The directives that need no braces behind a code fence. With ``["uml"]``, a fence
   with ``uml`` behind it is read like one with ``{uml}``, and other tools that show
   Markdown take it for code in that language. With ``attrs_block``, the attributes on a
   line above such a fence are options of the directive, ``#name`` its ``:name:``. An
   option in the fence counts more. A name with a brace or a space in it is reported.
``title_to_header``
   Set to ``true``, the ``title`` in the front matter of a page is also its first
   heading. It may hold markup. The default is ``false``.
``number_code_blocks``
   The languages whose code has numbered lines, as written behind a code fence:
   ``["python", "c"]``. A fence without a language counts as one of the last
   ``{highlight}`` above it, and as ``"default"`` where there is none, also in a
   site that sets ``highlight_language``.
``disable_syntax``
   Syntax that is read as text, by the names of the rules of `markdown-it-py
   <https://markdown-it-py.readthedocs.io/>`__:
   ``autolink``, ``backticks``, ``blockquote``, ``code``, ``emphasis``,
   ``entity``, ``escape``, ``fence``, ``footnote_def``, ``footnote_ref``,
   ``front_matter``, ``heading``, ``hr``, ``html_block``, ``html_inline``,
   ``image``, ``lheading``, ``link``, ``list``, ``myst_block_break``,
   ``myst_line_comment``, ``myst_role``, ``myst_target``, ``newline``,
   ``reference``, ``table``. ``["code"]``, for example, lets text be indented by
   four spaces or more. ``amsmath``, ``colon_fence``, ``deflist``, ``linkify``,
   ``replacements``, ``smartquotes`` and ``strikethrough`` turn an extension below off
   for one page, ``math_block`` and ``math_inline`` half of ``dollarmath``,
   ``substitution_block`` and ``substitution_inline`` half of ``substitution``, and
   ``gfm_autolink_www``, ``gfm_autolink_protocol`` and ``gfm_autolink_email`` a part of
   ``gfm_autolink``. ``attr`` and ``span`` are the halves of ``attrs_inline``.
``enable_extensions``
   Syntax that is not read by default, as a list of these names:

   ``alert``
      A quote starting with ``> [!NOTE]`` is a note, as on GitHub. ``TIP``,
      ``IMPORTANT``, ``WARNING`` and ``CAUTION`` are the others. The line holds
      nothing else.
   ``amsmath``
      An environment of LaTeX on lines of its own is a formula, from
      ``\begin{align}`` to ``\end{align}``. It has a number, unless a ``*`` ends its
      name, but nothing links to it: ``dollarmath`` has labels.
   ``attrs_block``
      A line of its own such as ``{#name .class}`` gives the block below it a name to
      link to and classes for a stylesheet, and some blocks take options there. See
      :ref:`markdown-attributes`.
   ``attrs_inline``
      Text in braces directly behind an image, code or a link says more about it:
      ``#name`` gives it a name to link to, ``.class`` a class for a stylesheet, and
      ``key=value`` sets one of the options below. ``[text]{.class}`` does the same for
      any text. See :ref:`markdown-attributes`. ``attrs_image``, the older extension
      for images alone, works too.
   ``colon_fence``
      A directive may stand between colons, ``:::{note}`` to ``:::``, so that an
      editor shows its content as text. One around others needs more colons than
      they have. ``:::name`` without braces puts its content in a ``<div>`` with
      the class ``name``. ``{eval-rst}`` needs backticks.
   ``deflist``
      A line followed by one starting with ``:`` or ``~`` and a space is a term
      with its definition. A term may have several. A definition goes on in the
      lines indented as far as its text.
   ``dollarmath``
      LaTeX between dollar signs is a formula: ``$x^2$`` in a sentence, and
      ``$$x^2$$`` on lines of its own, where ``$$ (name)`` at the end numbers it
      for ``{eq}`name``` and ``[](#name)``. A ``\$`` is a dollar sign. In
      ``$5 and $10`` the ``5 and`` would be a formula, but for the settings below.
   ``gfm_autolink``
      An address is a link without angle brackets, as on GitHub: ``www.example.org``,
      ``https://example.org``, ``me@example.org`` and those starting with ``mailto:``
      or ``xmpp:``. It ends at the next space or before punctuation at its end.
      Before it stands a space, ``(``, ``*``, ``_`` or ``~``.
   ``html_admonition``
      ``<div class="admonition">`` is an admonition, and Markdown is read in it. A
      ``<p class="title">`` that comes first is its title. No blank line may stand
      before the ``</div>``.
   ``html_image``
      ``<img src="a.png">`` is an image like ``![](a.png)``, which the build checks
      and copies. ``alt``, ``title``, ``width``, ``height``, ``align``, ``class`` and
      ``name`` or ``id`` count.
   ``linkify``
      The same for more addresses, and next to most punctuation: also ``ftp:``,
      ``//example.org`` and, without any scheme, ``example.org/page``. The last
      needs one of a few common endings, such as ``.org`` and ``.info``, or one of
      two letters for a country, so ``README.md`` and ``build.rs`` are links as well.
      ``linkify_fuzzy_links`` turns these off.
   ``replacements``
      A few characters stand for a sign: ``(c)``, ``(r)`` and ``(tm)`` for ©, ® and
      ™, ``+-`` for ±, and ``..`` and more periods for …. Of ``????`` and ``,,`` three
      question marks and one comma stay.
   ``smartquotes``
      Quotes are curly where one opens and another closes, in the same text and
      markup. rinx sets quotes in all documents without it, unless ``smartquotes
      = false`` stands above ``[myst]``. That looks only at the characters beside
      each quote, so few pages need this extension.
   ``strikethrough``
      Text between ``~~`` is struck out.
   ``substitution``
      ``{{ name }}`` stands for a value of ``substitutions``. See
      :ref:`markdown-substitutions`.
   ``tasklist``
      An item of a list may start with a box, ``- [ ]`` or ``- [x]``.
``colon_fence_exact_match``
   Set to ``true``, a fence of colons ends only at a line with as many colons as
   it began with. By default a longer one ends it too.
``dmath_allow_labels``, ``dmath_allow_space``, ``dmath_allow_digits``
   What ``dollarmath`` reads as formulas, all ``true`` by default. Set to
   ``false``, ``$$x$$ (name)`` names nothing, ``$ x $`` with a space inside a dollar
   sign is text, and so is ``1$x$2`` with a digit outside one. The last two
   leave amounts of money alone.
``dmath_double_inline``
   Set to ``true``, ``$$x$$`` within a sentence is a formula too, set on a line of
   its own. The default is ``false``.
``linkify_fuzzy_links``
   Set to ``false``, ``linkify`` leaves ``example.org`` alone, but not
   ``me@example.org`` and ``//example.org``. The default is ``true``.
``substitutions``
   The values that ``substitution`` puts into a page, by name.
``sub_delimiters``
   What stands twice on either side of the name, as a list of two characters.
   The default is ``["{", "}"]``.
``strikethrough_single_tilde``
   Set to ``true``, ``strikethrough`` takes one ``~`` for ``~~`` as well, and
   three or more are text.
``enable_checkboxes``
   Set to ``true``, a reader can click the boxes of ``tasklist``. The page does
   not remember it. The default is ``false``.

Any other setting or extension of MyST-Parser fails the build, which says why.

A page may set these itself, under ``myst`` in its front matter, but for
``heading_slug_func``:

.. code-block:: markdown

   ---
   title: My page
   myst:
     title_to_header: true
     disable_syntax: [html_block]
   ---

What it sets replaces what the library says, a list as a whole, for the page and
the Markdown it includes. Only its ``substitutions`` are added to the library's. A setting under ``myst`` in an included file has no
effect, and neither has one of the page for Markdown that is included in
reStructuredText. The former is reported as ``front-matter.invalid-setting``, as
is what is wrong in those of a page, whose other settings apply.

.. _markdown-url-schemes:

.. rubric:: Schemes of your own

With ``url_schemes`` a short address in Markdown can stand for a long one, such as
one of an issue tracker:

.. code-block:: toml

   [myst.url_schemes]
   https = {}
   wiki = "https://en.wikipedia.org/wiki/{{path}}#{{fragment}}"

   [myst.url_schemes.issue]
   url = "https://issues.example.org/{{path}}"
   title = "Issue {{path}}"
   classes = ["issue"]

``[Rust](wiki:Rust#History)`` then leads to
``https://en.wikipedia.org/wiki/Rust#History``, and ``<issue:12>`` shows
"Issue 12".

- A template on its own is the ``url``. With ``{}``, or ``null`` in front matter,
  the address stays as written.
- ``title`` is what a link shows that has no text of its own: ``<issue:12>`` or
  ``[](issue:12)``.
- ``classes`` are for a stylesheet.
- In a template stand ``{{uri}}``, the address as a whole, and its parts
  ``{{scheme}}``, ``{{netloc}}``, ``{{path}}``, ``{{params}}``, ``{{query}}`` and
  ``{{fragment}}``.
- The table replaces the schemes above, so list ``https`` if you use it.

No link leads to ``javascript:``, ``vbscript:``, ``data:`` or ``file:``. These are
refused as schemes, and a link that a template makes one of them is reported and
shown as written. Pictures in ``data:``, such as ``data:image/png;``, are the
exception, as they are without this setting.

.. _markdown-attributes:

Attributes in Markdown
~~~~~~~~~~~~~~~~~~~~~~

With the extension ``attrs_inline``, braces directly behind some markup hold its
attributes, separated by spaces:

.. code-block:: markdown

   Press the [red button]{#stop .danger}, see `print("off")`{l=python} and
   ![the press](press.png){width="50%" align=center}.

   [The manual](https://example.org/manual.pdf){target=_blank rel=noopener}

   [What stops it?](#stop)

A value with other characters than letters, digits, ``_``, ``-`` and ``:`` needs
quotation marks. What an element takes besides a name and classes is:

- Code: ``language``, also written ``lexer`` or ``l``, which colours it.
- An image: ``width`` and ``height``, also ``w`` and ``h``, a length such as ``10em``,
  and for the width also a percentage; ``align``, also ``a``, which is ``left``,
  ``center`` or ``right``; and ``title``.
- A link: ``title``, and to an address ``target`` and ``rel``. With the class
  ``external``, a link leads to its address as written, whatever that names in the
  project.

With the extension ``attrs_block``, a line of its own in such braces is about the
block below it. There may be several, whose classes add up:

.. code-block:: markdown

   {#emergency .important}
   Press the red button and leave the hall.

   {.compact}
   {style=lower-alpha start=3}
   1. third step
   2. fourth step

   {lineno-start=10 emphasize-lines="2-3"}
   ```python
   stop()
   call("fire brigade")
   leave()
   ```

A name and classes are for paragraphs, headings, lists, quotes, tables, code and
fences of colons without a directive. What some take besides is:

- Code between fences: ``lineno-start``, the number of the first line, and
  ``emphasize-lines``.
- A numbered list: ``start``, and ``style``, which is ``decimal``, ``lower-alpha``,
  ``upper-alpha``, ``lower-roman`` or ``upper-roman``.
- A quote: ``attribution``, who said it, which may hold markup.

A directive has options of its own for this, such as ``:class:`` and ``:name:``. In
the content of ``{table}`` and ``{figure}``, a name above the table or the caption is
that of the whole.

Anything else is reported as ``attribute.unused``.

.. _markdown-substitutions:

Substitutions in Markdown
~~~~~~~~~~~~~~~~~~~~~~~~~

With the extension ``substitution``, a page can use values that stand in the
library's ``rinx_parser.toml`` or in its own front matter:

.. code-block:: toml

   [myst]
   enable_extensions = ["substitution"]

   [myst.substitutions]
   product = "the *Acme* press"
   released = 2026-03-01
   warning = """
   ```{warning}
   Unplug {{ product }} first.
   ```
   """

.. code-block:: markdown

   {{ warning }}

   We ship {{ product }} since {{ released.strftime("%B %Y") }}.

A value is read as Markdown where it is used, and may use others. Alone on a line it
may hold any blocks, and within a text only markup, or a single directive.
Between the braces stands an expression of Jinja, such as ``{{ name | upper }}``,
``{{ list | join(", ") }}`` or ``{{ table.key }}``, but no statement (``{% … %}``).
``env.docname`` is the name of the page and ``env.metadata[env.docname]`` holds the
fields of its front matter. Nothing is replaced in code, in a formula or behind a
backslash.

What cannot be put in place is shown as written and reported, with a code that
starts with ``substitution.``: a name without a value, an expression with a
mistake, or a value that uses itself.

The language server reads the same file beside a Sphinx project's ``conf.py``
(see :ref:`vscode`).

rinx_site
---------

Assembles a site from ``rinx_library`` targets: it indexes every document the
libraries bring in (transitively), renders one page per document, compiles the
diagrams, and copies the images, the downloads and the stylesheet. The output is the directory
``<name>_site_out``. The site also writes an ``objects.inv``, the inventory
other Sphinx or rinx sites link into it through, available as the target's
``inventory`` output group.

The ``lsp_manifest`` output group writes ``<name>.lsp_manifest.json``, which
tells the language server every library's sources and parse settings, and the
site's configuration, schema and inventories, so the editor reads each
document as the build does (see :ref:`vscode-bazel-projects`). Building the site
does not write it; the VS Code extension asks for it with
``bazel build --output_groups=lsp_manifest``.

.. list-table::
   :header-rows: 1

   * - Attribute
     - Description
   * - ``deps``
     - The ``rinx_library`` targets of the site.
   * - ``config``
     - A ``rinx.toml`` with the site's metadata; see :ref:`site-config`
       below. Defaults to one naming the project "Documentation".
   * - ``template``
     - The MiniJinja HTML template every page is rendered into. Defaults to the
       bundled one, whose sidebar starts collapsed except for the path to the
       current page; every other branch unfolds with its chevron.
   * - ``css``
     - The stylesheet copied into the site. Defaults to the bundled one.
   * - ``entity_schema``
     - The same schema file the libraries name, if they name one.
   * - ``entity_templates``
     - Per-type HTML templates a schema's ``template = "name.html"`` refers to
       by basename. Omit it for the built-in rendering.
   * - ``inventories``
     - ``rinx_inventory`` targets: other sites this one links into. See
       :ref:`intersphinx`.
   * - ``domain_indices``
     - The domain index pages the site writes, named as Sphinx's
       ``html_domain_indices`` names them. Only ``"py-modindex"`` exists: the
       Python Module Index, listing every ``.. py:module::`` with its
       ``:synopsis:``, ``:platform:`` and ``:deprecated:``, and linked from
       every page's sidebar. A package's submodules fold behind a toggle.
       ``:ref:`py-modindex``` and ``:ref:`modindex``` link it. Off by default,
       unlike Sphinx: Bazel declares every page before reading any document,
       and a site without Python has no use for one.
   * - ``search``
     - Whether the site has a :ref:`search <search-guide>`. On by default, as
       in Sphinx. The site then has the files ``search.html``, ``search.js``
       and ``search_symbols.js`` and the directory ``_search``, with the index
       of the full text and the licences of its code.

       The index is built by `Pagefind <https://pagefind.app>`__, which Bazel
       downloads for Linux and macOS on x86-64 and ARM. A build on another
       platform needs ``False``. With that, nothing of the search is written,
       linked or downloaded.

       A document ``search.rst`` in the workspace's root, or one in a directory
       ``_search`` there, would be written to the same place, and fails the
       build. Rename it, or turn the search off.
   * - ``strict_links``
     - If ``True``, a broken cross-reference fails the build instead of only
       printing a warning. Off by default.

.. _site-config:

The configuration file
~~~~~~~~~~~~~~~~~~~~~~

The site's ``config`` is a TOML file holding metadata only. It never contains
paths: those are attributes of the rule, so that Bazel can move files around
freely.

.. code-block:: toml

   project = "My Project"
   version = "1.2"
   root_doc = "index"
   highlight_language = "python"

   numfig = true

   [uml_configs]
   monochrome = "skinparam monochrome true"

   [numfig_format]
   figure = "Figure %s"

.. list-table::
   :header-rows: 1

   * - Key
     - Meaning
   * - ``project``
     - The name shown in the sidebar and in each page's title.
   * - ``version``
     - The version shown in the sidebar.
   * - ``root_doc``
     - The document every other one hangs off, without ``.rst``. Defaults to
       ``index``.
   * - ``language``
     - The language the pages are written in, as a code such as ``de``,
       ``pt-BR`` or, in Sphinx's spelling, ``pt_BR``. Browsers, screen readers
       and translators go by it, and the full-text search finds other forms of
       a word in the languages `Pagefind supports
       <https://pagefind.app/docs/multilingual/>`__. Defaults to ``en``.
       Unlike Sphinx's setting of the same name, it translates none of rinx's
       own labels, such as "Note", "Search" and "Index".
   * - ``highlight_language``
     - The language of code blocks that name none, like Sphinx's setting of
       the same name. A name that matches no language fails the build.
   * - ``collapse_navigation``
     - Whether the sidebar nests only the branch holding the current page,
       like Sphinx themes' option of the same name. On by default; ``false``
       writes the whole site's tree into every page and folds it in the
       browser, which suits a small site but grows with the square of its
       page count.
   * - ``collapse_entities``
     - Whether an entity's details are folded behind a disclosure. On by
       default.
   * - ``show_entity_updates``
     - Whether ``.. entity-update::`` renders a visible box of the changes it
       makes. On by default. A broken link in the justification is reported
       either way.
   * - ``numfig``
     - Whether captioned figures, tables and code blocks are numbered, and
       ``:numref:`` can show those numbers. Off by default, as in Sphinx.
   * - ``numfig_secnum_depth``
     - How many levels of the section number a figure's number starts with,
       under a ``:numbered:`` toctree. Defaults to 1, so the third figure of
       chapter 2 is ``2.3``; ``0`` numbers straight through the site.
   * - ``numfig_format``
     - A table of the text each kind of number is shown in, with the keys
       ``figure``, ``table``, ``code-block`` and ``section``. Defaults to
       Sphinx's ``Fig. %s``, ``Table %s``, ``Listing %s`` and ``Section %s``.
       ``{number}`` works in place of ``%s``; ``{name}`` is refused here, since
       the same text is written in front of the caption it would name.
   * - ``uml_configs``
     - Named PlantUML preambles a diagram selects with ``:config:``.
   * - ``pep_base_url``
     - The PEP index a ``:pep:`` role links into, docutils' setting of the
       same name. Defaults to ``https://peps.python.org/``. It must be an
       ``http(s)://`` URL or start with ``/``, and end with ``/``.
   * - ``rfc_base_url``
     - The RFC index an ``:rfc:`` role links into, docutils' setting of the
       same name. Defaults to Sphinx's
       ``https://datatracker.ietf.org/doc/html/``, and takes the same forms as
       ``pep_base_url``.
   * - ``modindex_common_prefix``
     - Module name prefixes the Python Module Index sets aside when filing a
       module, Sphinx's setting of the same name: with ``["email."]``,
       ``email.message`` is listed under "m". Only read by a site whose
       ``domain_indices`` enables the index.
   * - ``version_switcher``
     - A table whose ``json_url`` lists the site's published versions. See
       :ref:`version-switcher`.

.. _version-switcher:

Publishing several versions
~~~~~~~~~~~~~~~~~~~~~~~~~~~

A site published in several versions side by side, for example one directory
per release plus one for the development branch, can show a menu of those
versions in the sidebar. Every page other than the preferred version also gets
a banner that links to the same page in the preferred version:

.. code-block:: toml

   [version_switcher]
   json_url = "https://example.org/docs/versions.json"

``json_url`` is fetched by the browser. It must be an ``http(s)://`` URL or
start with ``/``. The file lists the versions in pydata-sphinx-theme's format,
so a tool that writes one for that theme writes one for this:

.. code-block:: json

   [
     {"version": "v1.2.0", "name": "v1.2.0 (latest)",
      "url": "https://example.org/docs/v1.2.0/", "preferred": true},
     {"version": "main", "name": "main (development)",
      "url": "https://example.org/docs/main/"},
     {"version": "v1.1.0", "url": "https://example.org/docs/v1.1.0/"}
   ]

A page finds its own version by its address: the entry whose ``url`` is the
longest prefix of it. So the build never needs to be told which version it is,
and the same commit built for two directories produces identical pages. A page
under no listed ``url``, such as a pull-request preview, is labelled a preview
build. Switching versions keeps the current page, and goes to the version's
root when that page does not exist there.

The banner depends on the version being read. On the entry marked
``preferred`` it is absent. On a version whose name starts with a number, such
as ``v1.1.0``, it says that is an older release. On any other version, such as
``main``, it says that is the development version.

``rinx_site`` writes ``version_switcher.js`` next to ``default.css`` for the
default template. A custom template can use the ``version_switcher`` variable
the same way: it holds ``json_url`` and ``script``, the script's path relative
to the page. When ``versions.json`` cannot be fetched, which is the case for a
build opened from disk, the menu stays hidden.

The language in a custom template
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

A template gets the site's ``language`` as the code HTML expects:

.. code-block:: html

   <html lang="{{ language }}">

.. _search-in-templates:

Search in a custom template
~~~~~~~~~~~~~~~~~~~~~~~~~~~

A template gets the ``search`` variable, which is undefined in a site with
``search = False``. It holds three paths relative to the page: ``script`` is
``search.js``, ``page_href`` is the search page, and ``root`` is the site's root
and always ends in ``/``. A template that ignores it still gets a working
search page, which ``:ref:`search``` links.

rinx_inventory
--------------

Declares another site's ``objects.inv`` that a ``rinx_site`` may link into,
Sphinx's intersphinx. Nothing is downloaded while building: the file is
vendored, pinned by an ``http_file`` with a ``sha256``, or produced by another
``rinx_site``. See :ref:`intersphinx`.

.. list-table::
   :header-rows: 1

   * - Attribute
     - Description
   * - ``src``
     - The ``objects.inv`` file. Required.
   * - ``base_url``
     - Where that site's pages are published: an absolute URL, or a path
       relative to the consuming site's root for a site deployed next to it.
       Required.
   * - ``inventory_name``
     - The name documents select this inventory by, as in
       ``:external+python:ref:`tut```. Defaults to the target's name.

rinx_doctest_tests
------------------

Runs the ``.. doctest::`` and ``.. testcode::`` blocks of one library's
documents as a Bazel test, on the Python toolchain rinx brings along. Building
a site never runs them; ``bazel test`` does. A test's result stays cached until
the code in the blocks changes. Prose edits do not re-run it.

.. code-block:: python

   rinx_doctest_tests(
       name = "doctests",
       lib = ":docs",
   )

.. list-table::
   :header-rows: 1

   * - Argument
     - Description
   * - ``name``
     - The name of the generated ``py_test``.
   * - ``lib``
     - The ``rinx_library`` whose documents are tested. Its ``deps`` are not
       tested; each library carries its own doctest target.
   * - ``py_deps``
     - ``py_library`` targets the documented code imports.
   * - ``global_setup``, ``global_cleanup``
     - A ``.py`` file run before or after every group, like Sphinx's
       ``doctest_global_setup`` and ``doctest_global_cleanup``.
   * - ``size``, ``tags``, …
     - Passed on to the generated ``py_test``.

Every document of a library runs in one interpreter, and a change to one
document's code re-runs the whole library's test. To narrow that, put the
documents with doctests in a library of their own.
