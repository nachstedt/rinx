.. _rubric:

Rubrics
=======

The ``rubric`` directive is a heading that is no section. Use it where a section title
may not stand, such as inside a box, or for a heading that should stay out of
the table of contents.

.. markup-example::

   .. rst-example::

      .. note::

         The orchard is open to visitors.

         .. rubric:: What to bring

         A basket, and boots after rain.

         .. rubric:: What to *leave*

         The wasps.

   .. myst-example::

      ````{note}
      The orchard is open to visitors.

      ```{rubric} What to bring
      ```

      A basket, and boots after rain.

      ```{rubric} What to *leave*
      ```

      The wasps.
      ````

The title is inline markup. In Markdown, a title with backquotes in it needs a
fence of ``~~~`` instead of backquotes. A rubric takes no content: the text below
it is an ordinary paragraph.

Options
-------

The option ``heading-level`` makes the rubric an HTML heading, from 1 to 6, so that it
looks like one and screen readers announce it as one. ``name`` is a label to
link to, and ``class`` adds classes for your own stylesheet:

.. markup-example::

   .. rst-example::

      .. rubric:: Opening hours
         :heading-level: 3
         :name: opening-hours

      Eight to six, all year. A link to :ref:`opening-hours` shows the title.

   .. myst-example::

      ```{rubric} Opening hours
      :heading-level: 3
      :name: opening-hours
      ```

      Eight to six, all year. A link to {ref}`opening-hours` shows the title.

See also
--------

:doc:`headings`, for the titles of sections.
