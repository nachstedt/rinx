.. _entity-diagrams:

Architecture diagrams
=====================

The ``entity-diagram`` directive is a :ref:`PlantUML diagram <diagrams>` that can ask for
entities. Before PlantUML sees it, it is filled in as a `Jinja
<https://jinja.palletsprojects.com/>`__ template. ``needuml`` is the name of
sphinx-needs for it.

.. markup-example::

   .. rst-example::

      .. entity-diagram::
         :caption: What keeps your fingers safe

         {% for id in filter('"safety" in tags') %}
         {{ flow(id) }}
         {% endfor %}
         person You
         You -[hidden]-> REQ_LID

   .. myst-example::

      ```{entity-diagram}
      :caption: What keeps your fingers safe

      {% for id in filter('"safety" in tags') %}
      {{ flow(id) }}
      {% endfor %}
      person You
      You -[hidden]-> REQ_LID
      ```

When there is a new requirement with this tag, it appears in the diagram.

**Bazel setup:** set ``diagrams = True`` on the library, as for every
:ref:`compiled diagram <diagrams>`.

What a diagram can ask for
--------------------------

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Written
     - Result
   * - ``filter("…")``
     - The ids of the entities that a :ref:`filter <entity-filters>` selects.
   * - ``flow(id)``
     - A box for the entity, which is a link to it.
   * - ``ref(id, text)``
     - A link to the entity.
   * - ``need(id)``
     - The entity, to read its fields: ``need("REQ_LID").owner``. The names are
       those that :ref:`tables and filters <entity-fields>` use.
   * - ``needs``
     - All entities by id.
   * - ``uml(id, key)``
     - The diagram that an entity holds under this key.
   * - ``imports(id, relation)``
     - The diagrams of all entities that this one leads to.

A template that takes too much work or memory is reported, and draws nothing. In a
project with thousands of entities, do not call ``filter()`` for each of them: call it
once before the loop, or read the links of an entity from its fields, such as
``need(id).verified_by``.

.. markup-example::

   .. rst-example::

      .. entity-diagram::

         {{ flow('REQ_LID') }}
         note right of REQ_LID
           {{ need('REQ_LID').owner }} takes care of it
         end note
         {% for test in need('REQ_LID').verified_by %}
         {{ flow(test) }}
         {{ test }} --> REQ_LID : checks
         {% endfor %}

   .. myst-example::

      ```{entity-diagram}
      {{ flow('REQ_LID') }}
      note right of REQ_LID
        {{ need('REQ_LID').owner }} takes care of it
      end note
      {% for test in need('REQ_LID').verified_by %}
      {{ flow(test) }}
      {{ test }} --> REQ_LID : checks
      {% endfor %}
      ```

Diagrams inside entities
------------------------

An entity can hold its own picture. The ``entity-arch`` directive, or
``needarch`` in sphinx-needs, is written inside the entity and knows it as ``need``.
With a ``key``, other diagrams can use the picture:

.. markup-example::

   .. rst-example::

      .. req:: The press fits through the cellar door
         :id: REQ_DOOR
         :owner: cellar

         .. entity-arch::
            :key: outline

            node "{{ need.id }}" as {{ need.id }} {
              [Basket]
              [Motor]
            }

      .. entity-diagram::

         {{ uml('REQ_DOOR', 'outline') }}
         person Cellarman
         Cellarman --> REQ_DOOR : measures twice

   .. myst-example::

      ````{req} The press fits through the cellar door
      :id: REQ_DOOR
      :owner: cellar

      ```{entity-arch}
      :key: outline

      node "{{ need.id }}" as {{ need.id }} {
        [Basket]
        [Motor]
      }
      ```
      ````

      ```{entity-diagram}
      {{ uml('REQ_DOOR', 'outline') }}
      person Cellarman
      Cellarman --> REQ_DOOR : measures twice
      ```

This way, each part draws itself once, and the big picture is put together from
them. A diagram that ends up inside itself gets a warning that shows the way
round.

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Option
     - Effect
   * - ``key``
     - The name under which others find the diagram. Only on
       ``entity-arch``.
   * - ``extra``
     - Values for the template: ``name: value, other: value``.
   * - ``debug``
     - Also shows the text that PlantUML was given. Look here first when a
       diagram comes out wrong.
   * - ``config``
     - The name of PlantUML settings: one from ``[uml_configs]``, or
       ``lefttoright`` or ``toptobottom``.
   * - ``caption``, ``name``, ``align``, ``width``, ``scale``,
       ``class``
     - As on every :ref:`diagram <diagrams>`.

.. markup-example::

   .. rst-example::

      .. entity-diagram::
         :extra: place: Cellar, colour: LightYellow
         :config: lefttoright
         :debug:

         rectangle "{{ place }}" #{{ colour }} {
           {{ flow('REQ_COLD') }}
         }

   .. myst-example::

      ```{entity-diagram}
      :extra: place: Cellar, colour: LightYellow
      :config: lefttoright
      :debug:

      rectangle "{{ place }}" #{{ colour }} {
        {{ flow('REQ_COLD') }}
      }
      ```

A diagram in which nothing is left to draw gets a warning, and the page shows no
picture.

Differences from sphinx-needs
-----------------------------

- ``imports()`` needs the id of the entity to begin with.
- ``save`` is not supported. The output group ``diagram_sources`` of the
  ``rinx_site`` has the PlantUML text of all diagrams instead.
- Everything that is different for :ref:`PlantUML diagrams <diagrams>`.

See also
--------

- :doc:`flowcharts`, for diagrams that need no template.
- :ref:`diagnostics`: the codes that start with ``uml.``.
