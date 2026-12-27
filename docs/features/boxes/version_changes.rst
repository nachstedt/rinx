.. _version-changes:

Version changes
===============

Three directives record when a feature came, changed or is about to go. The
first word is the version; the description follows. As in Sphinx, the label
("Added in version 1.2: ") starts the first paragraph of the description. It
stands on a line of its own before a list or another block, and ends with a
full stop where there is no description.

.. markup-example::

   .. rst-example::

      .. versionadded:: 1.2
         The ``--ripe-only`` flag.

      .. versionchanged:: 2.0
         Weights are given in kilograms.

      .. deprecated:: 3.0
         Use ``harvest --all`` instead of ``--everything``.

   .. myst-example::

      ```{versionadded} 1.2
      The `--ripe-only` flag.
      ```

      ```{versionchanged} 2.0
      Weights are given in kilograms.
      ```

      ```{deprecated} 3.0
      Use `harvest --all` instead of `--everything`.
      ```

Short and long forms
--------------------

The description may start on the first line (in Markdown, only without
backquotes), take several paragraphs, or be left out:

.. markup-example::

   .. rst-example::

      .. versionadded:: 1.2 A flag for ripe fruit.

      .. versionchanged:: 2.0

         Weights are given in kilograms.

         Old reports are converted when they are opened.

      .. deprecated:: 3.0

   .. myst-example::

      ```{versionadded} 1.2 A flag for ripe fruit.
      ```

      ```{versionchanged} 2.0
      Weights are given in kilograms.

      Old reports are converted when they are opened.
      ```

      ```{deprecated} 3.0
      ```

Differences from Sphinx
-----------------------

- The ``versionremoved`` directive is not supported.
- A comment above the description, such as ``.. noqa:``, changes nothing. Sphinx
  then puts the label on a line of its own.

See also
--------

:doc:`admonitions`, :doc:`seealso`
