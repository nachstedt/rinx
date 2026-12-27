.. _headings:

Headings
========

A heading is a line of text with a line of punctuation under it. In Markdown, it
starts with ``#`` instead. A heading begins a section, which the sidebar, the
table of contents and links can lead to.

.. markup-example::
   :no-result:

   .. rst-example::

      Growing apples
      ==============

      Pruning
      -------

      In winter
      ~~~~~~~~~

      In summer
      ~~~~~~~~~

      Picking
      -------

   .. myst-example::

      # Growing apples

      ## Pruning

      ### In winter

      ### In summer

      ## Picking

The first heading is also the title of the page.

In Markdown, the number of ``#`` is the level. In reStructuredText, the first
character that a page uses is its highest level, the next new one is the level
below, and so on. Any punctuation character will do.

A line above the title as well makes another style, with a level of its own.
Markdown does not have this:

.. code-block:: rst

   ==============
   Growing apples
   ==============

   Pruning
   =======

How long the line is
--------------------

In reStructuredText, it must be at least as long as the title looks. Count a
wide character, such as 🍎 or 漢, as two columns, and include markup such as the
asterisks:

.. code-block:: rst

   🍎 Eating *fresh* fruit
   -----------------------

With a shorter line it is still a heading, and the build warns. A line of fewer
than four characters makes no heading if the title is longer than that.

Where a heading may stand
-------------------------

A section belongs to the page, so its title cannot stand in a note, a list, a
table or a quote. Use a :doc:`rubric <rubric>` there. In Markdown, a heading with
``#`` in such a place becomes a rubric by itself. The exceptions are descriptions of
Python and C objects, :doc:`included files <../structure/includes>` and the content of
the ``if-builder`` directive.

A section in the description of an object can be linked to like any other, and the
search finds it. The lists of ``toctree`` and ``contents`` leave it out, unless
the object is a Python module.

.. _heading-ids:

The address of a section
------------------------

Each section has an id made from its title, which a link can end with:
``apples.html#in-winter``. When a title is used again on the page, a number
follows: ``#in-winter-1``. A title without any Latin letter gives ``#section-1``.

These numbers change when such headings are added, removed or moved. For an
address that stays, put a :ref:`label <ref-role>` above the heading: ``.. _winter-care:``, or
``(winter-care)=`` in Markdown, makes ``#winter-care`` lead there.

A line between sections
-----------------------

A line of at least four punctuation characters, with a blank line above and
below, is a *transition*. It draws a rule across the page. In Markdown, three
hyphens are enough:

.. markup-example::

   .. rst-example::

      The harvest is in.

      ----

      Half a year later, the trees are in bloom.

   .. myst-example::

      The harvest is in.

      ---

      Half a year later, the trees are in bloom.

It separates two pieces of text, so it cannot be the first or the last thing on
a page, nor stand directly below a heading. One that starts or ends a file you
include is fine if the page goes on around it.

.. _headings-misplaced:

When a heading goes wrong
-------------------------

These are the warnings about titles in reStructuredText:

.. list-table::
   :header-rows: 1
   :widths: 45 55

   * - Warning
     - What happened
   * - ``heading.underline-too-short``
     - The line is shorter than the title.
   * - ``heading.overline-mismatch``
     - The lines above and below differ. The one above decides the level.
   * - ``heading.missing-underline``
     - There is a line above the text, but none below. It stays text.
   * - ``heading.adornment-without-title``
     - Two lines have no title between them. They stay text.
   * - ``heading.no-blank-line``
     - The title directly follows a paragraph, and is read as part of it.
   * - ``heading.unexpected``
     - The title stands in a note, a list, a table or a quote.

What starts like a list, such as ``- Apples``, is never a title.

Differences from Sphinx
-----------------------

- A title whose two lines differ, and one in a place where none may stand, is
  still shown as a heading. docutils leaves it out.
- An underline of fewer than four characters below a longer title is text,
  without a warning.
- Each page has levels of its own. Sphinx continues those of the page whose
  ``toctree`` lists it.
- The second of two equal titles has the id ``in-winter-1``, and a title without
  Latin letters ``section-1``, as in docutils. Sphinx writes ``id1``, ``id2`` and so
  on, counting footnote references and other elements of the page as well. Links
  from other sites to such an address need the new one.
- A transition inside a list, a table or a quote is shown, mostly without a
  warning. Sphinx warns, and leaves it out in reStructuredText.

See also
--------

- :doc:`../structure/contents`, to list the headings on the page.
- :doc:`../structure/sectnum`, to number them.
