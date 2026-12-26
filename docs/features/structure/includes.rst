.. _includes:

Text from another file
======================

The ``include`` directive puts the text of another file in its place, as if you had
written it there. A file in the format of the page needs no option. The one included
here is in reStructuredText, so a Markdown page also says :ref:`which format to read
<includes-parser>`:

.. markup-example::

   .. rst-example::

      .. include:: ../shared/picking_rules.rst

   .. myst-example::

      ```{include} ../shared/picking_rules.rst
      :parser: rst
      ```

The path is relative to the page. For a program or a configuration file, use
:doc:`literalinclude <../code/literalinclude>`.

**Bazel setup:** list the file in ``parse_data``, and not in ``srcs``, or it
becomes a page as well:

.. code-block:: python

   rinx_library(
       name = "orchard",
       srcs = ["index.rst"],
       parse_data = ["shared/picking_rules.rst"],
   )

A part of the file
------------------

Mark the part with comments in the file, which the page does not show, and name their
text. In a Markdown file, write them as ``% START RULES``. With ``<!-- START RULES -->``,
pieces of the comment would be left on the page.

.. markup-example::

   .. rst-example::

      .. include:: ../shared/picking_rules.rst
         :start-after: START RULES
         :end-before: END RULES

   .. myst-example::

      ```{include} ../shared/picking_rules.rst
      :parser: rst
      :start-after: START RULES
      :end-before: END RULES
      ```

You can count lines instead. The first line is 0, the end is not included, and
negative numbers count from the end of the file:

.. markup-example::

   .. rst-example::

      .. include:: ../shared/picking_rules.rst
         :start-line: 6
         :end-line: 8

      .. include:: ../shared/picking_rules.rst
         :start-line: -1

   .. myst-example::

      ```{include} ../shared/picking_rules.rst
      :parser: rst
      :start-line: 6
      :end-line: 8
      ```

      ```{include} ../shared/picking_rules.rst
      :parser: rst
      :start-line: -1
      ```

A file that a rule writes
-------------------------

It is included like any other, from the place where it would be if it were in
the workspace:

.. markup-example::

   .. rst-example::

      .. include:: generated/generated_note.rst

   .. myst-example::

      ```{include} generated/generated_note.rst
      :parser: rst
      ```

The text as it is
-----------------

``literal`` shows the text of the file without reading its markup. ``code``
adds the colours of a language. ``number-lines`` numbers the lines, from the
number you give:

.. markup-example::

   .. rst-example::

      .. include:: ../shared/picking_rules.rst
         :code: rst
         :start-line: 4
         :end-line: 11
         :number-lines: 5

   .. myst-example::

      ```{include} ../shared/picking_rules.rst
      :code: rst
      :start-line: 4
      :end-line: 11
      :number-lines: 5
      ```

Other options for this are ``tab-width``, ``class`` and ``name``.

.. _includes-parser:

A file in the other format
--------------------------

A file is read in the format of the page, whatever its name ends in. The
``parser`` option names another one: ``myst`` in a reStructuredText page for a file in
Markdown, and ``rst`` in a Markdown page for a file in reStructuredText. Here, the file
is in Markdown:

.. markup-example::

   .. rst-example::

      .. include:: ../shared/storing.md
         :parser: myst

   .. myst-example::

      ```{include} ../shared/storing.md
      ```

The headings of such a file lie below the section that includes it. Its front
matter or its list of fields is left out.

:ref:`markdown-includes` has more options for Markdown pages.

Differences from Sphinx
-----------------------

- Options that select nothing are reported, and so are ``code`` and
  ``literal`` together.
- ``number-lines`` starts at 1 or higher.
- ``parser`` takes the names of the parsers for reStructuredText and MyST
  Markdown, and works in a Markdown page too. ``encoding`` only takes UTF-8.
- When an included file includes another, the path of that starts at the folder
  of the file it is written in.
- Files may include each other 16 levels deep. All files that a page includes
  may have 16 MiB together.

See also
--------

- :doc:`rst_prolog/index`, for text that all pages need.
- :doc:`../text/substitutions`, for a few words.
