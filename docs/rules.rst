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

.. _external-modules:

Documentation of another module
-------------------------------

A site can include the documentation of another Bazel module. Depend on the
module, and name its library in ``deps`` like one of your own:

.. code-block:: python
   :caption: MODULE.bazel

   bazel_dep(name = "extdocs", version = "1.0")

.. code-block:: python
   :caption: BUILD.bazel

   rinx_library(
       name = "docs",
       srcs = ["index.rst"],
       deps = ["@extdocs//:docs"],
   )

Its pages are then part of the site, below ``_external/`` and the name of the
module: ``guide.rst`` of ``extdocs`` is ``_external/extdocs/guide.html``. The
pages of the module whose site is built keep their addresses. A path there starts
with the name of the module, and so does a reference to its labels:

.. code-block:: rst

   .. toctree::

      extdocs:/guide

   Start with :doc:`extdocs:/install`, or go to :ref:`extdocs:first-steps`.

   .. image:: extdocs:/img/overview.svg

- **Every path can name a module**: those of pages, images, downloads, included files,
  ``:file:`` options, PlantUML files, Jinja templates and imported entities, and links
  and images in Markdown. After ``extdocs:/``, a path is the one from the root of
  that repository.
- **Every other path starts in the document's own repository.** In a document of
  ``extdocs``, ``/guide`` is the ``guide`` of ``extdocs``. The same library therefore
  builds in its own repository and in every site that includes it.
- **An included file has two such places.** Files read while parsing, such as those of
  an ``.. include::`` or a ``:file:`` option in it, start in its own repository. Pages,
  images and downloads start in that of the page. A fragment for other modules therefore
  writes ``extdocs:/img/overview.svg`` in its ``.. image::``.
- **It works in both directions.** If ``extdocs`` depends on your module, its documents
  can name your files, such as ``maindocs:/guide``. Bazel allows two modules to depend on
  each other. A module can also name itself.
- **The dependencies are the same as for your own files.** A toctree entry needs the
  library in ``deps``. A file is declared by its label: ``images =
  ["@extdocs//:img/overview.svg"]``.
- **The name is the one the module gives itself** with ``module(name = ...)``. A
  ``repo_name`` in your ``MODULE.bazel`` changes neither an address nor a path.
- **The directories of other modules are no paths.** ``/_external/extdocs/guide`` and
  ``/external/extdocs+/guide`` are refused, and the message has the path to write. Only
  a file of a repository that is no module, such as an ``http_file``, is named by the
  path Bazel gives it: ``/external/<canonical name>/file``.
- **It has to be a module.** The library of a repository added by other means,
  such as ``http_archive`` or a module extension, fails the build. ``bazel_dep``
  also works for a project in no registry, with an ``archive_override`` or a
  ``git_override`` beside it.
- **One version of a module.** Two in one site would have the same addresses, and
  fail the build.
