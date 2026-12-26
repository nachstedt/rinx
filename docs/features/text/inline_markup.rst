.. _inline-markup:

Emphasis and inline code
========================

One asterisk on each side stands for emphasis, two for strong emphasis, and two
backquotes for text that is shown exactly as written. In Markdown, one backquote
is enough.

.. markup-example::

   .. rst-example::

      Pick *ripe* fruit, **never** shake the tree, and run ``press``.

   .. myst-example::

      Pick *ripe* fruit, **never** shake the tree, and run `press`.

Where markup starts and ends
----------------------------

Markup starts at the beginning of a word and ends at the end of one.
Punctuation around it is fine, but a space just inside it is not. Nor can one
markup contain another.

Markdown is less strict: there, emphasis can contain other markup, and asterisks
inside a word or a sum are markup, too, unless a backslash stands before them:

.. markup-example::

   .. rst-example::

      Punctuation is fine (*pears*), "**quinces**"!

      Here, 2 * 3 * 4 is only a sum, and so is 2*3*4.

   .. myst-example::

      Punctuation is fine (*pears*), "**quinces**"!

      Here, 2 * 3 * 4 is only a sum, and so is 2\*3\*4.

To mark a part of a word, separate it with a backslash and a space. Neither is
shown, and Markdown does not need them:

.. markup-example::

   .. rst-example::

      A *wind*\ fall is an apple that fell.

   .. myst-example::

      A *wind*fall is an apple that fell.

.. _backslash-escapes:

Writing a character that is markup
----------------------------------

A backslash makes the next character ordinary text. In Markdown, a backslash before
a letter or a digit is only a backslash. For a backslash itself, write two:

.. markup-example::

   .. rst-example::

      Say \*please\*, not \`\`please\`\`. The path is C:\\cider.

   .. myst-example::

      Say \*please\*, not \`\`please\`\`. The path is C:\\cider.

In inline code and :doc:`literal blocks <../code/literal_blocks>`, a
backslash is only a backslash:

.. markup-example::

   .. rst-example::

      Look in ``C:\cider\new``.

   .. myst-example::

      Look in `C:\cider\new`.

See also
--------

- :doc:`roles`, for subscripts, highlighted inline code and more.
- :doc:`default_role/index`, for `single` backquotes.
- :doc:`typography`, for quotes and dashes.
