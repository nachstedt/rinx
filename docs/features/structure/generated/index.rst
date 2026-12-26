.. _generated-pages:

Generated pages
===============

A Bazel rule can write a page, for example from a table or a program. The page
takes part in the site like any other.

This template and a table of fruits become a page:

.. literalinclude:: catalog.rst.in
   :language: rst
   :end-before: .. toctree::

.. markup-example::

   .. rst-example::

      .. toctree::

         catalog

      Read the :doc:`catalog`, or jump :ref:`to its table <fruit-catalog>`.

   .. myst-example::

      ```{toctree}
      catalog
      ```

      Read the {doc}`catalog`, or jump {ref}`to its table <fruit-catalog>`.

**Bazel setup:** list what the rule writes in ``srcs``. The page is found where it
would be if it were in the workspace. Paths on it start there, too.

.. code-block:: python

   genrule(
       name = "generate_catalog",
       srcs = ["catalog.rst.in", "fruits.csv"],
       outs = ["catalog.rst"],
       cmd = "sed \"s/@COUNT@/$$(grep -c , $(location fruits.csv))/\" " +
             "$(location catalog.rst.in) > $@",
   )

   rinx_library(
       name = "docs",
       srcs = ["catalog.rst", "index.rst"],
       images = ["fruit.svg"],
       parse_data = ["fruits.csv", "season.rst.inc"],
   )

Images, tables and pieces of text can be generated in the same way. List them in
``images`` or ``parse_data``.

See also
--------

- :doc:`../jinja/index`, if a template is all you need.
- :doc:`../includes`, for generated text on a page that you write.
