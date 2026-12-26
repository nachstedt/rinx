.. _rst-example-page:

Source and result
=================

``.. rst-example::`` shows markup twice: as it is written, and as
what it renders to. You write it once, so the two always agree. The examples in
this documentation are made with it.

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
   * - ``:output-prefix:``
     - Text between the source and the result. Without a value it is a default
       text.
   * - ``:name:``
     - A label, to link to the example.
   * - ``:class:``
     - CSS classes for the whole example.
   * - ``:emphasize-lines:``, ``:dedent:``, ``:force:``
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

``.. myst-example::`` does the same for a piece of Markdown:

.. rst-example::

   .. myst-example::

      Water the trees **before** noon, see [the options](#rst-example-page).

Either directive works in a page of either format, and reads its content in the
format it is named after.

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

Section titles cannot be written in an example, nor in any other directive. And
what changes the rest of a page, such as ``.. highlight::``, changes it from
within an example too.

Differences from the Sphinx extensions
--------------------------------------

The directive comes from sphinx-immaterial. sphinx-toolbox has the same one as
``.. rest-example::``, and that name works too.

- Each name takes the options of both extensions, except ``:tab-width:``.
- The name says which format the content is in. sphinx-immaterial reads it in
  that of the page.
- Neither are the other directives and roles of the two extensions.

See also
--------

- :doc:`code_blocks`, to show markup without its result.
