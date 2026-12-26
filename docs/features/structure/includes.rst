.. _includes:

Text from another file
======================

``.. include::`` puts the text of another file in its place, as if you had
written it there.

.. rst-example::

   .. include:: ../shared/picking_rules.rst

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

Mark the part with comments, which the page does not show, and name their text:

.. rst-example::

   .. include:: ../shared/picking_rules.rst
      :start-after: START RULES
      :end-before: END RULES

You can count lines instead. The first line is 0, the end is not included, and
negative numbers count from the end of the file:

.. rst-example::

   .. include:: ../shared/picking_rules.rst
      :start-line: 6
      :end-line: 8

   .. include:: ../shared/picking_rules.rst
      :start-line: -1

A file that a rule writes
-------------------------

It is included like any other, from the place where it would be if it were in
the workspace:

.. rst-example::

   .. include:: generated/generated_note.rst

The text as it is
-----------------

``:literal:`` shows the text of the file without reading its markup. ``:code:``
adds the colours of a language. ``:number-lines:`` numbers the lines, from the
number you give:

.. rst-example::

   .. include:: ../shared/picking_rules.rst
      :code: rst
      :start-line: 4
      :end-line: 11
      :number-lines: 5

Other options for this are ``:tab-width:``, ``:class:`` and ``:name:``.

A file in the other format
--------------------------

A file is read in the format of the page, whatever its name ends in. In a
reStructuredText page, write ``:parser: myst`` for a file in Markdown:

.. rst-example::

   .. include:: ../shared/storing.md
      :parser: myst

In a Markdown page, write ``:parser: rst`` for a file in reStructuredText:

.. code-block:: markdown

   ```{include} ../shared/picking_rules.rst
   :parser: rst
   ```

The headings of such a file lie below the section that includes it. Its front
matter or its list of fields is left out.

Markdown in a Markdown page
---------------------------

The headings of the file count as if they were written in the page. Three options
make a file fit that was written for another place:

.. code-block:: markdown

   ```{include} ../shared/storing.md
   :heading-offset: 1
   :relative-images:
   :relative-docs: ..
   ```

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Option
     - Effect
   * - ``:heading-offset:``
     - Moves the headings down by this many levels.
   * - ``:relative-images:``
     - The paths of images (``![](image.png)``) start at the folder of the file,
       not of the page.
   * - ``:relative-docs:``
     - So do the paths of links that start with the text you give, such as
       ``..`` or ``./``.

Differences from Sphinx
-----------------------

- Options that select nothing are reported, and so are ``:code:`` and
  ``:literal:`` together.
- ``:number-lines:`` starts at 1 or higher.
- ``:parser:`` takes the names of the parsers for reStructuredText and MyST
  Markdown, and works in a Markdown page too. ``:encoding:`` only takes UTF-8.
- When an included file includes another, the path of that starts at the folder
  of the file it is written in.
- Files may include each other 16 levels deep. All files that a page includes
  may have 16 MiB together.

See also
--------

- :doc:`rst_prolog/index`, for text that all pages need.
- :doc:`../text/substitutions`, for a few words.
