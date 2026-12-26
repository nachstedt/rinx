.. _literalinclude:

Code from a file
================

The ``literalinclude`` directive shows a file of your project, whole or in part. The
page then always shows the code as it is, not as it was when someone copied it.

.. markup-example::

   .. rst-example::

      .. literalinclude:: ../shared/press.py
         :language: python

   .. myst-example::

      ```{literalinclude} ../shared/press.py
      :language: python
      ```

The path is relative to the page. One that starts with ``/`` is relative to the
root of the workspace. Without the ``language`` option, the file is highlighted in the
language :ref:`the page has set <highlight-directive>`.

**Bazel setup:** name the file in the library's ``parse_data``, or the build
does not see it:

.. code-block:: python

   rinx_library(
       name = "docs",
       srcs = glob(["*.md", "*.rst"]),
       parse_data = ["//cider:press.py"],
   )

A file that another rule generates works the same way: declare its target, and
write its path as if it lay in the source tree.

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Option
     - Effect
   * - ``language``
     - The language to highlight the file in.
   * - ``lines``
     - The lines to show, such as ``1,4-6,10-``.
   * - ``start-after``, ``end-before``
     - Show what lies between two lines that hold these texts.
   * - ``start-at``, ``end-at``
     - The same, with the two lines themselves.
   * - ``lineno-match``
     - Numbers the lines as they are numbered in the file.
   * - ``prepend``, ``append``
     - Text to show above or below the code.
   * - ``diff``
     - Another file. The page shows what changed from it to this one.
   * - ``tab-width``
     - Turns tabs into spaces, with tab stops this many columns apart.
   * - ``encoding``
     - The file's encoding.
   * - ``caption``, ``name``, ``linenos``, ``lineno-start``,
       ``emphasize-lines``, ``dedent``, ``class``, ``force``
     - As for a :doc:`code block <code_blocks>`. A ``caption`` without a
       value shows the path.

Between two markers
-------------------

Put comments around the part you want to show. Unlike line numbers, they stay right
when the file changes above them. In Markdown, a value needs quotation marks if it
starts with ``#`` or has one after a space:

.. markup-example::

   .. rst-example::

      .. literalinclude:: ../shared/press.py
         :language: python
         :start-after: # [press]
         :end-before: # [/press]

   .. myst-example::

      ```{literalinclude} ../shared/press.py
      :language: python
      :start-after: "# [press]"
      :end-before: "# [/press]"
      ```

The options ``start-at`` and ``end-at`` show the lines they find as well, so the code
itself can be the marker. The end is searched for below the start:

.. markup-example::

   .. rst-example::

      .. literalinclude:: ../shared/press.py
         :language: python
         :start-at: litres =
         :end-at: return
         :dedent:

   .. myst-example::

      ```{literalinclude} ../shared/press.py
      :language: python
      :start-at: litres =
      :end-at: return
      :dedent:
      ```

The ``dedent`` option removes the indentation that the lines share. Without it they keep
theirs.

By line number
--------------

The ``lines`` option takes numbers and ranges. ``14-`` runs to the end of the file, and
``-3`` starts at its first line. The ``lineno-match`` option
shows the numbers the lines have in the file, while ``emphasize-lines`` counts the
lines shown:

.. markup-example::

   .. rst-example::

      .. literalinclude:: ../shared/press.py
         :language: python
         :lines: 7-10
         :lineno-match:
         :emphasize-lines: 3

   .. myst-example::

      ```{literalinclude} ../shared/press.py
      :language: python
      :lines: 7-10
      :lineno-match:
      :emphasize-lines: 3
      ```

Together with markers, ``lines`` counts from the first line they select:

.. markup-example::

   .. rst-example::

      .. literalinclude:: ../shared/press.py
         :language: python
         :start-at: def press
         :end-at: return
         :lines: 1,2
         :lineno-match:

   .. myst-example::

      ```{literalinclude} ../shared/press.py
      :language: python
      :start-at: def press
      :end-at: return
      :lines: 1,2
      :lineno-match:
      ```

Adding lines
------------

The options ``prepend`` and ``append`` make an excerpt stand on its own:

.. markup-example::

   .. rst-example::

      .. literalinclude:: ../shared/press.py
         :language: python
         :start-at: def main
         :end-at: return
         :prepend: from cider import press
         :append: # ... and so on

   .. myst-example::

      ```{literalinclude} ../shared/press.py
      :language: python
      :start-at: def main
      :end-at: return
      :prepend: from cider import press
      :append: "# ... and so on"
      ```

Showing a change
----------------

The ``diff`` option names the older file:

.. markup-example::

   .. rst-example::

      .. literalinclude:: ../shared/press.py
         :diff: ../shared/press_before.py

   .. myst-example::

      ```{literalinclude} ../shared/press.py
      :diff: ../shared/press_before.py
      ```

Here the newer file is written by another rule:

.. markup-example::

   .. rst-example::

      .. literalinclude:: ../data/generated_harvest.csv
         :diff: ../data/fruits.csv

   .. myst-example::

      ```{literalinclude} ../data/generated_harvest.csv
      :diff: ../data/fruits.csv
      ```

Caption and label
-----------------

.. markup-example::

   .. rst-example::

      .. literalinclude:: ../shared/press.py
         :language: python
         :lines: 14-16
         :caption: Where the program starts
         :name: press-main

      Everything begins in :ref:`press-main`.

   .. myst-example::

      ```{literalinclude} ../shared/press.py
      :language: python
      :lines: 14-16
      :caption: Where the program starts
      :name: press-main
      ```

      Everything begins in {ref}`press-main`.

Differences from Sphinx
-----------------------

- ``pyobject`` is not supported. Put markers around the object instead.
- ``dedent`` removes only spaces, never text.
- ``lineno-match`` cannot number ``lines`` that leave a gap.
- When two options contradict each other, one of them is reported and ignored.
  Sphinx shows nothing at all.
- The path that an empty ``caption`` shows is never read as markup.
- ``encoding`` takes UTF-8 only.
- The file has to be declared in ``parse_data``.

See also
--------

- :doc:`../structure/includes`, for a file of reStructuredText or Markdown.
- :doc:`doctests`, for examples that are tested.
