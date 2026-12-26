.. _doctests:

Tested examples
===============

A doctest is a Python example with the output it should have. The page shows
it, and ``bazel test`` runs it and compares.

.. rst-example::

   .. doctest::

      >>> 12 + 5
      17
      >>> "quince".upper()
      'QUINCE'

An example without a directive is tested as well. It starts with ``>>>`` and
ends at the first blank line, so write ``<BLANKLINE>`` where the output has
one:

.. rst-example::

   >>> print("apples\n\npears")
   apples
   <BLANKLINE>
   pears

What stands in a :doc:`literal block <literal_blocks>` or a
:doc:`code block <code_blocks>` is only shown, never run. In a Markdown page, only
an example in ``{doctest}`` is tested.

Running the tests
-----------------

**Bazel setup:** add a test for the library whose pages hold the examples:

.. code-block:: python

   load("@rinx//:defs.bzl", "rinx_doctest_tests", "rinx_library")

   rinx_library(
       name = "docs",
       srcs = glob(["*.rst"]),
   )

   rinx_doctest_tests(
       name = "doctests",
       lib = ":docs",
       py_deps = ["//cider"],  # what the examples import
   )

Then ``bazel test //docs:doctests`` runs them. It runs them again only when the
code in them changes, not when the text around them does. Building the site
never runs them and needs no Python. :ref:`rules` lists the other arguments.

Code and output apart
---------------------

``.. testcode::`` holds code without prompts. The ``.. testoutput::`` below it
holds what the code prints:

.. rst-example::

   .. testcode::

      def press(baskets):
          return baskets * 6

      print(press(2), "litres")

   .. testoutput::

      12 litres

Groups
------

The examples of a page share their variables. To keep some apart, put them in a
group of their own, named after the directive:

.. rst-example::

   .. testcode:: cellar

      bottles = 40
      print(bottles)

   .. testoutput:: cellar

      40

Several names, separated by commas, put a block in each of these groups, and
``*`` in every group of the page. Blocks without a name, and examples without a
directive, are in the group ``default``.

Setup and hidden blocks
-----------------------

``.. testsetup::`` runs before the other blocks of its group, and
``.. testcleanup::`` after them. The page shows neither. ``:hide:`` hides any
other block that should run:

.. rst-example::

   .. testsetup:: *

      import math

   .. testcleanup:: *

      del math

   .. doctest::

      >>> math.ceil(17 / 6)
      3

   .. testcode:: cellar
      :hide:

      assert bottles == 40

Of the four blocks, the page shows only the ``.. doctest::``.

Output that varies
------------------

``:options:`` takes Python's doctest flags, each with ``+`` or ``-``. With
``ELLIPSIS``, three dots stand for any text:

.. rst-example::

   .. doctest::
      :options: +ELLIPSIS

      >>> list(range(20))
      [0, 1, 2, ...]

A flag may also stand in a comment beside the code. The page leaves the comment
out, unless ``:no-trim-doctest-flags:`` keeps it:

.. rst-example::

   .. doctest::

      >>> print("apples   pears")  # doctest: +NORMALIZE_WHITESPACE
      apples pears

   .. doctest::
      :no-trim-doctest-flags:

      >>> print("apples   pears")  # doctest: +NORMALIZE_WHITESPACE
      apples pears

Skipping a block
----------------

``:pyversion:`` runs a block only with the Python versions it names, and
``:skipif:`` skips it when a Python expression is true:

.. rst-example::

   .. testcode::
      :pyversion: >= 3.5

      print("recent enough")

   .. testoutput::
      :pyversion: >= 3.5

      recent enough

   .. testcode::
      :skipif: True

      raise AssertionError("never reached")

Differences from Sphinx
-----------------------

- A Bazel test of its own runs the examples, in place of Sphinx's ``doctest``
  builder.
- ``doctest_global_setup`` and ``doctest_global_cleanup`` are files, given to
  ``rinx_doctest_tests`` as ``global_setup`` and ``global_cleanup``.

See also
--------

- :doc:`literalinclude`, to show code that is tested elsewhere.
- :ref:`rules`, for the arguments of ``rinx_doctest_tests``.
