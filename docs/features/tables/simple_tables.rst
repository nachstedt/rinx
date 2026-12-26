.. _simple-tables:

Simple tables
=============

Lines of ``=`` mark the columns, and the text lines up below them. A second
line of ``=`` ends the header. In Markdown, ``|`` divides the columns, and nothing has
to line up:

.. markup-example::

   .. rst-example::

      ======  ===========================
      Fruit   Notes
      ======  ===========================
      Apple   Crisp, keeps well.
      Pear    Eat it the day you pick it.
      ======  ===========================

   .. myst-example::

      | Fruit | Notes |
      | ----- | ----- |
      | Apple | Crisp, keeps well. |
      | Pear  | Eat it the day you pick it. |

A table drawn in Markdown always has one header row, its cells hold one line of text
each, and none spans another. For more, use a :doc:`list table <list_table>`. To
join cells, draw a grid table in :doc:`{eval-rst} <../markdown/other_text>`.

Without a header
----------------

In reStructuredText, the header can be left out. A line whose first column is blank
continues the row above it:

.. rst-example::

   ======  =======================
   Apple   Red
   Quince  Yellow, with grey fluff
           until you rub it off
   ======  =======================

Cells across columns
--------------------

In reStructuredText, a line of ``-`` below a row joins the columns it runs under:

.. rst-example::

   ======  =======  =======
   Baskets by time of day
   ------------------------
   Fruit   Morning  Evening
   ======  =======  =======
   Apple   12       8
   Pear    5        6
   ======  =======  =======

A cell cannot span rows; for that, draw a :doc:`grid table <tables>`.

What fits in a cell
-------------------

In reStructuredText, a cell holds whatever a page does. A blank line starts a new
paragraph or list item in it:

.. rst-example::

   ======  ==========================
   Season  Work
   ======  ==========================
   Spring  Watch the *blossoms*.
   Autumn  - Pick the apples.

           - Then the ``pears``, see
             :ref:`list-tables`.
   ======  ==========================

The last column has no end: text may run past its border. In Markdown, that holds for
every column:

.. markup-example::

   .. rst-example::

      ======  =====
      Fruit   Notes
      ======  =====
      Quince  Hard and sour until it is cooked, and then nothing beats it.
      ======  =====

   .. myst-example::

      | Fruit  | Notes |
      | ------ | ----- |
      | Quince | Hard and sour until it is cooked, and then nothing beats it. |

In reStructuredText, a wide East Asian character takes two columns, as in a grid
table.

See also
--------

:doc:`table_directive`, to give a simple table a title, a width or a label.
