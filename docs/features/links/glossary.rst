Glossary
========

This page demonstrates the ``.. glossary::`` directive and the ``:term:`` role.

.. glossary::

   environment
      A structure where information about all documents under the root is
      saved, used for cross-referencing.

   builder
      A class (or function) that takes parsed documents and performs an
      output action, such as rendering HTML.

   configuration directory
   configuration folder
      The directory containing the ``conf.py`` (or ``rinx.toml``)
      file. Multiple terms can share the same definition.

   .. A comment between the entries is not shown. Neither is a commented-out
      entry.

   ``conf.py`` *file*
      A term may hold inline markup. It is named by its text alone, so
      :term:`conf.py file` links here.

   7-bit clean : S
      Every term is listed in the general index. This one is found under
      *S*, its index key, instead of among the symbols.

   CSS
      A term keeps its case, on the page and in ``objects.inv``. A reference
      finds it in any case: :term:`css`.

   Make
      The build tool. It is another term than :term:`make`, since a reference
      looks for the exact spelling first.

   make
      To build a target with :term:`Make`.

Sorted Glossary
---------------

Using the ``:sorted:`` option, terms are displayed alphabetically regardless
of the order they appear in the source.

.. glossary::
   :sorted:

   Python
      The programming language in which Sphinx is originally implemented.

   Rust
      A systems programming language focused on safety, speed, and
      concurrency. Rinx is implemented in Rust.

   reStructuredText
      The markup language used as input by Sphinx and Rinx,
      commonly abbreviated as RST.

The ``std`` Spelling
--------------------

The glossary belongs to the ``std`` domain, so ``.. std:glossary::`` is the
same directive, as ``:std:term:`` is the same role: :std:term:`toolchain`.

.. std:glossary::

   toolchain
      The compiler and tools a build runs.
