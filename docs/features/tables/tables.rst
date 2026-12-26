.. _grid-tables:

Grid tables
===========

A grid table is drawn with ``+``, ``-``, ``=`` and ``|``. It takes the most
typing, and in return its cells may span rows and columns. The line of ``=``
ends the header. In Markdown, a line of ``-`` below the first row does, and the ``|``
need not line up:

.. markup-example::

   .. rst-example::

      +--------+--------+---------+
      | Fruit  | Colour | Baskets |
      +========+========+=========+
      | Apple  | Red    | 12      |
      +--------+--------+---------+
      | Quince | Yellow | 3       |
      +--------+--------+---------+

   .. myst-example::

      | Fruit  | Colour | Baskets |
      | ------ | ------ | ------- |
      | Apple  | Red    | 12      |
      | Quince | Yellow | 3       |

The rest of this page is about reStructuredText. A table drawn in Markdown always
has one header row, its cells hold one line of text each, and none spans another.
For more, use a :doc:`list table <list_table>`. To join cells, draw a grid table in
:doc:`{eval-rst} <../markdown/other_text>`.

Without a line of ``=``, every row is an ordinary one:

.. rst-example::

   +--------+--------+
   | Apple  | Red    |
   +--------+--------+
   | Quince | Yellow |
   +--------+--------+

The borders have to line up in every row. A table whose borders do not is
reported and shown as its source.

Cells across columns and rows
-----------------------------

Leave out a border to join the cells on both sides of it:

.. rst-example::

   +---------+-----------+-----------+
   | Tree    | Spring    | Autumn    |
   +=========+===========+===========+
   | Apple   | Blossoms  | Harvest   |
   +---------+           +-----------+
   | Pear    | in April  | Harvest   |
   +---------+-----------+-----------+
   | Walnut  | Leave it alone.       |
   +---------+-----------------------+

This works in the header as well, for columns under a shared title:

.. rst-example::

   +--------+-------------------+
   |        | Baskets           |
   | Fruit  +---------+---------+
   |        | Morning | Evening |
   +========+=========+=========+
   | Apple  | 12      | 8       |
   +--------+---------+---------+

What fits in a cell
-------------------

A cell holds whatever a page does: paragraphs, lists, literals, notes. Only
the drawn borders divide the table, so a ``|`` or ``+`` in the text is just
text:

.. rst-example::

   +--------------+------------------------+
   | Before       | - Sharpen the shears.  |
   | winter       | - Empty the *barrels*. |
   +--------------+------------------------+
   | Mixing ratio | 3 + 1, or ``3 | 1``    |
   +--------------+------------------------+

Wide characters
---------------

Borders line up by the width of what is shown: a wide East Asian character
takes two columns, and a combining accent none.

.. rst-example::

   +--------+--------+
   | 林檎   | Apple  |
   +--------+--------+
   | Café   | Coffee |
   +--------+--------+

See also
--------

:doc:`table_directive`, to give a grid table a title, a width or a label.
