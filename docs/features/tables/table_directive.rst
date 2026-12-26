.. _table-directive:

A title for a drawn table
=========================

The ``table`` directive goes around a :doc:`grid <tables>` or :doc:`simple table
<simple_tables>`, or in Markdown around a table drawn with ``|``. It adds what
the drawing has no room for: a title, a width, a place on the page, a label. The title
is inline markup:

.. markup-example::

   .. rst-example::

      .. table:: Baskets picked by *noon*

         ======  =======
         Fruit   Baskets
         ======  =======
         Apples  12
         Pears   5
         ======  =======

   .. myst-example::

      ```{table} Baskets picked by *noon*
      | Fruit  | Baskets |
      | ------ | ------- |
      | Apples | 12      |
      | Pears  | 5       |
      ```

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 22 78

   * - Option
     - Effect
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

Width and place
---------------

.. markup-example::

   .. rst-example::

      .. table::
         :width: 60%
         :widths: 20 80
         :align: center

         +--------+----------------------------+
         | Fruit  | Notes                      |
         +========+============================+
         | Quince | Hard, sour, and worth it.  |
         +--------+----------------------------+

   .. myst-example::

      ```{table}
      :width: 60%
      :widths: 20 80
      :align: center

      | Fruit  | Notes                     |
      | ------ | ------------------------- |
      | Quince | Hard, sour, and worth it. |
      ```

Linking to a table
------------------

.. markup-example::

   .. rst-example::

      .. table:: Opening hours
         :name: orchard-hours

         ======  =====
         Season  Hours
         ======  =====
         Summer  8–20
         Winter  10–16
         ======  =====

      We are open all year, see :ref:`orchard-hours`.

   .. myst-example::

      ```{table} Opening hours
      :name: orchard-hours

      | Season | Hours |
      | ------ | ----- |
      | Summer | 8–20  |
      | Winter | 10–16 |
      ```

      We are open all year, see {ref}`orchard-hours`.

With ``numfig = true`` a table that has a title is numbered, and
the :doc:`numref <../links/numref>` role shows the number.

See also
--------

:doc:`list_table` and :doc:`csv_table` take the same options directly.
