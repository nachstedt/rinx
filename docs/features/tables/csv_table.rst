.. _csv-tables:

CSV tables
==========

``.. csv-table::`` makes a table of comma-separated values, written on the page
or read from a file.

.. rst-example::

   .. csv-table:: Baskets picked by *noon*
      :header: Fruit, Baskets

      Apples, 12
      Pears, 5

Every cell is parsed like a page, so inline markup, links and more work in it.

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Option
     - Effect
   * - ``:header:``
     - A header, written as CSV.
   * - ``:header-rows:``
     - How many rows of the data are header rows, below the one ``:header:``
       gives.
   * - ``:stub-columns:``
     - How many columns are the header of their row.
   * - ``:file:``
     - Reads the data from a file.
   * - ``:delim:``
     - The character between two cells: itself, ``tab``, ``space``, or a code
       such as ``0x3B``.
   * - ``:quote:``
     - The character around a cell, ``"`` by default.
   * - ``:escape:``
     - A character that escapes a quote inside a quoted cell.
   * - ``:keepspace:``
     - Keeps the spaces after a delimiter.
   * - ``:encoding:``
     - The file's encoding.
   * - ``:widths:``, ``:width:``, ``:align:``, ``:name:``, ``:class:``
     - As for a :doc:`list table <list_table>`.

From a file
-----------

``:file:`` is relative to the page:

.. rst-example::

   .. csv-table:: What we grow
      :header: Fruit, Colour
      :file: ../data/fruits.csv

**Bazel setup:** name the file in the library's ``parse_data``, or the build
does not see it:

.. code-block:: python

   rinx_library(
       name = "docs",
       srcs = glob(["*.rst"]),
       parse_data = ["data/fruits.csv"],
   )

A file that another rule generates works the same way. Declare its target, and
write its path as if it lay in the source tree. This table comes from a
``genrule``:

.. rst-example::

   .. csv-table::
      :header: Fruit, Colour
      :file: ../data/generated_harvest.csv

Commas, quotes and line breaks
------------------------------

A cell in quotes may hold commas and line breaks. Two quotes in a row stand for
one:

.. rst-example::

   .. csv-table::
      :header: Name, Note

      "Apple, Braeburn", A name with a comma.
      "The ""good"" pear", A name with quotes.
      "Quince", "Cook it.
      Then cook it again."

Other separators
----------------

.. rst-example::

   .. csv-table::
      :delim: ;
      :quote: '

      'Apple; Braeburn'; Red
      Quince; Yellow

   .. csv-table::
      :escape: \

      "The \"good\" pear", Green

Header rows and missing cells
-----------------------------

``:header:`` and ``:header-rows:`` add up. A row that is too short is filled
with empty cells:

.. rst-example::

   .. csv-table::
      :header: Fruit, Baskets, Notes
      :header-rows: 1
      :stub-columns: 1

      , by noon, for the cellar
      Apples, 12, Keep them dry.
      Pears, 5

Differences from Sphinx
-----------------------

- ``:url:`` is not supported: the build never fetches anything.
- ``:encoding:`` takes UTF-8 only.
- ``:delim:``, ``:quote:`` and ``:escape:`` have to be ASCII characters.
- ``:delim: tab`` also splits what is written on the page. docutils turns its
  tabs into spaces first, and makes one column of it.
- A ``:file:`` has to be declared in ``parse_data``.

See also
--------

:doc:`list_table`, for longer texts.
