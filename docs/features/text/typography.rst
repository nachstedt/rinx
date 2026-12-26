.. _typography:

Quotes, dashes and dots
=======================

Type quotes, dashes and dots as your keyboard has them. The page shows the
typographic ones.

.. markup-example::

   .. rst-example::

      "It's a 'good' year," she said -- pages 10--20 prove it---and then...

   .. myst-example::

      "It's a 'good' year," she said -- pages 10--20 prove it---and then...

.. list-table::
   :header-rows: 1
   :widths: 40 60

   * - You type
     - The page shows
   * - ``"…"`` and ``'…'``
     - Curly quotes, also around markup and inside each other
   * - ``it's``, ``the '80s``
     - An apostrophe
   * - ``--``
     - An en dash, as in 10--20
   * - ``---``
     - An em dash, as in wait---there is more
   * - ``...``
     - An ellipsis

This applies to titles, emphasis and link texts too. Code stays as it is, and
so do names: you link to a title as you typed it.

.. markup-example::

   .. rst-example::

      Run ``press --all "Braeburn"``, *then wait...*

   .. myst-example::

      Run `press --all "Braeburn"`, *then wait...*

Keeping what you typed
----------------------

In reStructuredText, a backslash keeps a single character:

.. rst-example::

   A board 6\' by 2\", and the option \-\-all.

In Markdown, it does not. To keep them all, in both formats, set ``smartquotes``
in the ``rinx_parser.toml`` of a library:

.. code-block:: toml

   smartquotes = false

**Bazel setup:** name that file as the library's ``parse_config``. See
:ref:`parser-config`.

Differences from Sphinx
-----------------------

- The quotes are always English. Turn them off for a language that quotes
  differently.
- ``smartquotes`` is set for a library, not for the whole project.
  ``smartquotes_action`` and ``smartquotes_excludes`` are not supported.
- A link that shows nothing but its address shows it unchanged.
