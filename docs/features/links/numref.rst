.. _numref:

Links by number
===============

``:numref:`` shows the number of a figure, a table, a code block or a section.

.. rst-example::

   .. figure:: ../data/apple.svg
      :alt: A red apple
      :name: numref-apple
      :width: 60px

      The apple in question

   .. table:: What became of it
      :name: numref-table

      =======  =====
      Eaten    Half
      Pressed  Half
      =======  =====

   :numref:`numref-apple` shows it, :numref:`numref-table` its end.

Numbers in captions are off unless the site turns them on, in its
``rinx.toml``:

.. code-block:: toml

   numfig = true

Then everything with a caption gets a number, in the order of the pages in the
sidebar. What has no caption has no number.

Another text
------------

``{number}`` stands for the number and ``{name}`` for the caption. ``%s`` is
the number too:

.. rst-example::

   :numref:`Picture {number} ({name}) <numref-apple>` and
   :numref:`table %s <numref-table>`

To change it for the whole site, set ``numfig_format``:

.. code-block:: toml

   [numfig_format]
   figure = "Picture %s"
   table = "Table %s"
   code-block = "Example %s"
   section = "Chapter %s"

Sections
--------

A section has a number if a ``.. toctree::`` with ``:numbered:`` or a
``.. sectnum::`` gives it one. ``numfig`` is not needed for that. Figures in a
numbered chapter count within the chapter:

.. rst-example::

   :numref:`numbered-installing` contains :numref:`numbered-listing`.

Differences from Sphinx
-----------------------

- A text without a place for the number is reported on the page that has it, as
  ``numref.invalid-format``.
- A link to an unknown label is marked on the page. Sphinx shows plain text.
- Sections that ``.. sectnum::`` numbers can be linked to by number as well.
- ``numfig_format`` also takes ``{number}``, but not ``{name}``.
- ``:external:numref:`` is not possible, because other sites do not publish
  their numbers.

See also
--------

- :ref:`site-config`, for all settings of the site.
- :doc:`../media/math`, for numbered equations.
