.. _entities:

Entities
========

An entity is something your project keeps track of: a requirement, a test, a
risk, a component. You decide what kinds there are. Each kind becomes a
directive of its own, and rinx connects, lists, counts and draws what you write
with it.

You declare a kind in a file, the *schema*:

.. code-block:: toml

   [[entity_type]]
   name = "req"
   label = "Requirement"
   argument = { fields = ["title"] }

   [[entity_type.attribute]]
   name = "title"
   type = "string"

   [[entity_type.attribute]]
   name = "status"
   label = "Status"
   type = "enum"
   values = ["open", "in_progress", "closed"]

and then write it like any other directive, in reStructuredText or in Markdown:

.. markup-example::

   .. rst-example::

      .. req:: The press has an emergency stop
         :id: REQ_STOP
         :status: in_progress

         A red button, within reach of whoever fills the basket.

      Do not press apples without :req:`REQ_STOP`.

   .. myst-example::

      ```{req} The press has an emergency stop
      :id: REQ_STOP
      :status: in_progress

      A red button, within reach of whoever fills the basket.
      ```

      Do not press apples without {req}`REQ_STOP`.

.. markup-example::

   .. rst-example::

      .. entity-table::
         :filter: "stop" in title
         :columns: id, title, status

   .. myst-example::

      ```{entity-table}
      :filter: '"stop" in title'
      :columns: id, title, status
      ```

If you know sphinx-needs, you know most of this. Its directives work here
under their own names, too: see :doc:`sphinx_needs`.

.. rubric:: The basics

:doc:`writing`
   Write entities, give them ids, connect them and link to them.

:doc:`schema`
   Declare the kinds of entity your project has.

:doc:`updates`
   Change entities from another document.

:doc:`appearance`
   Change how entities look.

.. rubric:: Asking questions

:doc:`tables`
   List the entities that a filter selects.

:doc:`charts`
   Count them, in pie charts and bar charts.

:doc:`flowcharts`
   Draw them and the connections between them.

:doc:`sequence_diagrams`
   Draw the messages that components send each other.

:doc:`architecture`
   Draw your own diagrams from what the entities say.

.. rubric:: Coming from sphinx-needs

:doc:`sphinx_needs`
   What works, what is called differently, and what is missing.

:doc:`importing`
   Read the ``needs.json`` of another project.

.. toctree::
   :hidden:

   writing
   schema
   updates
   appearance
   tables
   charts
   flowcharts
   sequence_diagrams
   architecture
   sphinx_needs
   importing
