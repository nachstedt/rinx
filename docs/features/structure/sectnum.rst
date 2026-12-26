.. _sectnum-index:

Numbered sections
=================

The ``sectnum`` directive numbers all sections of the page it is on, wherever it
stands. On this page, it stands here:

.. markup-example::

   .. rst-example::

      .. sectnum::

   .. myst-example::

      ```{sectnum}
      ```

``section-numbering`` is another name for it.

Several levels
--------------

Sections in sections have a number for each level.

Like this one
~~~~~~~~~~~~~

And there could be more.

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Option
     - Effect
   * - ``:depth: 1``
     - How many levels get numbers.
   * - ``:start: 5``
     - The first number.
   * - ``:prefix: (``
     - Text in front of each number.
   * - ``:suffix: )``
     - Text behind each number.

:doc:`sectnum_options` uses all of them.

.. toctree::
   :hidden:

   sectnum_options

Numbers across pages
--------------------

To number the chapters of a whole book, use the ``numbered`` option of its
:doc:`table of contents <toctree/index>`. A ``sectnum`` on one of these pages
has no effect.

Differences from Sphinx
-----------------------

- A ``depth`` of 0 numbers all levels.
- ``start`` must be at least 1.
- There is a plain space behind a number, and no wide one.
- Spaces at the start and the end of ``prefix`` and ``suffix`` are dropped, so
  the prefix ``Part`` makes *Part1*.
