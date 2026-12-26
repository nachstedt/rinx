.. _entity-sequences:

Sequence diagrams
=================

The ``entity-sequence`` directive follows the messages that entities send each other, and
draws them in order. ``needsequence`` is the name of sphinx-needs for it.

It needs two types of entity: those that send, and the messages. A sender names
its messages, and a message names its receivers, with a relation of the same
name:

.. markup-example::

   .. rst-example::

      .. component:: Control panel
         :id: COMP_PANEL
         :calls: MSG_START

      .. message:: start
         :id: MSG_START
         :calls: COMP_PRESS

      .. component:: Press
         :id: COMP_PRESS
         :calls: MSG_CHECK, MSG_RUN
         :stops: MSG_OFF

      .. message:: lid closed?
         :id: MSG_CHECK
         :calls: COMP_SWITCH

   .. myst-example::

      ```{component} Control panel
      :id: COMP_PANEL
      :calls: MSG_START
      ```

      ```{message} start
      :id: MSG_START
      :calls: COMP_PRESS
      ```

      ```{component} Press
      :id: COMP_PRESS
      :calls: MSG_CHECK, MSG_RUN
      :stops: MSG_OFF
      ```

      ```{message} lid closed?
      :id: MSG_CHECK
      :calls: COMP_SWITCH
      ```

Begin at one of them, and name the relation to follow:

.. markup-example::

   .. rst-example::

      .. entity-sequence:: Pressing apples
         :start: COMP_PANEL
         :relations: calls
         :name: pressing

      Every button of :ref:`pressing` is red.

   .. myst-example::

      ```{entity-sequence} Pressing apples
      :start: COMP_PANEL
      :relations: calls
      :name: pressing
      ```

      Every button of {ref}`pressing` is red.

.. dropdown:: The other components and messages

   .. component:: Lid switch
      :id: COMP_SWITCH
      :calls: MSG_CLOSED

   .. message:: closed
      :id: MSG_CLOSED
      :calls: COMP_PRESS

   .. message:: run
      :id: MSG_RUN
      :calls: COMP_MOTOR

   .. component:: Motor
      :id: COMP_MOTOR
      :calls: MSG_RUNNING

   .. message:: running
      :id: MSG_RUNNING
      :calls: COMP_PANEL

   .. message:: off
      :id: MSG_OFF
      :stops: COMP_MOTOR, COMP_PANEL

The first entity sends its messages, one after the other. Each receiver that has
not had its turn yet then sends its own, before the next message goes out. Each
name in the diagram is a link to its entity.

**Bazel setup:** set ``diagrams = True`` on the library, as for every
:ref:`compiled diagram <diagrams>`.

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Option
     - Effect
   * - ``start``
     - Where to begin. Separate several ids by ``,`` or ``;``. Always needed.
   * - ``relations``
     - The relations to follow. Always needed. ``link_types`` is the name of
       sphinx-needs for it.
   * - ``filter``
     - Which receivers to draw. The others get no message and send none.
   * - ``max-items``
     - How many messages to draw at most. ``0`` draws all of them.
       ``max_items`` is the name of sphinx-needs for it.
   * - ``caption``
     - The caption, instead of the argument of the directive.
   * - ``config``, ``debug``
     - As on a :doc:`flowchart <flowcharts>`.
   * - ``name``, ``align``, ``width``, ``scale``, ``class``
     - As on every :ref:`diagram <diagrams>`.

.. markup-example::

   .. rst-example::

      .. entity-sequence:: Lid opened
         :start: COMP_PRESS
         :relations: stops

      .. entity-sequence:: Pressing without a motor
         :start: COMP_PANEL
         :relations: calls
         :filter: id != "COMP_MOTOR"

   .. myst-example::

      ```{entity-sequence} Lid opened
      :start: COMP_PRESS
      :relations: stops
      ```

      ```{entity-sequence} Pressing without a motor
      :start: COMP_PANEL
      :relations: calls
      :filter: id != "COMP_MOTOR"
      ```

If ``max-items`` cuts a diagram short, a line below it says so, and you get a
warning. :doc:`Silence it <../features/problems/noqa>` if that is what you want:

.. markup-example::

   .. rst-example::

      .. noqa: entity-sequence.truncated

      .. entity-sequence::
         :start: COMP_PANEL
         :relations: calls
         :max-items: 2

   .. myst-example::

      % noqa: entity-sequence.truncated

      ```{entity-sequence}
      :start: COMP_PANEL
      :relations: calls
      :max-items: 2
      ```

Differences from sphinx-needs
-----------------------------

- ``relations`` is always needed.
- With several starts, nothing is drawn twice.
- Every participant is shown with its title, not its id.
- A start that does not exist gets a warning. The others are still drawn.
- ``show_filters``, ``show_legend``, ``show_link_names``,
  ``highlight``, ``filter-func``, ``sort_by``, ``export_id``,
  ``filter_warning``, ``height``, ``engine``, ``tags``, ``status`` and
  ``types`` are not supported.

See also
--------

- :ref:`diagnostics`: the codes that start with ``entity-sequence.``.
