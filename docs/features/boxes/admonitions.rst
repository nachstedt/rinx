.. _admonitions:

Admonitions
===========

An admonition lifts something out of the running text: a tip, a condition, a
danger. Its name decides its title and colour.

.. markup-example::

   .. rst-example::

      .. tip::

         Pick apples in the morning, while they are still cool.

   .. myst-example::

      ```{tip}
      Pick apples in the morning, while they are still cool.
      ```

The nine kinds
--------------

.. markup-example::

   .. rst-example::

      .. note:: The orchard opens at eight.

      .. tip:: Bring your own basket.

      .. hint:: The sweetest apples hang on the sunny side.

      .. important:: Weigh your basket before you fill it.

      .. attention:: The lower gate closes at noon.

      .. caution:: The grass is slippery after rain.

      .. warning:: Do not shake the trees.

      .. error:: The scales show the wrong weight today.

      .. danger:: Never stand under a ladder in use.

   .. myst-example::

      ```{note}
      The orchard opens at eight.
      ```

      ```{tip}
      Bring your own basket.
      ```

      ```{hint}
      The sweetest apples hang on the sunny side.
      ```

      ```{important}
      Weigh your basket before you fill it.
      ```

      ```{attention}
      The lower gate closes at noon.
      ```

      ```{caution}
      The grass is slippery after rain.
      ```

      ```{warning}
      Do not shake the trees.
      ```

      ```{error}
      The scales show the wrong weight today.
      ```

      ```{danger}
      Never stand under a ladder in use.
      ```

In reStructuredText, text after the name of the directive is the first line of the
body. The body may go on below, indented, and further paragraphs follow after a
blank line.

A title of your own
-------------------

The ``admonition`` directive takes its title as the argument. The title is inline
markup, so it can hold emphasis, literals and references. In Markdown, a title with
backquotes in it needs a fence of ``~~~`` instead of backquotes:

.. markup-example::

   .. rst-example::

      .. admonition:: Read this *before* you climb

         Check that the ladder stands on level ground.

   .. myst-example::

      ```{admonition} Read this *before* you climb
      Check that the ladder stands on level ground.
      ```

Collapsible boxes
-----------------

The ``collapsible`` option lets readers open and close the box. It starts closed,
or open with the value ``open``:

.. markup-example::

   .. rst-example::

      .. note::
         :collapsible:

         Closed until you click it.

      .. admonition:: What we grow
         :collapsible: open

         Apples, pears and a few stubborn quinces.

   .. myst-example::

      ```{note}
      :collapsible:

      Closed until you click it.
      ```

      ```{admonition} What we grow
      :collapsible: open

      Apples, pears and a few stubborn quinces.
      ```

For more control over the bar, its icon and its colour, use a
:doc:`dropdown <dropdown>`.

A name and classes
------------------

The ``name`` option makes the box a target for the ``ref`` role, and ``class`` gives
it classes. The class of another kind, such as ``tip``, takes its colour:

.. markup-example::

   .. rst-example::

      .. admonition:: Before the frost
         :class: tip
         :name: before-the-frost

         Pick the last quinces.

      See :ref:`before-the-frost`.

   .. myst-example::

      ```{admonition} Before the frost
      :class: tip
      :name: before-the-frost

      Pick the last quinces.
      ```

      See {ref}`before-the-frost`.

As in Sphinx, the ``class`` of a directive is spelled in lower-case letters, digits
and hyphens: ``Foo_Bar`` becomes ``foo-bar``, the name to use in a stylesheet.

The class ``dropdown`` folds the box, as the option ``collapsible`` does, and
``toggle-shown`` beside it starts it open.

What fits inside
----------------

Anything but a section title: lists, tables, code, images, further
admonitions.

.. markup-example::

   .. rst-example::

      .. important::

         Before you leave the orchard:

         - close the gate,
         - hang the ladder back up,
         - and leave the wasps alone.

         .. tip:: They leave you alone, too.

   .. myst-example::

      ````{important}
      Before you leave the orchard:

      - close the gate,
      - hang the ladder back up,
      - and leave the wasps alone.

      ```{tip}
      They leave you alone, too.
      ```
      ````

In reStructuredText, a section title inside a box is reported. Use a
:ref:`rubric <rubric>`, a heading that is no section. In Markdown, a heading with
``#`` inside a box becomes one by itself:

.. markup-example::

   .. rst-example::

      .. note::

         .. rubric:: Before noon

         Pick the apples.

         .. rubric:: After noon

         Press them.

   .. myst-example::

      ````{note}
      ```{rubric} Before noon
      ```

      Pick the apples.

      ```{rubric} After noon
      ```

      Press them.
      ````

Differences from Sphinx
-----------------------

- A reference to the ``name`` of an ``admonition`` shows its title. Sphinx
  has no text for it.
- The class ``dropdown`` folds the box. In Sphinx this takes the extension
  sphinx-togglebutton.

See also
--------

:doc:`seealso`, :doc:`dropdown`
