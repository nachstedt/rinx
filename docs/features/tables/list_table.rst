.. _list-tables:

List tables
===========

The ``list-table`` directive writes a table as a list of rows, each of them a list of
cells. Nothing has to line up, so it suits long texts and tables that change
often.

.. markup-example::

   .. rst-example::

      .. list-table::
         :header-rows: 1

         * - Fruit
           - Notes
         * - Apple
           - Crisp, keeps well.
         * - Pear
           - Best eaten on the day it is picked.

   .. myst-example::

      ```{list-table}
      :header-rows: 1

      * - Fruit
        - Notes
      * - Apple
        - Crisp, keeps well.
      * - Pear
        - Best eaten on the day it is picked.
      ```

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Option
     - Effect
   * - ``header-rows``
     - How many rows are the header.
   * - ``stub-columns``
     - How many columns are the header of their row.
   * - ``widths``
     - The columns' relative widths, such as ``20 80``. ``auto`` and ``grid``
       leave them to the browser.
   * - ``width``
     - The table's own width, such as ``60%``.
   * - ``align``
     - ``left``, ``center`` or ``right``.
   * - ``name``
     - A label to link to.
   * - ``class``
     - Classes for your own stylesheet.

Title and row headers
---------------------

The argument is the title, with inline markup. The ``stub-columns`` option sets the
first columns apart, just as ``header-rows`` does the first rows:

.. markup-example::

   .. rst-example::

      .. list-table:: Baskets picked by *noon*
         :header-rows: 1
         :stub-columns: 1

         * -
           - Saturday
           - Sunday
         * - Apples
           - 12
           - 8
         * - Pears
           - 5
           - 6

   .. myst-example::

      ```{list-table} Baskets picked by *noon*
      :header-rows: 1
      :stub-columns: 1

      * -
        - Saturday
        - Sunday
      * - Apples
        - 12
        - 8
      * - Pears
        - 5
        - 6
      ```

Width and place
---------------

.. markup-example::

   .. rst-example::

      .. list-table::
         :width: 60%
         :widths: 20 80
         :align: center

         * - Quince
           - Hard, sour, and worth it.

   .. myst-example::

      ```{list-table}
      :width: 60%
      :widths: 20 80
      :align: center

      * - Quince
        - Hard, sour, and worth it.
      ```

Linking to a table
------------------

.. markup-example::

   .. rst-example::

      .. list-table:: Tools in the shed
         :name: shed-tools

         * - Ladder
           - 2
         * - Shears
           - 5

      Everything you need is in :ref:`shed-tools`.

   .. myst-example::

      ```{list-table} Tools in the shed
      :name: shed-tools

      * - Ladder
        - 2
      * - Shears
        - 5
      ```

      Everything you need is in {ref}`shed-tools`.

What fits in a cell
-------------------

A cell holds whatever a page does, even the description of a function or
attribute, which can then be linked to:

.. markup-example::

   .. rst-example::

      .. list-table::

         * - .. py:attribute:: Basket.weight

           - The weight in kilograms, without the basket.
         * - Before you pick

           - 1. Set :py:attr:`Basket.weight` to zero.
             2. Choose a tree.

   .. myst-example::

      ````{list-table}
      * - ```{py:attribute} Basket.weight
          ```
        - The weight in kilograms, without the basket.
      * - Before you pick
        - 1. Set {py:attr}`Basket.weight` to zero.
          2. Choose a tree.
      ````

See also
--------

:doc:`csv_table`, for data that already exists as a file.
