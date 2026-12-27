.. _toctree-index:

Table of contents
=================

The ``toctree`` directive lists the pages below the one you write on. All these lists
together make the site: its sidebar, its order, and the links to the next and
the previous page.

.. markup-example::

   .. rst-example::

      .. toctree::

         tools

   .. myst-example::

      ```{toctree}
      tools
      ```

Pages are listed where the directive stands: those in a section go below that
section, in the sidebar and in the numbers too.

An entry is the path of a page without ``.rst`` or ``.md``, relative to the page you write
on. One that starts with ``/`` is relative to the root of the workspace.

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 28 72

   * - Option
     - Effect
   * - ``:maxdepth: 1``
     - How many levels are shown: ``1`` for the pages alone, ``2`` with the
       pages or sections below them, and so on.
   * - ``:titlesonly:``
     - Pages only, at any depth, without their sections.
   * - ``:caption: Tools``
     - A title above the list, here and in the sidebar.
   * - ``:hidden:``
     - The list is in the sidebar only.
   * - ``:includehidden:``
     - Shows what the pages in the list have in hidden lists, too.
   * - ``:numbered:``
     - Numbers the pages and their sections. The value ``2`` stops at
       the second level.
   * - ``:glob:``
     - ``*`` in an entry stands for any part of a name.
   * - ``:reversed:``
     - Turns the order around.
   * - ``:name: seasons``
     - A label for the ``ref`` role.

Other entries
-------------

An entry can have a title of its own. It can also be a web address, or ``self``
for the page you write on:

.. markup-example::

   .. rst-example::

      .. toctree::
         :caption: Around the orchard
         :maxdepth: 1

         You are here <self>
         Those with stings <wasps>
         Pomology <https://en.wikipedia.org/wiki/Pomology>

   .. myst-example::

      ```{toctree}
      :caption: Around the orchard
      :maxdepth: 1

      You are here <self>
      Those with stings <wasps>
      Pomology <https://en.wikipedia.org/wiki/Pomology>
      ```

Many pages at once
------------------

With the ``glob`` option, an entry stands for every page that fits, in alphabetical
order. A ``*`` does not reach into directories below. Pages that stand above it in the
same toctree are not listed again, so you can give some of them a title first.

.. markup-example::

   .. rst-example::

      .. toctree::
         :glob:

         variety_*

   .. myst-example::

      ```{toctree}
      :glob:

      variety_*
      ```

Numbered chapters
-----------------

``numbered`` counts through all the pages it reaches, and puts the numbers in
front of their titles as well:

.. markup-example::

   .. rst-example::

      .. toctree::
         :caption: The year
         :numbered:

         spring
         summer
         autumn

   .. myst-example::

      ```{toctree}
      :caption: The year
      :numbered:

      spring
      summer
      autumn
      ```

:doc:`Links by number <../../links/numref>` show these numbers. If only one page
needs numbers, see :doc:`../sectnum`.

Hidden lists
------------

A page often introduces the pages below it in its own words. Its list is then
only needed for the sidebar:

.. markup-example::

   .. rst-example::

      Somewhere there is :doc:`a secret page <secret>`.

      .. toctree::
         :hidden:

         secret

   .. myst-example::

      Somewhere there is {doc}`a secret page <secret>`.

      ```{toctree}
      :hidden:

      secret
      ```

Pages in no list
----------------

A page that no list names is reported, since nobody would find it, unless another
page :doc:`includes <../includes>` it. So is a page named only by lists that the
navigation does not reach, such as those of another page in no list. If you want such a page, write ``orphan`` at
its very top, as :doc:`this one <unlisted>` does. In Markdown, it goes into the
:ref:`front matter <front-matter>`:

.. markup-example::
   :no-result:

   .. rst-example::

      :orphan:

      A page of its own
      =================

   .. myst-example::

      ---
      orphan: true
      ---

      # A page of its own

**Bazel setup:** a page in a list must be in the same ``rinx_library`` or in one
of its ``deps``. Other links need no ``deps``.

.. code-block:: python

   rinx_library(
       name = "orchard",
       srcs = ["index.rst"],
       deps = ["//orchard/trees:docs"],
   )

Differences from Sphinx
-----------------------

- An entry without a page fails the build, and so does a pattern that fits
  nothing.
- The ``class`` option is not supported.
- The title an entry gives to a page with several top-level titles replaces the
  first of them. Sphinx ignores it.
- A page that stands too deep for ``:numbered: 2`` in one list gets its number from
  another that lists it higher up. Sphinx may leave it without one.
- Of the fields at the top of a page, only ``orphan`` and ``no-search``, which
  leaves the page out of the :ref:`search <no-search>`, have a meaning. In
  Markdown, ``myst`` has one too: it holds :ref:`settings of the page <front-matter>`.

See also
--------

``toctree.undeclared-dependency``, ``toctree.missing-document`` and
``toctree.orphan-document`` in :ref:`diagnostics`.
