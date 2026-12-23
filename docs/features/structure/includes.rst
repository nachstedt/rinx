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

Differences from Sphinx
-----------------------

- Options that select nothing are reported, and so are ``:code:`` and
  ``:literal:`` together.
- ``:number-lines:`` starts at 1 or higher.
- ``:parser:`` is not supported, and ``:encoding:`` only takes UTF-8.
- Files may include each other 16 levels deep. All files that a page includes
  may have 16 MiB together.

See also
--------

- :doc:`rst_prolog/index`, for text that all pages need.
- :doc:`../text/substitutions`, for a few words.
