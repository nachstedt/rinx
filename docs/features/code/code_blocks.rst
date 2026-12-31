.. _code-blocks:

Code blocks
===========

The ``code-block`` directive shows code, highlighted in the language you name. In
Markdown, a fence does the same: a line of three backquotes above the code and one
below it.

.. markup-example::

   .. rst-example::

      .. code-block:: python

         def press(baskets):
             return baskets * 6

         print(press(2), "litres")

   .. myst-example::

      ```python
      def press(baskets):
          return baskets * 6

      print(press(2), "litres")
      ```

As in Sphinx, ``sourcecode`` is another name for ``code-block``.

A file extension names a language too: ``py`` is ``python`` and ``rs`` is
``rust``. Some names are special:

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Language
     - Effect
   * - ``none``, ``text``, ``plain``
     - The code is not highlighted.
   * - ``default``
     - Python, with no warning if the code turns out to be something else.
   * - No language at all
     - The one the page has set: see :ref:`highlight-directive`.

Options
-------

In Markdown, a fence with only a language takes no options. Write ``{code-block}``,
with the braces, and the language behind it:

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Option
     - Effect
   * - ``caption``
     - A caption above the code. It may contain inline markup.
   * - ``name``
     - A label, to link to the block.
   * - ``linenos``
     - Numbers the lines.
   * - ``lineno-start``
     - Numbers the lines, starting with this number.
   * - ``emphasize-lines``
     - The lines to emphasise, such as ``1,4-6,10-``.
   * - ``dedent``
     - Removes this many spaces from the start of each line, or without a value
       the indentation that all lines share.
   * - ``class``
     - CSS classes for the block.
   * - ``force``
     - No warning if the code cannot be highlighted.

Caption and label
-----------------

.. markup-example::

   .. rst-example::

      .. code-block:: python
         :caption: How much ``press`` makes
         :name: press-example

         litres = press(baskets=2)

      See :ref:`press-example`.

   .. myst-example::

      ```{code-block} python
      :caption: How much ``press`` makes
      :name: press-example

      litres = press(baskets=2)
      ```

      See {ref}`press-example`.

Line numbers and emphasis
-------------------------

The ``emphasize-lines`` option counts from the first line of the block, whatever number
that line shows:

.. markup-example::

   .. rst-example::

      .. code-block:: python
         :lineno-start: 40
         :emphasize-lines: 2,4-

         def harvest(trees):
             baskets = 0
             for tree in trees:
                 baskets += tree.pick()
             return baskets

   .. myst-example::

      ```{code-block} python
      :lineno-start: 40
      :emphasize-lines: 2,4-

      def harvest(trees):
          baskets = 0
          for tree in trees:
              baskets += tree.pick()
          return baskets
      ```

Indented code
-------------

Code copied from inside a function needs no editing:

.. markup-example::

   .. rst-example::

      .. code-block:: python
         :dedent:

             for tree in trees:
                 baskets += tree.pick()

   .. myst-example::

      ```{code-block} python
      :dedent:

          for tree in trees:
              baskets += tree.pick()
      ```

.. _highlight-directive:

One language for the whole page
-------------------------------

The ``highlight`` directive sets the language for everything below it that names none:
code blocks, fences in Markdown, and the :doc:`literal blocks <literal_blocks>` of
reStructuredText. Its option ``linenothreshold`` numbers the lines of every block that
has at least so many. Markdown's code without a fence, indented by four spaces, is never
highlighted.

.. markup-example::

   .. rst-example::

      .. highlight:: rust
         :linenothreshold: 3

      .. code-block::

         let baskets = 12;

      This one is longer:

      .. code-block::

         fn press(baskets: u32) -> u32 {
             baskets * 6
         }

      A block can still name its own language:

      .. code-block:: python

         baskets = 12

   .. myst-example::

      ```{highlight} rust
      :linenothreshold: 3
      ```

      ```
      let baskets = 12;
      ```

      This one is longer:

      ```
      fn press(baskets: u32) -> u32 {
          baskets * 6
      }
      ```

      A block can still name its own language:

      ```python
      baskets = 12
      ```

The setting holds until the next ``highlight``. To go back to the default:

.. markup-example::

   .. rst-example::

      .. highlight:: default

   .. myst-example::

      ```{highlight} default
      ```

The ``force`` option turns off the warnings about code that cannot be highlighted, as it
does for a single block. The language for a whole site is
``highlight_language`` in its :ref:`configuration <rules>`.

The ``code`` directive
----------------------

docutils' own directive does the same with fewer options: ``caption``,
``name``, ``class``, ``force`` and ``number-lines``, which takes the
first number if it is not 1.

.. markup-example::

   .. rst-example::

      .. code:: python
         :number-lines: 10

         litres = press(baskets=2)
         print(litres)

   .. myst-example::

      ```{code} python
      :number-lines: 10

      litres = press(baskets=2)
      print(litres)
      ```

Neither directive takes the options of the other: ``linenos`` on a ``code``
directive is reported.

Differences from Sphinx
-----------------------

- Code is highlighted by other grammars than Pygments', so the colours differ
  in places. A language that has no grammar is shown in one colour, with the
  warning ``code-block.unknown-language``.
- Sessions and tracebacks (``pycon``, ``console``, ``pytb``, …) are not
  highlighted.
- A few languages, such as ``powershell``, have a grammar that fails on some
  code. It is then shown in one colour, with the warning
  ``code-block.highlight-failed``.
- A ``highlight`` inside another block, such as a note, also holds for what
  follows that block.

See also
--------

- :doc:`literalinclude`, to show code from a file.
- :doc:`doctests`, for examples that are tested.
- ``numfig`` in the site's :ref:`configuration <rules>`, to number the captions.