- **A glob stays in its repository.** ``/**`` in a toctree with ``:glob:`` matches
  no page of another module. ``extdocs:/**`` matches those of ``extdocs``.
- **Warnings name the file itself**, such as ``external/extdocs+/guide.rst``; see
  :ref:`warnings-report` on how to open it.
- **The directory is reserved.** A file of a library in a top-level directory
  ``_external`` fails the build. Rename the directory.

To link to documentation that is published elsewhere instead, see
:ref:`intersphinx`.

.. _namespaces:

Names of another library
------------------------

Labels, glossary terms, options, equations, and the objects and modules of code belong to a
*namespace*. Two namespaces of one site can both have a label
``installation``, and a module that you include cannot take a name you use. Every library has
the name of its module as its namespace, so within one project nothing needs a prefix, and the
names of another module need its name in front:

.. markup-example::
   :no-result:

   .. rst-example::

      :ref:`installation`                 — of the own namespace
      :ref:`extdocs:installation`         — of the namespace ``extdocs``
      :ref:`our text <extdocs:setup>`
      :numref:`extdocs:overview-figure`
      :term:`extdocs:installer`
      :py:func:`extdocs:setup.run`
      :option:`extdocs:setup --all`       — the option ``--all`` of the program ``setup``
      :eq:`extdocs:share`

   .. myst-example::

      {ref}`installation`                 — of the own namespace
      {ref}`extdocs:installation`         — of the namespace ``extdocs``
      [our text](#extdocs:setup)
      {numref}`extdocs:overview-figure`
      {term}`extdocs:installer`
      {py:func}`extdocs:setup.run`
      {option}`extdocs:setup --all`       — the option ``--all`` of the program ``setup``
      {eq}`extdocs:share`

This is how a reference finds a name:

1. The name as it is written, in the namespace of the document. A label that has a colon in its
   own name is found here.
2. In the other namespaces, if the site lists the type of what has the name, such as
   ``std:label`` or ``py``, in :ref:`unprefixed_types <unprefixed-types>`. Then in the
   inventories.
3. What follows the prefix, in the namespace of that name, or else in the inventory.

What a link shows has no prefix. Without one that is needed, the warning says what to write. A
Markdown link with the path of a page, ``[](extdocs:/guide.md#setup)``, needs none for the
label. ``:external:ref:`` searches everything but the own namespace, and
``:external+extdocs:ref:`` only ``extdocs``, whether that is a namespace or an inventory.
A page is named by its module: ``:external+extdocs:doc:`guide``` is ``extdocs:/guide``.

Behind a prefix, write the full name of an object: ``extdocs:setup.run``. The short forms, such
as ``.run``, or ``run`` below a ``py:currentmodule``, find the objects of your own namespace and
those of a listed type. An equation of another namespace always needs the prefix.

An :doc:`editor <editors>` completes the names of all namespaces, each with the prefix if it needs one.

**Leave the namespace as it is, unless you have a reason.** There are two:

- Several teams write one large project, and each is to choose its names without asking the
  others. Give each library ``namespace = "team_a"``. The :ref:`example <several-teams>` above
  does this, and every team has a label ``overview``.
- Several modules are parts of one project and refer to each other all the time. Give their
  libraries the same ``namespace``, and they share their names.

A module that others are to include should write the prefix for every name of another
namespace. Whether a type is listed is up to each site, and with the prefix its references
work in all of them.

- **Listing a type makes its names unique in the whole site.** With ``std:label``, a label that
  two namespaces define leads nowhere without a prefix, also from within them, and a warning
  names both documents. In a site that is not to know the labels of its modules, list
  other types only.
- **A namespace and an inventory cannot have the same name.** Set another ``inventory_name``.
- **Other projects** find what you define by its name. If several namespaces have it, only
  that of the site's own module has the bare name in ``objects.inv``. Another one is listed
  as ``extdocs:installation``, so a project that calls your site ``site`` writes
  ``:ref:`site:extdocs:installation```.
- **The Python module index** has the modules of every namespace. Where two have one of the same
  name, it shows their namespaces as well.
- **The ids of entities have no namespace yet.** They are shared by the whole site, and need no
  prefix. The label of an entity, for ``:ref:``, belongs to the namespace.

rinx_library
------------

Parses a set of documents, in reStructuredText or :ref:`Markdown
<features-markdown>`. Its output is a parsed form of each document that a
``rinx_site`` renders, not HTML.

.. list-table::
   :header-rows: 1

   * - Attribute
     - Description
   * - ``srcs``
     - The ``.rst`` and ``.md`` documents this library owns. Each becomes a page
       of the site, at its path in the workspace, so ``a.rst`` and ``a.md``
       cannot both be there. Those of :ref:`another module <external-modules>`
       are below ``_external/``. A document a Bazel rule generates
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
       ``.. literalinclude::`` splice in, the diagram a ``.. uml::`` names, and
       the templates a Jinja ``{% include %}`` reads. A path resolves relative to the file the
       directive is written in, to the source root with a leading ``/``, or to that of
       :ref:`another module <external-modules>` with ``extdocs:/``.
       One that leads above the source root, which is the root of the library's repository,
       fails the build, here as in ``images`` and ``downloads``.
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
   * - ``namespace``
     - What the names defined in these documents belong to. Another namespace puts its name
       in front of them. It is the name of the module unless you set it, which is
       rarely needed; see :ref:`namespaces`. It may contain no whitespace and none of
       ``:``, ``+``, ``<``, ``>`` and the backquote.
   * - ``default_domain``
     - The domain unprefixed directives and roles such as ``.. function::``
       belong to: ``"py"`` (the default) or ``"c"``.
   * - ``default_role``
     - The role text in single backquotes is read as when no role is written,
       like Sphinx's ``default_role``: any role rinx knows, such as ``"any"``,
       ``"py:func"`` or an entity role. Empty (the default) keeps docutils'
       ``title-reference``, shown as a citation. A ``.. default-role::``
       overrides it for the rest of its document; an unknown name fails the
       build. In Markdown, single backquotes are code.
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

   # Whether the search of the site finds this library's pages.
   # The default is true.
   search = false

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

``search`` is a setting of rinx's own. Set to ``false``, every document of the
library is read as if it began with ``:no-search:`` (see :ref:`no-search`).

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
   Syntax that is not read by default, as a list of names: ``alert``, ``amsmath``,
   ``attrs_block``, ``attrs_image``, ``attrs_inline``, ``colon_fence``, ``deflist``,
   ``dollarmath``, ``gfm_autolink``, ``html_admonition``, ``html_image``, ``linkify``,
   ``replacements``, ``smartquotes``, ``strikethrough``, ``substitution`` and
   ``tasklist``. :ref:`markdown-extensions` shows what each reads.

These settings belong to an extension and are described there:
``colon_fence_exact_match``, ``dmath_allow_labels``, ``dmath_allow_space``,
``dmath_allow_digits``, ``dmath_double_inline``, ``enable_checkboxes``,
``linkify_fuzzy_links``, ``strikethrough_single_tilde``, ``sub_delimiters`` and
``substitutions``.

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
the Markdown it includes. Only its ``substitutions`` are added to the library's.
A setting under ``myst`` in an included file has no effect, and neither has one of the page for Markdown that is included in
reStructuredText. The former is reported as ``front-matter.invalid-setting``, as
is what is wrong in those of a page, whose other settings apply.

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

.. _warnings-report:

Bazel shows a warning only when the step that found it runs, so a second build
without changes shows none. The ``warnings`` output group writes all of them to
``bazel-bin/<package>/<name>.warnings.txt``, whether or not anything had to be
built again:

.. code-block:: console

   $ bazel build //docs:site --output_groups=+warnings
   $ cat bazel-bin/docs/site.warnings.txt
   warning: docs/index.rst:12:1: directive.unknown: unknown directive type 'nonsense'
   warning: docs/index.rst:30:5: link.broken-ref: broken ref 'missing'

The file has the warnings about every document of the site, from parsing,
indexing and rendering, in the words the build prints and sorted by file and
line. It is empty when there are none. A warning silenced by ``.. noqa:`` is not
in it. Nor are errors, which fail the build, so that no report is written: with
``strict_links``, broken links are shown by every build until they are repaired.
Messages of the tools rinx runs, PlantUML and Pagefind, and the results of
doctests are not in it either.

Every path in a warning or an error starts at Bazel's execution root. For a file
of your repository, that is the path in your checkout. A file of :ref:`another
module <external-modules>` has the path where Bazel keeps that module, which
differs from the address of its page:

.. code-block:: text

   warning: external/extdocs+/guide.rst:12:1: directive.unknown: unknown directive type 'nonsense'

To open such a path from your checkout, by a click in a terminal or an editor,
create this link once in the root of the workspace:

.. code-block:: console

   $ ln -s bazel-out/../../../external external

It leads to the directory in which Bazel keeps every external repository. The
``external`` directory of the execution root itself is no replacement, since a
build leaves only the repositories there that it needs. Add ``/external``, without
a slash at the end, to ``.gitignore``. ``.bazelignore`` needs no entry, as
``bazel build //...`` does not look into this directory. A file that a Bazel rule
generates is named as if it lay beside its source, in every module, and so is not
found under its path.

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

       A document ``search.rst`` or ``search.md`` in the workspace's root, or one
       in a directory ``_search`` there, would be written to the same place, and fails the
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
     - The document every other one hangs off, without ``.rst`` or ``.md``.
       Defaults to ``index``, so a site whose front page is ``docs/index.rst``
       sets ``docs/index``. If no page has this name and several are in no
       toctree, each of them is reported as ``toctree.orphan-document``.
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
   * - ``unprefixed_types``
     - The types of targets that a reference finds in one of the
       ``inventories``, or in another :ref:`namespace <namespaces>`, without
       its name in front: whole domains and single
       types, such as ``["py", "std:label"]``. Empty by default. See
       :ref:`unprefixed-types`.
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

.. _tabs-in-templates:

Tabs in a custom template
~~~~~~~~~~~~~~~~~~~~~~~~~

On a page with a :ref:`markup-example <markup-example>`, a template gets the
``tabs`` variable. Its ``script`` is the path of ``tabs.js``, which switches all
examples together. ``rinx_site`` writes that file next to ``default.css``. Load it
in the ``<head>``, before other scripts with ``defer``:

.. code-block:: html

   {% if tabs %}<script defer blocking="render" src="{{ tabs.script }}"></script>{% endif %}

``blocking="render"`` lets the browser show the page only after the remembered
choice is applied, and it would wait for ``defer`` scripts above this one, too. A
template that ignores ``tabs`` still gets tabs that work, each example by itself.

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
       ``:external+python:ref:`tut```. Defaults to the target's name. It cannot be that
       of a :ref:`namespace <namespaces>` of the site, such as the name of your module.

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
