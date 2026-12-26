.. _entity-updates:

Updating entities
=================

The ``entity-update`` directive changes entities that are written elsewhere, even in
another document. The text says why. ``needextend`` is the name of
sphinx-needs for it.

.. markup-example::

   .. rst-example::

      .. req:: The press can be moved by one person
         :id: REQ_WHEELS
         :owner: workshop
         :tags: comfort, winter

      .. entity-update:: REQ_WHEELS
         :status: closed

         It has wheels since Tuesday.

   .. myst-example::

      ```{req} The press can be moved by one person
      :id: REQ_WHEELS
      :owner: workshop
      :tags: comfort, winter
      ```

      ```{entity-update} REQ_WHEELS
      :status: closed

      It has wheels since Tuesday.
      ```

Everything on the site now sees the new value: the entity itself, tables,
charts, diagrams and back-links. The old value is not lost: the entity shows
what was changed and where.

What to change
--------------

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Option
     - Effect
   * - ``:status: closed``
     - Sets the field.
   * - ``:+tags: safety``
     - Adds a value to a list.
   * - ``:-tags: winter``
     - Removes a value from a list.
   * - ``:-owner:``
     - Empties the field.
   * - ``:strict: false``
     - No warning if there is no such entity.

This works for attributes and for relations:

.. markup-example::

   .. rst-example::

      .. impl:: Lid watcher, second edition
         :id: IMPL_002
         :module: press.lid_two

      .. entity-update:: REQ_WHEELS
         :+tags: garden
         :-tags: winter

         We press in summer.

      .. entity-update:: SPEC_LID
         :+implemented_by: IMPL_002

         The first edition believed every wasp.

      .. entity-table::
         :filter: id == "REQ_WHEELS" or id == "SPEC_LID"
         :columns: id, status, tags, implemented_by

   .. myst-example::

      ```{impl} Lid watcher, second edition
      :id: IMPL_002
      :module: press.lid_two
      ```

      ```{entity-update} REQ_WHEELS
      :+tags: garden
      :-tags: winter

      We press in summer.
      ```

      ```{entity-update} SPEC_LID
      :+implemented_by: IMPL_002

      The first edition believed every wasp.
      ```

      ```{entity-table}
      :filter: id == "REQ_WHEELS" or id == "SPEC_LID"
      :columns: id, status, tags, implemented_by
      ```

Many at once
------------

Instead of an id, give a :ref:`filter <entity-filters>`. All entities that it
selects are changed.

.. markup-example::

   .. rst-example::

      .. spec:: Wheels with brakes
         :id: SPEC_BRAKES

      .. entity-update:: type == "spec" and status == "draft"
         :status: approved

         Everything was approved at the harvest festival.

   .. myst-example::

      ```{spec} Wheels with brakes
      :id: SPEC_BRAKES
      ```

      ```{entity-update} type == "spec" and status == "draft"
      :status: approved

      Everything was approved at the harvest festival.
      ```

A filter that selects nothing gets a warning, unless you write
``:strict: false``.

What cannot be changed
----------------------

- The id, the type, the title and the document of an entity.
- Its text and its sections.
- One field in two ways: when two updates set the same field to different
  values, both get a warning, and the entity marks the value as disputed.

Hiding the updates
------------------

The site's ``rinx.toml`` can hide the boxes that ``entity-update`` draws.
The changes are made all the same.

.. code-block:: toml

   show_entity_updates = false

Differences from sphinx-needs
-----------------------------

- The update shows a box, and the entity shows its old values. sphinx-needs
  shows neither.
- Updates that contradict each other get a warning.
- The title cannot be changed.

See also
--------

- :ref:`diagnostics`: the codes that start with ``entity-update.``.
