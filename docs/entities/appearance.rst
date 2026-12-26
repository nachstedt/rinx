.. _entity-appearance:

How entities look
=================

Without any setting, an entity is a box with its type, title, id and text. The
values, sections and connections unfold when a reader clicks on *Details*.

.. markup-example::

   .. rst-example::

      .. req:: Cider is served cold
         :id: REQ_COLD
         :owner: cellar
         :tags: comfort

         Below ten degrees, in the shade.

   .. myst-example::

      ```{req} Cider is served cold
      :id: REQ_COLD
      :owner: cellar
      :tags: comfort

      Below ten degrees, in the shade.
      ```

To show everything at once, set this in the site's ``rinx.toml``:

.. code-block:: toml

   collapse_entities = false

Colours and borders
-------------------

Your own stylesheet can change the boxes, all of them or those of one type:

.. code-block:: css

   .entity-req {
     border-left: 4px solid darkgreen;
   }

.. list-table::
   :header-rows: 1
   :widths: 40 60

   * - Class
     - Part
   * - ``entity``, ``entity-<type>``
     - The box.
   * - ``entity-header``
     - The type, the title and the id.
   * - ``entity-attributes``
     - The values.
   * - ``entity-content``
     - The text.
   * - ``entity-section``, ``entity-section-<name>``
     - A section.
   * - ``entity-links``, ``entity-link-label``, ``entity-link-list``
     - The connections.

A template for a type
---------------------

A type need not look like a box at all. A harvest reads like a sentence:

.. markup-example::

   .. rst-example::

      .. harvest:: Bramley, 340 kg, 2026-09-14

         It rained, but nobody minded.

   .. myst-example::

      ```{harvest} Bramley, 340 kg, 2026-09-14
      It rained, but nobody minded.
      ```

The schema names the template, and the site brings the file:

.. code-block:: toml

   [[entity_type]]
   name = "harvest"
   template = "entity_harvest.html"

.. code-block:: python

   rinx_site(
       name = "site",
       entity_schema = "entities.toml",
       entity_templates = ["entity_harvest.html"],
       deps = [":docs"],
   )

This is the whole template:

.. literalinclude:: entity_harvest.html
   :language: jinja

Templates are written in `Jinja <https://jinja.palletsprojects.com/>`__. They
know these names:

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Name
     - What it holds
   * - ``id``, ``type``, ``label``, ``title``
     - What the entity is. There may be no ``title``.
   * - ``anchor``
     - The ``id`` attribute that links lead to. Put it on your outermost
       element.
   * - ``attributes``
     - The values by name, as text.
   * - ``content``
     - The text, as HTML.
   * - ``sections``
     - The sections by name. Each is a list of HTML texts, since a section may
       occur more than once.
   * - ``section_list``
     - The same sections in the order of the schema, each with ``name``,
       ``label`` and ``body``.
   * - ``outgoing``, ``incoming``
     - The connections and the back-links by name. Each is a list of entities
       with ``id`` and ``href``.
   * - ``history``
     - The changes made by :doc:`updates <updates>`.
   * - ``labels``
     - The labels of the schema: ``labels.attributes``, ``labels.sections`` and
       ``labels.relations``, by name.

In the names of sections and relations, write ``_`` for ``-``:
``sections.verification_criteria``. Texts and sections are ready to use;
everything else is escaped for you.

If the site does not bring a template that the schema names, the build stops.

See also
--------

- :ref:`rules`, for the ``css`` and the ``template`` of the whole site.
