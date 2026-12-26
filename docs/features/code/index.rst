.. _features-code:

Code
====

Show code as it is written, highlighted while the site is built. A page loads
no script for it.

:doc:`literal_blocks`
   Text shown exactly as typed: after two colons in reStructuredText, between
   fences in Markdown.

:doc:`code_blocks`
   Code in a named language, with line numbers, emphasis and captions.

:doc:`literalinclude`
   Code read from a file, whole or in part, so that it is never out of date.

:doc:`doctests`
   Examples that ``bazel test`` runs, so that they keep working.

:doc:`rst_example`
   reStructuredText or Markdown, or both, above what it renders to.

.. toctree::
   :hidden:

   literal_blocks
   code_blocks
   literalinclude
   doctests
   rst_example
