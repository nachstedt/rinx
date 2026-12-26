.. _entity-charts:

Charts
======

Two directives count entities and draw the numbers. rinx draws the charts
itself, so you need not allow diagrams for them.

Pie charts
----------

Each line of an ``entity-pie`` directive is a :ref:`filter <entity-filters>`, and its
slice is as large as the number of entities it selects. ``needpie`` is the
name of sphinx-needs for it.

.. markup-example::

   .. rst-example::

      .. entity-pie:: Requirements by status
         :labels: Open, In progress, Closed
         :legend:

         type == "req" and status == "open"
         type == "req" and status == "in_progress"
         type == "req" and status == "closed"

   .. myst-example::

      ```{entity-pie} Requirements by status
      :labels: Open, In progress, Closed
      :legend:

      type == "req" and status == "open"
      type == "req" and status == "in_progress"
      type == "req" and status == "closed"
      ```

A line can also be a number, for things that are not entities. In Markdown, put the
whole list of colours in quotation marks if it holds a ``#``, which starts a comment
there:

.. markup-example::

   .. rst-example::

      .. entity-pie:: Where the apples go
         :labels: Cider, Pies, Wasps
         :colors: #dd852c, #55a868, #f2c94c
         :width: 320px
         :caption: Apples of last year, in baskets
         :name: apples-pie

         40
         12
         3

      The wasps of :ref:`apples-pie` came uninvited.

   .. myst-example::

      ```{entity-pie} Where the apples go
      :labels: Cider, Pies, Wasps
      :colors: "#dd852c, #55a868, #f2c94c"
      :width: 320px
      :caption: Apples of last year, in baskets
      :name: apples-pie

      40
      12
      3
      ```

      The wasps of {ref}`apples-pie` came uninvited.

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Option
     - Effect
   * - ``labels``
     - The names of the slices, in the order of the lines.
   * - ``legend``
     - Shows a list of the slices with their numbers.
   * - ``filter``
     - Counts only the entities that this filter selects as well.
   * - ``colors``
     - The colours of the slices, such as ``#4c72b0``, ``#abc`` or ``green``.
       A short list starts again from its beginning.
   * - ``text_color``
     - The colour of the percentages.
   * - ``caption``, ``name``, ``align``, ``width``, ``scale``,
       ``class``
     - As on every :ref:`diagram <diagrams>`.

Bar charts
----------

Each line of an ``entity-bar`` directive is a row of numbers or filters, separated by
commas. ``needbar`` is the name of sphinx-needs for it.

.. markup-example::

   .. rst-example::

      .. entity-bar:: Requirements with and without tags
         :filter: type == "req"
         :xlabels: FROM_DATA
         :ylabels: FROM_DATA
         :legend:

         , With, Without
         Cellar, owner=="cellar" and tags, owner=="cellar" and not tags
         Workshop, owner=="workshop" and tags, owner=="workshop" and not tags

   .. myst-example::

      ```{entity-bar} Requirements with and without tags
      :filter: type == "req"
      :xlabels: FROM_DATA
      :ylabels: FROM_DATA
      :legend:

      , With, Without
      Cellar, owner=="cellar" and tags, owner=="cellar" and not tags
      Workshop, owner=="workshop" and tags, owner=="workshop" and not tags
      ```

``FROM_DATA`` takes the names from the first line and from the first entry of
each line. You can also write them in the options:

.. markup-example::

   .. rst-example::

      .. entity-bar:: Baskets picked
         :xlabels: August, September, October
         :ylabels: Apples, Pears
         :x_axis_title: Month
         :y_axis_title: Baskets
         :stacked:
         :show_sum:
         :show_top_sum:
         :legend:

         14, 40, 22
         6, 11, 0

   .. myst-example::

      ```{entity-bar} Baskets picked
      :xlabels: August, September, October
      :ylabels: Apples, Pears
      :x_axis_title: Month
      :y_axis_title: Baskets
      :stacked:
      :show_sum:
      :show_top_sum:
      :legend:

      14, 40, 22
      6, 11, 0
      ```

.. markup-example::

   .. rst-example::

      .. entity-bar:: Baskets per picker
         :xlabels: Ada, Bruno, Cleo
         :ylabels: Baskets
         :horizontal:
         :show_top_sum:
         :colors: #55a868
         :width: 420px

         31, 24, 38

   .. myst-example::

      ```{entity-bar} Baskets per picker
      :xlabels: Ada, Bruno, Cleo
      :ylabels: Baskets
      :horizontal:
      :show_top_sum:
      :colors: "#55a868"
      :width: 420px

      31, 24, 38
      ```

.. list-table::
   :header-rows: 1
   :widths: 35 65

   * - Option
     - Effect
   * - ``xlabels``, ``ylabels``
     - The names of the columns and of the rows, or ``FROM_DATA``.
   * - ``legend``
     - Shows which colour is which row.
   * - ``stacked``
     - Puts the rows on top of each other instead of side by side.
   * - ``horizontal``
     - Draws the bars from left to right.
   * - ``transpose``
     - Swaps rows and columns.
   * - ``show_sum``
     - Writes the number into each bar.
   * - ``show_top_sum``
     - Writes the number, or the sum of the stack, at the end of the bar.
   * - ``x_axis_title``, ``y_axis_title``
     - Names the axes.
   * - ``xlabels_rotation``, ``ylabels_rotation``, ``sum_rotation``
     - Turns the names or numbers by so many degrees.
   * - ``separator``
     - What separates the entries of a line, if not a comma.
   * - ``filter``, ``text_color``
     - As on a pie chart.
   * - ``colors``
     - The colours of the rows. After a short list, rinx goes on with its own.
   * - ``caption``, ``name``, ``align``, ``width``, ``scale``,
       ``class``
     - As on every :ref:`diagram <diagrams>`.

If a filter holds a comma itself, choose another ``separator``. The labels in
the options are always separated by commas.

Differences from sphinx-needs
-----------------------------

- A chart in which everything counts zero gets a warning and is not drawn.
- If the number of labels does not fit, or a line is too short, you get a
  warning and a chart. sphinx-needs stops the build.
- Degrees have to be whole numbers.
- ``style``, ``tags``, ``status``, ``types`` and ``cypher`` are not
  supported on either chart.
- On a pie chart, ``explode``, ``shadow``, ``filter-func`` and
  ``filter_warning`` are not supported either.

See also
--------

- :ref:`diagnostics`: the codes that start with ``entity-pie.`` and
  ``entity-bar.``.
