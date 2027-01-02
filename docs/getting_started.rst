.. _getting-started:

Getting started
===============

rinx runs as part of a Bazel build. You need Bazel 8.7 or later (preferably through
`Bazelisk <https://github.com/bazelbuild/bazelisk>`__) and a C compiler for
linking the Rust binary. Everything else, including the Rust, Java and Python
toolchains, is fetched by Bazel.

Adding rinx to a project
------------------------

Add rinx to your ``MODULE.bazel``:

.. code-block:: python

   bazel_dep(name = "rinx", version = "0.2.1")

To follow an unreleased commit instead, override it with the repository:

.. code-block:: python

   bazel_dep(name = "rinx", version = "0.2.1")
   git_override(
       module_name = "rinx",
       remote = "https://github.com/nachstedt/rinx.git",
       commit = "<commit sha>",
   )

A first site
------------

Write two documents. Each can be in reStructuredText, with a name that ends in
``.rst``, or in :ref:`Markdown <features-markdown>`, with one that ends in ``.md``. The
first, ``index.rst`` or ``index.md``, is the root of the site, and its toctree pulls in
the second one:

.. markup-example::
   :no-result:

   .. rst-example::

      Welcome
      =======

      An introduction, and a link to :ref:`the guide <guide>`.

      .. toctree::

         guide

   .. myst-example::

      # Welcome

      An introduction, and a link to {ref}`the guide <guide>`.

      ```{toctree}
      guide
      ```

The second one is ``guide.rst`` or ``guide.md``:

.. markup-example::
   :no-result:

   .. rst-example::

      .. _guide:

      Guide
      =====

      Some prose, and a code block:

      .. code-block:: python

         print("Hello from rinx")

   .. myst-example::

      (guide)=
      # Guide

      Some prose, and a code block:

      ```python
      print("Hello from rinx")
      ```

Then declare them in a ``BUILD.bazel`` next to them, under the names you gave them:

.. code-block:: python

   load("@rinx//:defs.bzl", "rinx_library", "rinx_site")

   rinx_library(
       name = "docs",
       srcs = ["index.rst", "guide.rst"],  # or "index.md", "guide.md"
   )

   rinx_site(
       name = "site",
       deps = [":docs"],
   )

``rinx_library`` parses its documents. ``rinx_site`` indexes everything its
libraries bring in and renders one HTML page per document.

Building and viewing it
-----------------------

.. code-block:: bash

   bazel build //:site

The site is written to ``bazel-bin/site_site_out/``, where ``site`` is the
target's name. Open its ``index.html``, or serve the directory:

.. code-block:: bash

   python3 -m http.server --directory bazel-bin/site_site_out

A broken cross-reference is a warning by default. Set ``strict_links = True``
on the site to make it fail the build instead.
Bazel shows a warning only when it builds the page again; the
:ref:`report <warnings-report>` always has all of them.

.. _init-from-sphinx:

From a Sphinx project
---------------------

An existing Sphinx project needs no hand-written build. In the directory
holding its ``conf.py``, run:

.. code-block:: bash

   rinx init --from-sphinx .

It writes the project's Bazel build from ``conf.py`` and from what the
documents actually use:

- ``BUILD.bazel``, with one ``rinx_library`` holding every document Sphinx
  would build, in reStructuredText and, with MyST-Parser, in Markdown — the
  files ``exclude_patterns`` leaves out are excluded from its ``srcs`` glob —
  and the ``rinx_site`` rendering it. The library declares exactly the files the documents read (``parse_data``),
  show (``images``) and link (``downloads``), and ``diagrams = True`` when one
  draws a diagram.
- ``rinx.toml``, with the project's name, version, root document and the
  other site settings ``conf.py`` sets. With an ``intersphinx_mapping``, also the
  types a reference finds in an inventory without a prefix (see
  :ref:`unprefixed-types`).
- ``rst_prolog.txt`` and ``rst_epilog.txt``, when ``conf.py`` sets them (without
  ``.txt`` if that is a ``source_suffix``).
- ``rinx_parser.toml``, when ``conf.py`` turns ``smartquotes`` or
  ``add_function_parentheses`` off or has ``myst_*`` settings, and there is
  none yet.
- ``entities.toml``, when the project uses sphinx-needs: its configuration,
  converted into an entity schema.
- ``MODULE.bazel``: the dependency on rinx is added to the enclosing Bazel
  module, or, outside any, the directory becomes a module of its own, so
  every document keeps the name and the address it has under Sphinx.

:ref:`markdown-from-sphinx` says more about a project in Markdown.

It never overwrites a file, and prints as JSON what it wrote and what it
left out: a setting ``conf.py`` computes rather than spells or whose value
rinx does not take, a setting that changes the site and that rinx does not
have, such as ``html_theme``, an extension that rinx does not know, and
``setup()``, each with its line, documents that end in neither ``.rst`` nor
``.md`` (rename them), ``.md`` files that are not read, an
``intersphinx_mapping`` entry (declare it as a ``rinx_inventory``), or a file
a document reads, shows or links from outside the directory (declare it by the
label that the finding gives; without one, it lies outside the Bazel module, where no
build reads a file, so move it into the directory and change the path in the document).
``--python <exe>`` runs
``conf.py`` for the settings it computes, ``--jinja`` renders every document
as a Jinja template first (what a ``source-read`` hook does, which reading
``conf.py`` cannot see), and ``--dry-run`` only reports. In VS Code, the
*Rinx: Migrate Project to rinx* command does the same (see
:ref:`vscode-migrate`).

Where to go next
----------------

- :ref:`rules` lists every attribute of the four rules. Among them are
  ``parse_data`` for the files that ``include`` reads, ``images``,
  ``diagrams = True`` for PlantUML, and doctests.
- :ref:`features` shows everything you can write, and :ref:`compatibility` lists
  it all in one table.
- :ref:`Several teams, one site <several-teams>` splits a project between teams.
- To give the site its own name and look, use the site's ``config``,
  ``template`` and ``css`` attributes.
