.. _diagrams:

Diagrams
========

The ``uml`` directive draws a diagram that you write as text, in the language of
`PlantUML <https://plantuml.com/>`__.

.. markup-example::

   .. rst-example::

      .. uml::

         Picker -> Press: 12 baskets
         Press -> Cellar: 72 litres
         Cellar --> Picker: one glass

   .. myst-example::

      ```{uml}
      Picker -> Press: 12 baskets
      Press -> Cellar: 72 litres
      Cellar --> Picker: one glass
      ```

PlantUML knows sequence, class, state, activity and many other diagrams. The
lines ``@startuml`` and ``@enduml`` are optional. ``plantuml`` is another
name for the directive.

**Bazel setup:** allow diagrams on the library:

.. code-block:: python

   rinx_library(
       name = "docs",
       srcs = glob(["*.md", "*.rst"]),
       diagrams = True,
   )

You need not install PlantUML, Java, Graphviz or fonts: the build brings them.
Each diagram is compiled once, and again only when its text changes.

A diagram in a file
-------------------

Name a file behind the directive to draw the diagram it holds, instead of
writing it on the page:

.. markup-example::

   .. rst-example::

      .. uml:: ../shared/pressing.puml
         :caption: From orchard to bottle

   .. myst-example::

      ```{uml} ../shared/pressing.puml
      :caption: From orchard to bottle
      ```

The path is relative to the page. One that starts with ``/`` is relative to the
root of the workspace. The file is read as UTF-8. A directive that names a file
cannot hold a diagram as well. Of a file with several diagrams, the page shows the
first.

**Bazel setup:** name the file in the library's ``parse_data``, or the build
does not see it:

.. code-block:: python

   rinx_library(
       name = "docs",
       srcs = glob(["*.md", "*.rst"]),
       diagrams = True,
       parse_data = ["//cider:pressing.puml"],
   )

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Option
     - Effect
   * - ``caption``
     - A caption below the diagram. It may contain inline markup.
   * - ``name``
     - A label, to link to the diagram.
   * - ``align``
     - ``left``, ``center`` or ``right``.
   * - ``width``
     - A length or a percentage of the line.
   * - ``scale``
     - A percentage, which ``width`` is multiplied by.
   * - ``class``
     - CSS classes for the diagram.
   * - ``config``
     - The name of settings that the site shares between diagrams.
   * - ``debug``
     - Also shows the text that PlantUML was given.

.. markup-example::

   .. rst-example::

      .. uml::
         :caption: From *tree* to bottle
         :name: cider-diagram
         :align: center
         :width: 220px

         start
         :Pick;
         if (Wasps?) then (yes)
           :Run;
         else (no)
           :Press;
         endif
         stop

      :ref:`cider-diagram` has two outcomes.

   .. myst-example::

      ```{uml}
      :caption: From *tree* to bottle
      :name: cider-diagram
      :align: center
      :width: 220px

      start
      :Pick;
      if (Wasps?) then (yes)
        :Run;
      else (no)
        :Press;
      endif
      stop
      ```

      {ref}`cider-diagram` has two outcomes.

The same look everywhere
------------------------

Give a set of PlantUML settings a name in the site's ``rinx.toml``:

.. code-block:: toml

   [uml_configs]
   monochrome = "skinparam monochrome true"

Then ask for it by that name:

.. markup-example::

   .. rst-example::

      .. uml::
         :config: monochrome

         [Orchard] --> [Cellar]

   .. myst-example::

      ```{uml}
      :config: monochrome

      [Orchard] --> [Cellar]
      ```

Differences from sphinxcontrib-plantuml
---------------------------------------

- A library has to allow diagrams with ``diagrams = True``, and to name the files
  that hold some in ``parse_data``.
- ``!include`` cannot name a file of your project: the build reports an error in
  the diagram.
- PlantUML's own ELK engine arranges the boxes, never a Graphviz on your
  computer. A diagram may therefore look a little different.
- Text is always drawn in the DejaVu fonts, whatever font a diagram names, so
  that every computer builds the same picture.
- The options ``alt``, ``height``, ``max-width``, ``html_format`` and
  ``latex_format`` are not supported.
- ``scale`` needs a ``width``.

See also
--------

- :ref:`entities`, for diagrams that rinx draws from your requirements.
- :ref:`vscode`, for the preview, which draws diagrams as you type.
