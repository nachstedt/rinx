.. _home:

####
rinx
####

**rinx** turns reStructuredText and :ref:`Markdown <features-markdown>` into a
website, as `Sphinx <https://www.sphinx-doc.org/>`__ does, and is built for
`Bazel <https://bazel.build/>`__. You write the upper half, in the format you like, and
your readers see the lower one:

.. markup-example::

   .. rst-example::

      .. tip:: Pick your apples before the :ref:`wasps <problems-demo>` do.

      .. list-table::
         :header-rows: 1

         * - Variety
           - Good for
         * - Bramley
           - Pies
         * - Discovery
           - Eating under the tree

      .. _problems-demo:

      A tree of height :math:`h` needs a ladder of
      :math:`\sqrt{h^2 + 1}` metres.

   .. myst-example::

      ```{tip}
      Pick your apples before the {ref}`wasps <problems-demo>` do.
      ```

      ```{list-table}
      :header-rows: 1

      * - Variety
        - Good for
      * - Bramley
        - Pies
      * - Discovery
        - Eating under the tree
      ```

      (problems-demo)=
      A tree of height {math}`h` needs a ladder of
      {math}`\sqrt{h^2 + 1}` metres.

This site is built by rinx, too.

Where to go
===========

.. grid:: 1 1 2 2
   :gutter: 3

   .. grid-item::

      .. rubric:: :ref:`getting-started`

      Your first site in a few minutes, or your Sphinx project with one command.

   .. grid-item::

      .. rubric:: :ref:`features`

      A page for everything you can write, each with its source beside the
      result.

   .. grid-item::

      .. rubric:: :ref:`compatibility`

      What works, what is different from Sphinx and what is missing, in one
      table.

   .. grid-item::

      .. rubric:: :ref:`entities`

      Requirements, tests and other things of your own: listed, counted and
      drawn. For everyone who knows sphinx-needs.

   .. grid-item::

      .. rubric:: :ref:`rules`

      The rules for your build files, and how several teams share a site.

   .. grid-item::

      .. rubric:: :ref:`vscode`

      A preview while you type, and warnings before you build. There is support
      for :ref:`other editors <editors>`, too.

   .. grid-item::

      .. rubric:: :ref:`showcase`

      The documentation of Python and of a sphinx-needs project, built by rinx.

   .. grid-item::

      .. rubric:: `GitHub <https://github.com/nachstedt/rinx>`__

      The source and the issues. The :ref:`decisions <decisions>` that made rinx
      what it is are here.

.. toctree::
   :hidden:
   :caption: Start

   getting_started
   showcase

.. toctree::
   :hidden:
   :caption: Writing

   features/index
   entities/index

.. toctree::
   :hidden:
   :caption: Building with Bazel

   rules
   intersphinx

.. toctree::
   :hidden:
   :caption: Editors

   vscode
   editors

.. toctree::
   :hidden:
   :caption: Reference

   compatibility
   diagnostics

.. toctree::
   :hidden:
   :caption: Development

   decisions/index

Why rinx
========

A Sphinx build is a single process that reads the whole project and decides for
itself what is out of date. rinx splits the work into small steps, each of them a
Bazel action of its own.

- **Only what changed is rebuilt.** Edit one page, and only that page is read
  again. Results come from Bazel's cache, also from a shared one.
- **Documentation is built like code.** Each team has a ``rinx_library``, and a
  ``rinx_site`` puts them together. A toctree that leads into a library you do
  not depend on fails the build.
- **It is fast.** The 524 documents of Python take :ref:`half a minute
  <showcase>`, all from scratch.
- **It never gives up.** A page with a mistake is still a page. It shows the
  mistake, and you get a warning with its line.

.. note::

   rinx is young. The rules and the command line may still change between minor
   versions.
