.. _writing-entities:

Writing entities
================

An entity is written with the directive that its type gives its name to. This
page uses the types of :ref:`the example schema <example-schema>`:
requirements, specifications, implementations and tests.

.. markup-example::

   .. rst-example::

      .. req:: The press stops when its lid is opened
         :id: REQ_LID
         :owner: workshop
         :status: in_progress
         :tags: safety, motor

         Fingers are worth more than cider.

   .. myst-example::

      ```{req} The press stops when its lid is opened
      :id: REQ_LID
      :owner: workshop
      :status: in_progress
      :tags: safety, motor

      Fingers are worth more than cider.
      ```

The options are what the type declares. A value it does not allow, or an option
it does not know, gets a warning. An option you leave out takes the default of
the type, if there is one.

Connecting entities
-------------------

Some options name other entities by their ids. Several are separated by commas.

.. markup-example::

   .. rst-example::

      .. spec:: A switch under the lid
         :id: SPEC_LID
         :status: approved
         :implemented_by: IMPL_001

      .. impl:: Lid watcher
         :id: IMPL_001
         :module: press.lid

      .. test:: Open the lid while pressing
         :id: TEST_LID
         :verifies: REQ_LID

   .. myst-example::

      ```{spec} A switch under the lid
      :id: SPEC_LID
      :status: approved
      :implemented_by: IMPL_001
      ```

      ```{impl} Lid watcher
      :id: IMPL_001
      :module: press.lid
      ```

      ```{test} Open the lid while pressing
      :id: TEST_LID
      :verifies: REQ_LID
      ```

You write a connection on one side only. The other side shows it by itself:
``REQ_LID`` above is now *verified by* ``TEST_LID``, whichever documents the two
are in.

The connected entity may be anywhere in the site. If there is none with that
id, you get a warning.

Sections
--------

The text of an entity may hold anything a page may hold, except section titles. In
Markdown, a heading with ``#`` becomes a :ref:`rubric <rubric>` there. A type can
also declare named *sections*, which you write as directives inside the entity:

.. markup-example::

   .. rst-example::

      .. req:: The basket never spills
         :id: REQ_BASKET
         :owner: cellar
         :links: SPEC_LID

         Juice on the floor attracts wasps.

         .. verification-criteria::

            Fill the basket to the brim and press. Then look down.

            .. tip:: Wear old shoes.

         .. safety-comment::

            A wet floor is slippery.

         .. safety-comment::

            Wasps sting.

   .. myst-example::

      `````{req} The basket never spills
      :id: REQ_BASKET
      :owner: cellar
      :links: SPEC_LID

      Juice on the floor attracts wasps.

      ````{verification-criteria}
      Fill the basket to the brim and press. Then look down.

      ```{tip}
      Wear old shoes.
      ```
      ````

      ```{safety-comment}
      A wet floor is slippery.
      ```

      ```{safety-comment}
      Wasps sting.
      ```
      `````

The sections are folded away under *Details*, along with the values and the
connections. A section belongs to the entities whose type declares it. Written elsewhere, or
inside another section, it gets a warning. An entity inside a section is fine.

Ids
---

An id may hold letters, digits, ``_``, ``-``, ``.`` and ``:``. ``REQ_LID`` and
``req_lid`` are two different ids. Two entities with the same id get a warning.

Without an ``id`` option, the entity gets one that its type builds from other
options, or else one that rinx makes up:

.. markup-example::

   .. rst-example::

      .. req:: The press is easy to clean
         :owner: cellar

      .. harvest:: Discovery, 120 kg, 2026-08-20

         The first apples of the year.

      :harvest:`Discovery_2026-08-20` was a good start.

   .. myst-example::

      ```{req} The press is easy to clean
      :owner: cellar
      ```

      ```{harvest} Discovery, 120 kg, 2026-08-20
      The first apples of the year.
      ```

      {harvest}`Discovery_2026-08-20` was a good start.

A made-up id depends on the line the entity is written on, and changes when you
insert a line above it. Give an entity an ``id`` option if you want to link to it.

Linking to entities
-------------------

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Role
     - Links to
   * - ``entity``
     - An entity of any type.
   * - ``req``, ``need``, …
     - An entity of the types that the :ref:`schema <entity-roles>` names for
       the role. An entity of another type is linked too, with a warning.
   * - ``ref``
     - An entity, as well as any other label.

.. markup-example::

   .. rst-example::

      :req:`REQ_LID` is checked by :entity:`TEST_LID`, and
      :ref:`REQ_BASKET` by nobody. See also
      :need:`the lid switch <SPEC_LID>`.

   .. myst-example::

      {req}`REQ_LID` is checked by {entity}`TEST_LID`, and
      {ref}`REQ_BASKET` by nobody. See also
      {need}`the lid switch <SPEC_LID>`.

A link shows the title of the entity, or its id if it has none. In Markdown,
``[](#REQ_LID)`` and ``[the lid](#REQ_LID)`` link to an entity, too.

See also
--------

- :doc:`schema`, for what a type can declare.
- :doc:`tables`, for the filters that select entities.
- :ref:`diagnostics`: the codes that start with ``entity.``.
