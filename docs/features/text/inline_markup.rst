.. _inline-markup:

Emphasis and inline code
========================

One asterisk on each side stands for emphasis, two for strong emphasis, and two
backquotes for text that is shown exactly as written.

.. rst-example::

   Pick *ripe* fruit, **never** shake the tree, and run ``press``.

Where markup starts and ends
----------------------------

Markup starts at the beginning of a word and ends at the end of one.
Punctuation around it is fine, but a space just inside it is not. Nor can one
markup contain another:

.. rst-example::

   Punctuation is fine (*pears*), "**quinces**"!

   Here, 2 * 3 * 4 is only a sum, and so is 2*3*4.

To mark a part of a word, separate it with a backslash and a space. Neither is
shown:

.. rst-example::

   A *wind*\ fall is an apple that fell.

.. _backslash-escapes:

Writing a character that is markup
----------------------------------

A backslash makes the next character ordinary text. For a backslash itself,
write two:

.. rst-example::

   Say \*please\*, not \`\`please\`\`. The path is C:\\cider.

In ``double backquotes`` and :doc:`literal blocks <../code/literal_blocks>`, a
backslash is only a backslash:

.. rst-example::

   Look in ``C:\cider\new``.

See also
--------

- :doc:`roles`, for subscripts, highlighted inline code and more.
- :doc:`default_role/index`, for `single` backquotes.
- :doc:`typography`, for quotes and dashes.
