.. _literal-blocks:

Literal blocks
==============

In reStructuredText, two colons at the end of a paragraph start a literal block. Its
text is shown exactly as typed, with every space, and no markup in it is read.

.. rst-example::

   This is how the baskets are stacked::

      apples   apples   apples
          pears    pears
              *wasps*

Markdown has no such colons. There, the text stands between two lines of three
backquotes, and need not be indented. The word ``text`` turns off highlighting;
:doc:`code_blocks` lists other names:

.. myst-example::

   This is how the baskets are stacked:

   ```text
   apples   apples   apples
       pears    pears
           *wasps*
   ```

The rest of this page is about reStructuredText.

A blank line does not end the block. The first line that is indented no further
than the paragraph does.

What becomes of the colons
--------------------------

Directly after a word, one colon is left. After a space, or on a line of their
own, both are gone:

.. rst-example::

   The label says::

      Keep cool.

   The label says it all ::

      Keep cool.

   ::

      Keep cool.

A backslash keeps both and starts no block. What is indented below is then an
ordinary quote:

.. rst-example::

   Note the two colons\::

      Keep *cool*.

Quoting without indentation
---------------------------

The block need not be indented if each of its lines starts with the same
punctuation character. That suits a quoted mail:

.. rst-example::

   The cellar wrote::

   > The cider is ready.
   > Bring glasses.

Highlighting
------------

A literal block names no language, so it is highlighted in the one the page or
the site has set: see :ref:`highlight-directive`. To name one for a single
block, use a :doc:`code block <code_blocks>`.

See also
--------

- :doc:`code_blocks`, for captions, line numbers and emphasis.
- ``literal-block.expected`` in :ref:`diagnostics`: two colons with no block
  below them.
