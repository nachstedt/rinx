.. _comments:

Comments
========

Two dots and a space start a comment. No reader sees it.

.. rst-example::

   Apples keep until March.

   .. Is that so? Ask the cellar.

   Pears do not.

For a longer comment, indent the other lines:

.. rst-example::

   ..
      Still to write:

      - quinces
      - medlars

   Quinces come next year.

To end a list
-------------

Two dots alone, with a blank line below, are an empty comment. It separates a
list from a quotation, which would otherwise belong to the last item:

.. rst-example::

   - Apples

   ..

      Never trust an apple without a worm.

Differences from Sphinx
-----------------------

A mistyped directive is not taken for a comment. ``.. image::apple.png``,
without the space, is read as the directive, and ``.. code block::`` is
reported. docutils silently hides both.

See also
--------

:doc:`../problems/noqa`, for the comment that silences a warning.
