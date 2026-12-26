.. _hyperlinks:

Web links and targets
=====================

In reStructuredText, write the text of a link and its address in backquotes, with
an underscore behind them. In Markdown, the text stands in brackets and the address
in parentheses:

.. markup-example::

   .. rst-example::

      Read about `growing apples <https://en.wikipedia.org/wiki/Apple>`_.

   .. myst-example::

      Read about [growing apples](https://en.wikipedia.org/wiki/Apple).

The address may also be relative to the page, or a mere ``#`` with an anchor. In
Markdown, these lead to :ref:`pages and names of the project <markdown-links>`.

To show the address itself, leave out the text. In Markdown, put the address in
angle brackets instead. An empty pair of square brackets would show nothing:

.. markup-example::

   .. rst-example::

      Python lives at `<https://www.python.org>`_.

   .. myst-example::

      Python lives at <https://www.python.org>.

Links with a name
-----------------

To keep addresses out of the text, give them a name. In reStructuredText, an
underscore after the name makes the link, and a name of several words needs
backquotes. In Markdown, the name stands in brackets, with an empty pair behind it:

.. markup-example::

   .. rst-example::

      Quinces_ are related to pears. `Apple trees`_ need company.

      .. _Quinces: https://en.wikipedia.org/wiki/Quince
      .. _apple trees: https://en.wikipedia.org/wiki/Apple

   .. myst-example::

      [Quinces][] are related to pears. [Apple trees][] need company.

      [Quinces]: https://en.wikipedia.org/wiki/Quince
      [apple trees]: https://en.wikipedia.org/wiki/Apple

Upper and lower case make no difference. The names belong to the page, so each
page can have a link of its own called ``Quinces``.

In reStructuredText, a name can also stand for another name. In Markdown, you put
the name of the address behind any text:

.. markup-example::

   .. rst-example::

      Kwee_ is Dutch, and `membrillo <quince_>`_ is Spanish.

      .. _quince: https://en.wikipedia.org/wiki/Quince
      .. _Kwee: quince_

   .. myst-example::

      [Kwee][quince] is Dutch, and [membrillo][quince] is Spanish.

      [quince]: https://en.wikipedia.org/wiki/Quince

Links to the same page
----------------------

This section is about reStructuredText. In Markdown, a link to a title or to another
place has a ``#`` in its address, as in ``[the wasps](#the-wasps)``, see
:ref:`markdown-links`.

Every title is a name on its page. An underscore and backquotes make any other
piece of text one:

.. rst-example::

   See `Links with a name`_.

   Beware of _`the wasps` in autumn.

   Did I mention `the wasps`_?

A name without an address stands for what follows it:

.. rst-example::

   Skip to `the end of the story`_.

   A long story about an apple.

   .. _the end of the story:

   It was eaten.

If several names stand above each other, they all lead to the same place. To link
there from other pages, use the :doc:`ref role <references>`.

Links without a name
--------------------

In reStructuredText, two underscores make a link that needs no name. The first such
link goes to the first address that is given this way, the second to the second. In
Markdown, a link with its address behind it has no name:

.. markup-example::

   .. rst-example::

      Both `cider`__ and
      `perry`__ are made in autumn.

      __ https://en.wikipedia.org/wiki/Cider
      __ https://en.wikipedia.org/wiki/Perry

   .. myst-example::

      Both [cider](https://en.wikipedia.org/wiki/Cider) and
      [perry](https://en.wikipedia.org/wiki/Perry) are made in autumn.

In reStructuredText, ``__`` without an address on a line of its own leads to
what follows it.

There, two underscores are also useful with an address in the text. The words are
not a name on the page then, and can be used again:
```here <https://example.com>`__``.

What is a link and what is not
------------------------------

This section is about reStructuredText. In Markdown, the brackets show where a
link starts and ends, and its address stays on one line.

A link starts and ends at the edge of a word. ``Größe_`` and ``C+1_`` are links,
while names of variables, such as my_variable_name, are not. A long name or
address may go on in the next line, if that is indented:

.. code-block:: rst

   .. _a very long name
      for a very long address: https://example.com/a/very/
      long/address

If the name itself contains a colon and a space, or starts with an underscore,
put it in backquotes:

.. code-block:: rst

   .. _`Apples: a guide`: https://example.com/apples

Differences from Sphinx
-----------------------

- A bare web or e-mail address in the text is not turned into a link.
- In reStructuredText, a name that a page gives to two different things is
  reported, and links to neither. Only the first of them gets the anchor. In
  Markdown, the first address counts, and the second is reported.
- A line that starts with ``.. _`` and is no target is reported and shown. A
  space after the underscore is allowed. docutils hides both as comments.
- If a page has more links without a name than addresses for them, those that
  have one still work.
- If a title would get the same anchor as a term, an equation or an entity, the
  title's anchor gets a number.

See also
--------

``link.broken-hyperlink``, ``link.broken-anonymous`` and
``target.duplicate-name`` in :ref:`diagnostics`.
