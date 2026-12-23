.. _simple-tables:

Simple tables
=============

Lines of ``=`` mark the columns, and the text lines up below them. A second
line of ``=`` ends the header:

.. rst-example::

   ======  =========================
   Fruit   Notes
   ======  =========================
   Apple   Crisp, keeps well.
   Pear    Best eaten on the day it
           is picked.
   ======  =========================

A line whose first column is blank continues the row above it.

Without a header
----------------

.. rst-example::

   ======  ======
   Apple   Red
   Quince  Yellow
   ======  ======

Cells across columns
--------------------

A line of ``-`` below a row joins the columns it runs under:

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

A cell holds whatever a page does. A blank line starts a new paragraph or list
item in it:

.. rst-example::

   ======  ==========================
   Season  Work
   ======  ==========================
   Spring  Watch the *blossoms*.
   Autumn  - Pick the apples.

           - Then the ``pears``, see
             :ref:`list-tables`.
   ======  ==========================

The last column has no end: text may run past its border.

.. rst-example::

   ======  =====
   Fruit   Notes
   ======  =====
   Quince  Hard and sour until it is cooked, and then nothing beats it.
   ======  =====

As in a grid table, a wide East Asian character takes two columns.

See also
--------

:doc:`table_directive`, to give a simple table a title, a width or a label.
