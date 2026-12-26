.. _downloads:

Downloads
=========

The ``download`` role links to a file that the reader can save. The build copies the
file into the site. In Markdown, :ref:`an ordinary link <markdown-links>` to the
file does the same.

.. markup-example::

   .. rst-example::

      Get :download:`the list of fruits <../data/fruits.csv>`, or
      :download:`../shared/press.py`.

   .. myst-example::

      Get {download}`the list of fruits <../data/fruits.csv>`, or
      {download}`../shared/press.py`.

The path is relative to the page. One that starts with ``/`` is relative to the
root of the workspace. A web address is linked as it is, and nothing is copied.

**Bazel setup:** name the file in the library's ``downloads``. The build fails
if a page links to a file that is not declared:

.. code-block:: python

   rinx_library(
       name = "docs",
       srcs = glob(["*.md", "*.rst"]),
       downloads = ["data/fruits.csv"],
   )

If a page also shows the file, declare it for that as well: in ``images`` for a
picture, in ``parse_data`` for a table or an excerpt.

A ``!`` in front shows the name without a link:

.. markup-example::

   .. rst-example::

      There is no :download:`!secret-recipe.pdf`.

   .. myst-example::

      There is no {download}`!secret-recipe.pdf`.

Differences from Sphinx
-----------------------

- The file keeps its path below ``_downloads/``. Sphinx puts it into a directory
  with a random-looking name.
- A path that starts with ``/`` is relative to the root of the workspace, not to
  the directory of the documentation.
- A file that is not declared fails the build. Sphinx warns.
