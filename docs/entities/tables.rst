.. _entity-tables:

Tables and filters
==================

The ``entity-table`` directive lists entities from the whole site, wherever they are
written. ``needtable`` is the name of sphinx-needs for it.

.. markup-example::

   .. rst-example::

      .. entity-table::
         :filter: type == "req" and status != "closed"
         :columns: id, title, status, verified_by
         :sort: title

   .. myst-example::

      ```{entity-table}
      :filter: type == "req" and status != "closed"
      :columns: id, title, status, verified_by
      :sort: title
      ```

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Option
     - Effect
   * - ``filter``
     - Which entities to list. Without it, all of them.
   * - ``columns``
     - The fields to show. Without it, ``id``, ``type`` and ``title``.
   * - ``sort``
     - The field to sort by. Without it, the id.
   * - ``widths``, ``colwidths``
     - The widths of the columns, relative to each other. The two are the same.
   * - ``width``, ``align``, ``class``, ``name``
     - As on every :doc:`table <../features/tables/index>`, but a ``class`` stays
       as written, as in sphinx-needs.

.. markup-example::

   .. rst-example::

      .. entity-table::
         :filter: "safety" in tags
         :columns: title, owner, tags
         :sort: owner
         :colwidths: 60, 20, 20
         :name: safety-first

      See :ref:`safety-first`.

   .. myst-example::

      ```{entity-table}
      :filter: '"safety" in tags'
      :columns: title, owner, tags
      :sort: owner
      :colwidths: 60, 20, 20
      :name: safety-first
      ```

      See {ref}`safety-first`.

Ids and titles link to the entity, and connections link to the entities they
lead to. A table without a single entity shows its headings and gets a warning.

.. _entity-fields:

Fields
------

Columns, filters and ``sort`` use the same names: those of the attributes,
relations and back-links that the :doc:`schema <schema>` declares, and five that every
entity has.

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Field
     - Value
   * - ``id``
     - The id.
   * - ``type``
     - The name of the directive, such as ``req``.
   * - ``type_name``
     - The label of the type, such as ``Requirement``.
   * - ``title``
     - The title, if the type has one.
   * - ``docname``
     - The document that holds the entity.

An entity whose type does not have a field simply has no value there. A field
that no type has gets a warning.

.. _entity-filters:

Filters
-------

Filters are written like conditions in Python. They mean the same in tables,
charts, diagrams, updates and imports.

.. list-table::
   :header-rows: 1
   :widths: 55 45

   * - Filter
     - Selects
   * - ``status == "open"``
     - Entities with this status.
   * - ``status != "open"``
     - All others, also those without a status.
   * - ``"motor" in tags``
     - Entities with this tag. In a text, ``in`` looks for a part of it.
   * - ``"motor" not in tags``
     - All others.
   * - ``owner is None``
     - Entities without an owner. The opposite is ``is not None``.
   * - ``verified_by``
     - Entities that have a value there.
   * - ``id.startswith("REQ_")``
     - Entities whose id starts like this. There is ``endswith``, too.
   * - ``type == "req" and not (tags or owner)``
     - Conditions combined with ``and``, ``or``, ``not`` and brackets.

Values are texts in double or single quotes, whole numbers, ``True`` and
``False``.

In Markdown, an option whose value starts with a quotation mark needs another kind of
quotation marks around it: ``:filter: '"motor" in tags'``.

.. markup-example::

   .. rst-example::

      .. entity-table::
         :filter: type == "req" and not verified_by
         :columns: id, title, owner

   .. myst-example::

      ```{entity-table}
      :filter: type == "req" and not verified_by
      :columns: id, title, owner
      ```

A filter that rinx cannot read gets a warning that names the problem, and the
table then lists everything. These are not supported:

.. list-table::
   :header-rows: 1
   :widths: 45 55

   * - Not supported
     - Instead
   * - ``status != None``
     - ``status is not None``
   * - ``need.id == "REQ_1"``
     - ``id == "REQ_1"``
   * - ``a && b``
     - ``a and b``
   * - ``len(tags) > 0``
     - ``tags``
   * - ``title.lower() == "press"``
     - Only ``startswith`` and ``endswith`` can be called.
   * - ``priority > 2``
     - Values cannot be compared by size.
   * - ``[n for n in needs]``, ``[[copy('id')]]``
     - Neither comprehensions nor dynamic functions exist.

Differences from sphinx-needs
-----------------------------

- Filters are not Python but the language above.
- Rows are sorted by id unless you write ``sort``.
- ``style`` can only be ``table``; ``datatables`` is refused.
- ``show_filters``, ``show_parts``, ``filter-func``,
  ``filter_warning``, ``cypher``, ``export_id``, ``max_items``,
  ``page_size``, ``sort_by``, ``style_row``, ``style_col``, ``tags``,
  ``status`` and ``types`` are not supported.
- There is no ``needlist`` directive.

See also
--------

- :doc:`charts` and :doc:`flowcharts`, for other answers to the same question.
- :ref:`diagnostics`: the codes that start with ``entity-table.``.
