.. _entity-flowcharts:

Flowcharts
==========

The ``entity-flow`` directive draws the entities that a :ref:`filter <entity-filters>`
selects, and the relations between them. Each box is a link to its entity.
``needflow`` is the name of sphinx-needs for it.

.. markup-example::

   .. rst-example::

      .. entity-flow::
         :filter: "LID" in id or type == "impl"
         :show-link-names:

   .. myst-example::

      ```{entity-flow}
      :filter: '"LID" in id or type == "impl"'
      :show-link-names:
      ```

**Bazel setup:** set ``diagrams = True`` on the library, as for every
:ref:`compiled diagram <diagrams>`.

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Option
     - Effect
   * - ``filter``
     - Which entities to draw. Without it, all of them.
   * - ``relations``
     - Which relations to draw, separated by commas. Without it, all of them.
       ``link_types`` is the name of sphinx-needs for it.
   * - ``show-link-names``
     - Writes the name of the relation beside each arrow.
   * - ``direction``
     - ``TB``, from top to bottom, or ``LR``, from left to right.
   * - ``config``
     - The name of PlantUML settings: one from ``[uml_configs]``, or
       ``lefttoright`` or ``toptobottom``.
   * - ``debug``
     - Also shows the text that PlantUML was given.
   * - ``caption``, ``name``, ``align``, ``width``, ``scale``,
       ``class``
     - As on every :ref:`diagram <diagrams>`.

.. markup-example::

   .. rst-example::

      .. entity-flow::
         :filter: (type == "req" and links) or (type == "spec" and linked_by)
         :relations: links
         :direction: LR
         :config: monochrome
         :caption: What the specifications are good for
         :name: spec-flow
         :align: center

      :ref:`spec-flow` leaves out what has no arrows.

   .. myst-example::

      ```{entity-flow}
      :filter: (type == "req" and links) or (type == "spec" and linked_by)
      :relations: links
      :direction: LR
      :config: monochrome
      :caption: What the specifications are good for
      :name: spec-flow
      :align: center
      ```

      {ref}`spec-flow` leaves out what has no arrows.

An arrow is drawn only if the filter selects both of its ends. A filter that
selects nothing gets a warning, and there is no diagram.

Differences from sphinx-needs
-----------------------------

- Without ``relations``, all relations are drawn, not only ``links``.
- Arrows to entities outside the filter are not drawn.
- ``direction`` cannot be ``RL`` or ``BT``.
- ``show_filters``, ``show_legend``, ``highlight``, ``border_color``,
  ``filter-func``, ``cypher``, ``filter_warning``, ``export_id``,
  ``max_items``, ``sort_by``, ``engine``, ``alt``, ``height``, the
  options that start with ``root_``, ``tags``, ``status`` and ``types``
  are not supported.

See also
--------

- :doc:`architecture`, for diagrams that you write yourself.
- :ref:`diagnostics`: the codes that start with ``entity-flow.``.
