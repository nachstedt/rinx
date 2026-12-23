Generated documents
===================

A document a Bazel rule generates is listed in the library's ``srcs`` like any
other, and is named by its path in the workspace, as if it lay beside its
source:

.. toctree::

   catalog

It can be linked by its name, :doc:`catalog`, and by a label in it,
:ref:`fruit-catalog`. What it names itself, such as an image, an included file
or a toctree entry, resolves relative to that path too.
