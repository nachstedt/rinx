.. _grid-index:

Grids
=====

The ``grid`` directive puts content side by side, and each ``grid-item`` in it is
one cell. The argument says how many cells share a row. Both come from
sphinx-design and need no setup.

.. markup-example::

   .. rst-example::

      .. grid:: 2
         :gutter: 3

         .. grid-item::

            **Apples** are picked from August on.

         .. grid-item::

            **Pears** need a week longer.

   .. myst-example::

      ````{grid} 2
      :gutter: 3

      ```{grid-item}
      **Apples** are picked from August on.
      ```

      ```{grid-item}
      **Pears** need a week longer.
      ```
      ````

A cell holds anything but a section title, also another grid.

.. _grid-columns:

Columns that follow the screen
------------------------------

Four numbers instead of one set the cells per row for phones, tablets, laptops
and wide screens. Make the window narrower to see it:

.. markup-example::

   .. rst-example::

      .. grid:: 1 2 3 4
         :gutter: 2

         .. grid-item::
            :outline:

            Spring

         .. grid-item::
            :outline:

            Summer

         .. grid-item::
            :outline:

            Autumn

         .. grid-item::
            :outline:

            Winter

   .. myst-example::

      ````{grid} 1 2 3 4
      :gutter: 2

      ```{grid-item}
      :outline:

      Spring
      ```

      ```{grid-item}
      :outline:

      Summer
      ```

      ```{grid-item}
      :outline:

      Autumn
      ```

      ```{grid-item}
      :outline:

      Winter
      ```
      ````

Without an argument, the cells share one row evenly.

Wide and narrow cells
---------------------

A row is twelve columns wide, and the option ``columns`` says how many of them a cell
takes. ``auto`` takes as many as its content needs:

.. markup-example::

   .. rst-example::

      .. grid:: 12
         :gutter: 2

         .. grid-item::
            :columns: 8
            :outline:

            The orchard

         .. grid-item::
            :columns: 4
            :outline:

            The shed

         .. grid-item::
            :columns: auto
            :outline:

            The gate

   .. myst-example::

      ````{grid} 12
      :gutter: 2

      ```{grid-item}
      :columns: 8
      :outline:

      The orchard
      ```

      ```{grid-item}
      :columns: 4
      :outline:

      The shed
      ```

      ```{grid-item}
      :columns: auto
      :outline:

      The gate
      ```
      ````

.. _grid-spacing:

Spacing
-------

The option ``gutter`` is the space between the contents of two cells, ``margin``
the space outside a grid or cell, and ``padding`` the space inside it. Each is a
step from 0 to 5:

.. markup-example::

   .. rst-example::

      .. grid:: 2
         :gutter: 0

         .. grid-item::
            :outline:

            No gutter,

         .. grid-item::
            :outline:

            no distance.

      .. grid:: 2
         :gutter: 5
         :margin: 4 4 0 0
         :padding: 3
         :outline:

         .. grid-item::
            :outline:

            The widest gutter,

         .. grid-item::
            :outline:
            :padding: 3

            and some padding.

   .. myst-example::

      ````{grid} 2
      :gutter: 0

      ```{grid-item}
      :outline:

      No gutter,
      ```

      ```{grid-item}
      :outline:

      no distance.
      ```
      ````

      ````{grid} 2
      :gutter: 5
      :margin: 4 4 0 0
      :padding: 3
      :outline:

      ```{grid-item}
      :outline:

      The widest gutter,
      ```

      ```{grid-item}
      :outline:
      :padding: 3

      and some padding.
      ```
      ````

Four values mean *phone, tablet, laptop, wide screen* for a gutter, but *top,
bottom, left, right* for a margin or padding. A margin can also be ``auto``.

.. _grid-alignment:

Order and alignment
-------------------

The option ``child-align`` places a cell's content along the cell: ``start``,
``center``, ``end``, ``justify`` or ``spaced``. ``child-direction`` with
the value ``row`` lays
the content out across the cell instead of down it. ``reverse`` on the grid draws the
cells from right to left:

.. markup-example::

   .. rst-example::

      .. grid:: 3
         :gutter: 2
         :reverse:

         .. grid-item::
            :outline:

            Written first,

            drawn last.

         .. grid-item::
            :outline:
            :child-align: center

            In the middle.

         .. grid-item::
            :outline:
            :child-align: spaced
            :child-direction: row

            Left

            Right

   .. myst-example::

      ````{grid} 3
      :gutter: 2
      :reverse:

      ```{grid-item}
      :outline:

      Written first,

      drawn last.
      ```

      ```{grid-item}
      :outline:
      :child-align: center

      In the middle.
      ```

      ```{grid-item}
      :outline:
      :child-align: spaced
      :child-direction: row

      Left

      Right
      ```
      ````

.. _grid-nesting:

Grids in grids
--------------

In Markdown, each fence needs more backquotes than those inside it:

.. markup-example::

   .. rst-example::

      .. grid:: 2
         :gutter: 3

         .. grid-item::
            :outline:

            .. note:: A box in a cell.

         .. grid-item::
            :outline:

            .. grid:: 2
               :gutter: 1

               .. grid-item::
                  :outline:

                  Left

               .. grid-item::
                  :outline:

                  Right

   .. myst-example::

      ``````{grid} 2
      :gutter: 3

      `````{grid-item}
      :outline:

      ```{note}
      A box in a cell.
      ```
      `````

      `````{grid-item}
      :outline:

      ````{grid} 2
      :gutter: 1

      ```{grid-item}
      :outline:

      Left
      ```

      ```{grid-item}
      :outline:

      Right
      ```
      ````
      `````
      ``````

All options
-----------

.. list-table::
   :header-rows: 1
   :widths: 30 20 50

   * - Option
     - On
     - Effect
   * - ``gutter``
     - grid
     - Space between the cells' contents: 0 to 5, once or per screen width.
   * - ``reverse``
     - grid
     - Draws the cells from right to left.
   * - ``margin``, ``padding``
     - grid, cell
     - Space outside and inside: 0 to 5, once or per side.
   * - ``outline``
     - grid, cell
     - Draws a border.
   * - ``columns``
     - cell
     - How many columns it takes: 1 to 12 or ``auto``, once or per screen
       width.
   * - ``child-direction``
     - cell
     - ``column`` or ``row``.
   * - ``child-align``
     - cell
     - ``start``, ``end``, ``center``, ``justify`` or ``spaced``.
   * - ``class-container``, ``class-row``
     - grid
     - Classes for your own stylesheet.
   * - ``class``
     - cell
     - Classes for your own stylesheet.

Differences from Sphinx
-----------------------

Compared with sphinx-design:

- The ``card`` and ``grid-item-card`` directives are not supported.
- ``sd_custom_directives`` and per-directive option defaults are not
  supported.
- The screen widths at which the columns change are Bootstrap's;
  sphinx-design's stylesheet is not bundled.

See also
--------

:doc:`button_link`, to make a whole cell clickable.
