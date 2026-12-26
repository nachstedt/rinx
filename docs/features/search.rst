.. _search-guide:

Search
======

Every site has a search, without any setup. To try it, press ``Ctrl+K``
(``Cmd+K`` on a Mac) or ``/`` on this page, or use the button at the top of the
sidebar.

What readers can find
---------------------

**Names and titles** come first: pages, sections, the terms of a :doc:`glossary
<links/glossary>`, :doc:`functions, classes <domains/python>` and
:doc:`options <domains/command_options>`, :ref:`entities <entities>`, and
:doc:`index entries <links/index_entries>`. A part of a name is enough:

.. list-table::
   :header-rows: 1
   :widths: 40 60

   * - You type
     - You find
   * - ``orchard.press``
     - The function of that name
   * - ``press``
     - The same function, before other places with that word
   * - ``orch press``
     - The same again, by the beginnings of its parts
   * - ``kinds of entries``
     - The section with that title

**The full text** of all pages comes next. Each result shows the passage with the
words, and leads to its section. Other forms of a word are found, too: *cooking*
finds *cooked*.

The arrow keys choose a result, and ``Enter`` opens it.

The search page
---------------

The dialog shows the best results. *All results*, its last line, opens a page with
all of them. That page has the query in its address, so you can send it to
someone, or link to it: `everything about cider <../../search.html?q=cider>`__.

The ``ref`` role with the name ``search`` links to the empty page:

.. markup-example::

   .. rst-example::

      Lost something? Try the :ref:`search`.

   .. myst-example::

      Lost something? Try the {ref}`search`.

Opened from disk
----------------

If you open a page of the site as a file, without a web server, only names and
titles are searched. Browsers do not let such a page read the index of the full
text. The dialog says so.

To try the full text before you publish the site, start a web server in its
directory:

.. code-block:: console

   $ python3 -m http.server --directory bazel-bin/site_site_out

.. _no-search:

Leaving a page out
------------------

Write ``no-search`` at the very top of a page that readers should not find, such
as an old version of something, as :doc:`this one <search/left_out>` does. In
Markdown, that is the :ref:`front matter <front-matter>`:

.. markup-example::
   :no-result:

   .. rst-example::

      :no-search:

      The cider of last year
      ======================

   .. myst-example::

      ---
      no-search: true
      ---

      # The cider of last year

The page is still in the sidebar, and links to it work. If it describes functions,
options or entities, these are still found by name.

``nosearch`` is an older name for the same.

**Bazel setup:** to leave out all pages of a library, write ``search = false`` in its
:ref:`parse configuration <parser-config>`. The pages stay as they are.

.. toctree::
   :hidden:

   search/left_out

Without a search
----------------

**Bazel setup:** ``search = False`` turns the search off. The site then has no
button, no search page and no index, and a ``ref`` to ``search`` is a broken link.

.. code-block:: python

   rinx_site(
       name = "site",
       search = False,
       deps = [":docs"],
   )

You need this if you build on a platform other than Linux and macOS, where the tool
that writes the index does not run. It is also one way out if the root of your
workspace has a document ``search.rst`` or ``search.md``, or documents in a
directory ``_search``. They would take the place of the search's own files, and the
build says so.

Another language
----------------

To find other forms of a word, the search must know the language of your pages. It
takes them for English unless you set another in the :ref:`configuration of the
site <site-config>`:

.. code-block:: toml

   language = "de"

The search itself still speaks English: its button, its messages and the kinds of
its results are not translated.

Your own template
-----------------

A :ref:`template of your own <search-in-templates>` has no dialog until you add
it. The search page works without that.

What it does not find
---------------------

- A name with a typing error.
- In Chinese, Japanese and Korean, single words within running text. Names and
  titles are found by any part.
- Text in images and :doc:`diagrams <media/diagrams>`.

Differences from Sphinx
-----------------------

- Sphinx also searches the full text of a site opened from disk.
- The class ``no-search``, which leaves out a part of a page, has no effect.
