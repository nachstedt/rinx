.. _dropdown-index:

Dropdowns
=========

The ``dropdown`` directive hides its content behind a bar the reader clicks. Use it for
details most readers can skip. It comes from sphinx-design and needs no setup.

.. markup-example::

   .. rst-example::

      .. dropdown:: Which apples keep best?

         Boskoop and Jonagold last until spring in a cool cellar.

   .. myst-example::

      ```{dropdown} Which apples keep best?
      Boskoop and Jonagold last until spring in a cool cellar.
      ```

The title is inline markup and the content is anything but a section
title. In Markdown, a title with backquotes in it needs a fence of ``~~~`` instead of
backquotes.

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 26 74

   * - Option
     - Effect
   * - ``open``
     - Starts open.
   * - ``color``
     - Paints the bar: ``primary``, ``secondary``, ``success``, ``info``,
       ``warning``, ``danger``, ``light``, ``muted``, ``dark``, ``white`` or
       ``black``.
   * - ``icon``
     - An `octicon <https://primer.style/octicons/>`__ before the title.
   * - ``chevron``
     - Which way the marker points, closed and open: ``right-down`` or
       ``down-up``.
   * - ``animate``
     - How the content appears: ``fade-in`` or ``fade-in-slide-down``.
   * - ``margin``
     - Space around the dropdown: a step from 0 to 5 or ``auto``, once for all
       sides or four times for *top bottom left right*.
   * - ``name``
     - A label to link to.
   * - ``class-container``, ``class-title``, ``class-body``
     - Classes for your own stylesheet.

Open, coloured, with an icon
----------------------------

.. markup-example::

   .. rst-example::

      .. dropdown:: Ready to pick
         :open:
         :color: success
         :icon: check-circle

         Rows one to four.

      .. dropdown:: Wasps in row seven
         :color: warning
         :icon: alert

         Come back in the evening.

   .. myst-example::

      ```{dropdown} Ready to pick
      :open:
      :color: success
      :icon: check-circle

      Rows one to four.
      ```

      ```{dropdown} Wasps in row seven
      :color: warning
      :icon: alert

      Come back in the evening.
      ```

All eleven colours:

.. dropdown:: ``primary``
   :color: primary
   :margin: 1

   The project's main colour.

.. dropdown:: ``secondary``
   :color: secondary
   :margin: 1

   Beside the main one.

.. dropdown:: ``success``
   :color: success
   :margin: 1

   All went well.

.. dropdown:: ``info``
   :color: info
   :margin: 1

   Good to know.

.. dropdown:: ``warning``
   :color: warning
   :margin: 1

   Careful.

.. dropdown:: ``danger``
   :color: danger
   :margin: 1

   Stop.

.. dropdown:: ``light``
   :color: light
   :margin: 1

   Barely there.

.. dropdown:: ``muted``
   :color: muted
   :margin: 1

   In the background.

.. dropdown:: ``dark``
   :color: dark
   :margin: 1

   Strong contrast.

.. dropdown:: ``white``
   :color: white
   :margin: 1

   Plain.

.. dropdown:: ``black``
   :color: black
   :margin: 1

   Plainer still.

Markers and movement
--------------------

Click it to see both options at work:

.. markup-example::

   .. rst-example::

      .. dropdown:: Watch the marker
         :chevron: down-up
         :animate: fade-in-slide-down

         It pointed down and points up now.

   .. myst-example::

      ```{dropdown} Watch the marker
      :chevron: down-up
      :animate: fade-in-slide-down

      It pointed down and points up now.
      ```

Linking to a dropdown
---------------------

With the option ``name``, a dropdown can be linked to from any page:

.. markup-example::

   .. rst-example::

      .. dropdown:: The cider recipe
         :name: cider-recipe

         Press, wait, and wait a little longer.

      Everyone asks for :ref:`the cider <cider-recipe>`.

   .. myst-example::

      ```{dropdown} The cider recipe
      :name: cider-recipe

      Press, wait, and wait a little longer.
      ```

      Everyone asks for {ref}`the cider <cider-recipe>`.

Spacing
-------

.. markup-example::

   .. rst-example::

      .. dropdown:: Set apart
         :margin: 4 4 5 5

         A wide margin on every side, and wider still left and right.

   .. myst-example::

      ```{dropdown} Set apart
      :margin: 4 4 5 5

      A wide margin on every side, and wider still left and right.
      ```

A dropdown without a title
--------------------------

Without an argument, the bar shows a placeholder, so there is still something
to click:

.. markup-example::

   .. rst-example::

      .. dropdown::

         A surprise.

   .. myst-example::

      ```{dropdown}
      A surprise.
      ```

Differences from Sphinx
-----------------------

Compared with sphinx-design:

- The bundled octicons are newer: ``commit`` is unknown, and 57 newer names
  are accepted.
- ``sd_custom_directives`` and per-directive option defaults are not
  supported.

See also
--------

:doc:`admonitions` with the option ``collapsible``, for a note that folds.
