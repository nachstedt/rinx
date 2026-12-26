.. _function-parentheses-off-index:

Functions without parentheses
=============================

The library of this page has its own parser configuration:

.. literalinclude:: rinx_parser.toml
   :language: toml
   :caption: rinx_parser.toml

So a link to a function shows its name alone, even if you write the parentheses:

.. markup-example::

   .. rst-example::

      :py:func:`pick`, :py:func:`pick()` and :c:func:`count_apples`

   .. myst-example::

      {py:func}`pick`, {py:func}`pick()` and {c:func}`count_apples`

Everywhere else, :doc:`links to functions <../code_references>` have them.
