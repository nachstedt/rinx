.. _rst-example-page:

Source and result
=================

The ``rst-example`` directive shows markup twice: as it is written, and as
what it renders to. You write it once, so the two always agree. The examples in
this documentation are made with it. Most of them also show the Markdown, in a
:ref:`markup-example <markup-example>`.

.. rst-example::

   .. rst-example::

      .. tip::

         Water the trees **before** noon.

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Option
     - Effect
   * - ``output-prefix``
     - Text between the source and the result. Without a value it is a default
       text.
   * - ``name``
     - A label, to link to the example.
   * - ``class``
     - CSS classes for the whole example.
   * - ``emphasize-lines``, ``dedent``, ``force``
     - Act on the source, as for a :doc:`code block <code_blocks>`.

Caption, label and text in between
----------------------------------

The caption of the source follows the name of the directive:

.. rst-example::

   .. rst-example:: A list of *fruits*
      :name: example-fruits
      :output-prefix: This becomes:

      - Apples
      - Pears

        - Conference
        - Williams

   See :ref:`the list of fruits <example-fruits>`.

Markdown
--------

The ``myst-example`` directive does the same for a piece of Markdown:

.. rst-example::

   .. myst-example::

      Water the trees **before** noon, see [the options](#rst-example-page).

Either directive works in a page of either format, and reads its content in the
format it is named after.

.. _markup-example:

Both formats
------------

The ``markup-example`` directive shows one example in both formats, each in a tab,
and the result once below. Write a ``rst-example`` and a ``myst-example`` in it:

.. rst-example::

   .. markup-example:: When to *water*
      :name: example-water

      .. rst-example::

         .. tip::

            Water the trees **before** noon.

      .. myst-example::

         ```{tip}
         Water the trees **before** noon.
         ```

   See :ref:`when to water <example-water>`.

The result is that of the reStructuredText. rinx reads the Markdown as well, and
warns (``markup-example.results-differ``) when it gives something
else. Labels, entities and index entries in the example exist once.

The caption, ``name``, ``class`` and ``output-prefix`` belong on the
``markup-example``, and ``emphasize-lines``, ``dedent`` and ``force`` on the
source they act on.

A reader who chooses a format sees all examples in it, and on the next page too:
the browser remembers the choice. This takes a small script, which a custom template
has to :ref:`load <tabs-in-templates>`. Without it, each example switches by itself.

With the ``no-result`` option you see the sources alone. rinx does not read them then, so
they can hold what no example can, such as a section title:

.. rst-example::

   .. markup-example::
      :no-result:

      .. rst-example::

         The orchard
         ===========

      .. myst-example::

         # The orchard

Emphasis
--------

.. rst-example::

   .. rst-example::
      :emphasize-lines: 2
      :output-prefix:

      .. dropdown:: A closed basket
         :color: success

         Quinces.

What does not fit in an example
-------------------------------

Section titles cannot be written in an example, nor in any other directive, unless
it has :ref:`no result <markup-example>`. In reStructuredText, a title is reported;
in Markdown, it becomes a :ref:`rubric <rubric>`. What changes the rest of a page,
such as ``highlight``, changes it from within an example too.

Differences from the Sphinx extensions
--------------------------------------

The ``rst-example`` directive comes from sphinx-immaterial. sphinx-toolbox has the same
one as ``rest-example``, and that name works too.

- Each name takes the options of both extensions, except ``tab-width``.
- The name says which format the content is in. sphinx-immaterial reads it in
  that of the page.
- Neither are the other directives and roles of the two extensions.

``markup-example`` is a directive of rinx, which Sphinx does not know. Its tabs have
the HTML of the ones of sphinx-design.

See also
--------

- :doc:`code_blocks`, to show markup without its result.
