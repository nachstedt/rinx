.. _quotes-and-lines:

Quotations and line blocks
==========================

Quote somebody by indenting the text, or in Markdown with a ``>`` before each line.
Keep the line breaks of a poem or an address with a bar before each line.

.. _block-quotes:

Quotations
----------

In reStructuredText, indented text is a quotation. In Markdown, four spaces would
make it code. A last paragraph that starts with ``--`` says who
said it. In Markdown, that takes the extension
:ref:`attrs_block <markdown-attrs-block>`.

.. rst-example::

   My grandmother had a rule for it:

      Never trust an apple without a worm.

      -- Grandmother,
         on her ladder

A quotation can contain lists, notes and other quotations:

.. markup-example::

   .. rst-example::

      From the cellar book:

         Two things make good cider:

         - apples,
         - patience.

            Patience above all.

   .. myst-example::

      From the cellar book:

      > Two things make good cider:
      >
      > - apples,
      > - patience.
      >
      >   > Patience above all.

In reStructuredText, a list that you indent for looks becomes a quotation as
well, so start lists at the left.

.. _line-blocks:

Lines that keep their breaks
----------------------------

A ``|`` before each line keeps the lines apart, as in a poem or an address.
Markdown has no such block. A backslash at the end of a line keeps the break there
(see :ref:`markdown-text`).

.. rst-example::

   | Orchard Lane 3
   | Pippinfield

Indent the text after the ``|`` to indent the line. A ``|`` on its own makes an
empty line, and a line without one continues the line above:

.. rst-example::

   | The wasps came first,
   |    the starlings second,
   |       and I came third.
   |
   | What they left me
     I pressed into cider.

Differences from Sphinx
-----------------------

An indented :doc:`comment <comments>` does not start a quotation.
