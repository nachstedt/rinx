.. _showcase:

Real projects
=============

rinx builds the documentation of four projects, with every change to rinx. Two are
written in reStructuredText for Sphinx. Neither was edited for it: ``rinx init
--from-sphinx`` :ref:`writes the Bazel build <init-from-sphinx>`, and rinx does the
rest. The other two are written in Markdown. See for yourself:

.. grid:: 1 1 2 2
   :gutter: 3

   .. grid-item::

      .. rubric:: CPython

      The documentation of Python itself: hundreds of long pages with thousands
      of functions, classes and links between them.

      .. button-link:: https://nachstedt.github.io/rinx/main/benchmarks/cpython/Doc/contents.html
         :color: primary

         Read it, built by rinx

   .. grid-item::

      .. rubric:: sphinx-needs demo

      The demo project of sphinx-needs: the requirements, tests and diagrams of a
      car, all of them :ref:`entities <entities>` here.

      .. button-link:: https://nachstedt.github.io/rinx/main/benchmarks/sphinx-needs-demo/index.html
         :color: primary

         Read it, built by rinx

   .. grid-item::

      .. rubric:: MyST-Parser

      The guide to the Markdown that rinx reads, too: each piece of the syntax
      beside its result.

      .. button-link:: https://nachstedt.github.io/rinx/main/benchmarks/myst-parser/myst_parser/docs/index.html
         :color: primary

         Read it, built by rinx

   .. grid-item::

      .. rubric:: mystmd

      The guide to another tool for Markdown, which has words of its own that rinx
      does not know. By the authors of `mystmd <https://mystmd.org/guide>`__, under
      the `CC BY 4.0 <https://creativecommons.org/licenses/by/4.0/>`__ license.

      .. button-link:: https://nachstedt.github.io/rinx/main/benchmarks/mystmd/mystmd/docs/index.html
         :color: primary

         Read it, built by rinx

How long it takes
-----------------

.. list-table::
   :header-rows: 1
   :widths: 40 20 20 20

   * - Project
     - Documents
     - First build
     - Size
   * - `CPython 3.14.2 <https://github.com/python/cpython/tree/v3.14.2/Doc>`__
     - 524
     - 30 seconds
     - 60 MB
   * - `sphinx-needs demo
       <https://github.com/useblocks/sphinx-needs-demo/tree/v0.1.5>`__
     - 39
     - 4 seconds
     - 7 MB
   * - `MyST-Parser 5.2.1
       <https://github.com/executablebooks/MyST-Parser/tree/v5.2.1/docs>`__
     - 28
     - 3 seconds
     - 2 MB
   * - `mystmd
       <https://github.com/jupyter-book/mystmd/tree/171a7ff3aad0f7ae78b635f64b779edf15639c88/docs>`__
     - 90
     - 5 seconds
     - 23 MB

These are single builds of December 2026, from nothing to the finished site, with
rinx itself already compiled: the first two on an ordinary machine of GitHub
Actions, the two in Markdown on a computer with eight cores. After that,
Bazel builds only what changed.

What is still missing
---------------------

All four use things that rinx does not support yet, and CPython and MyST-Parser
have extensions of their own. Such places show what the author wrote. Each build
writes a report that counts them: for `CPython
<https://nachstedt.github.io/rinx/main/benchmarks/cpython/report.txt>`__, the
`sphinx-needs demo
<https://nachstedt.github.io/rinx/main/benchmarks/sphinx-needs-demo/report.txt>`__,
`MyST-Parser
<https://nachstedt.github.io/rinx/main/benchmarks/myst-parser/report.txt>`__ and
`mystmd <https://nachstedt.github.io/rinx/main/benchmarks/mystmd/report.txt>`__.

You can `run the builds yourself
<https://github.com/nachstedt/rinx/blob/main/docs/dev/benchmarking.md>`__, or try
rinx on your own project: see :ref:`getting-started`.
