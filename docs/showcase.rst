.. _showcase:

Real projects
=============

rinx builds the documentation of two projects that were written for Sphinx, with
every change to rinx. Neither was edited for it: ``rinx init --from-sphinx``
:ref:`writes the Bazel build <init-from-sphinx>`, and rinx does the rest. See for
yourself:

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

This is one build of December 2026 on an ordinary machine of GitHub Actions, from
nothing to the finished site, with rinx itself already compiled. After that,
Bazel builds only what changed.

What is still missing
---------------------

Both projects use things that rinx does not support yet, and CPython has
extensions of its own. Such places show what the author wrote. Each build writes
a report that counts them: for `CPython
<https://nachstedt.github.io/rinx/main/benchmarks/cpython/report.txt>`__ and for
the `sphinx-needs demo
<https://nachstedt.github.io/rinx/main/benchmarks/sphinx-needs-demo/report.txt>`__.

You can `run the builds yourself
<https://github.com/nachstedt/rinx/blob/main/docs/dev/benchmarking.md>`__, or try
rinx on your own project: see :ref:`getting-started`.
