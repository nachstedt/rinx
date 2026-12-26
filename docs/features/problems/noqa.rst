.. _noqa-example:

Silencing a warning
===================

A ``noqa`` comment names the codes of warnings that you do not want to see for the
next block. Sphinx takes it for an ordinary comment. In Markdown, it starts with
``%``: an HTML comment, ``<!-- -->``, silences nothing.

.. markup-example::

   .. rst-example::

      .. noqa: link.broken-ref

      The page on :ref:`wasps-we-love` is not written yet.

   .. myst-example::

      % noqa: link.broken-ref

      The page on {ref}`wasps-we-love` is not written yet.

The code is a part of each warning. In the editor, a quick fix writes the comment
for you.

Several codes
-------------

.. markup-example::

   .. rst-example::

      .. noqa: link.broken-ref, link.broken-term

      See :ref:`wasps-we-love`, or :term:`stings`.

   .. myst-example::

      % noqa: link.broken-ref, link.broken-term

      See {ref}`wasps-we-love`, or {term}`stings`.

Without a code, the comment silences everything. It then also hides the next
mistake, which you do not know about yet:

.. markup-example::

   .. rst-example::

      .. noqa

      See :ref:`wasps-we-love`.

   .. myst-example::

      % noqa

      See {ref}`wasps-we-love`.

Which block
-----------

The comment works for the next block and all that is in it. A comment inside a box
only works there:

.. markup-example::

   .. rst-example::

      .. noqa: link.broken-ref

      .. note::

         Both :ref:`wasps-we-love` and :ref:`bees-we-love` are missing.

      .. note::

         .. noqa: link.broken-ref

         This :ref:`wasps-we-love` is silenced.

         The next one would not be.

   .. myst-example::

      % noqa: link.broken-ref

      ```{note}
      Both {ref}`wasps-we-love` and {ref}`bees-we-love` are missing.
      ```

      ```{note}
      % noqa: link.broken-ref

      This {ref}`wasps-we-love` is silenced.

      The next one would not be.
      ```

A mistake in the code
---------------------

A code that does not exist silences nothing, and is reported as
``noqa.unknown-code``.

Differences from Sphinx
-----------------------

- This comment is an addition of rinx.
- A comment that silences nothing is not reported.

See also
--------

- :ref:`diagnostics`, for all codes.
- :doc:`unknown_directives`, for what the page shows.
