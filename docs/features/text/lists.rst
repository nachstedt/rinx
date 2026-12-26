.. _lists:

Lists
=====

A line that starts with a bullet or a number is an item of a list.

.. markup-example::

   .. rst-example::

      - Apples

        - Braeburn
        - Topaz

      - Pears

      1. Pick.
      2. Press.
      3. Wait.

   .. myst-example::

      - Apples
        - Braeburn
        - Topaz
      - Pears

      1. Pick.
      2. Press.
      3. Wait.

In reStructuredText, a list needs a blank line above and below, also one inside
another list. In Markdown, a nested list needs none. Between the items, blank lines
are up to you. Everything that belongs to an item lines up with the item's text, be it
a second paragraph, a note, a table or a list of its own:

.. markup-example::

   .. rst-example::

      1. Pick the apples.

         Leave those with wasps in them.

         .. tip:: Go early in the morning.

      2. Press them, all on
         the same day.

   .. myst-example::

      1. Pick the apples.

         Leave those with wasps in them.

         ```{tip}
         Go early in the morning.
         ```

      2. Press them, all on
         the same day.

Bullets
-------

An item starts with ``-``, ``*`` or ``+`` and a space. Another character starts
another list.

Numbers
-------

A list can be numbered with digits, letters or Roman numerals. The number may
end in a full stop or a parenthesis, or stand between two. Markdown has only
digits, with a full stop or a parenthesis behind them. For letters and Roman
numerals, it needs the extension :ref:`attrs_block
<markdown-attrs-block>`.

.. rst-example::

   1. Pick
   2. Press

   a) Apples
   b) Pears

   (i) Bottle
   (ii) Drink

   A. Cellar
   B. Barn

``#.`` counts for you. In Markdown, only the first number matters, so you can
write ``1.`` each time. To start with another number, write it at the first item.
In reStructuredText the build then warns, in case it was a mistake:

.. markup-example::

   .. rst-example::

      #. Pick
      #. Press
      #. Wait

      After a month:

      .. noqa: list.enumerated-start-not-one

      7. Bottle
      #. Drink

   .. myst-example::

      1. Pick
      1. Press
      1. Wait

      After a month:

      7. Bottle
      8. Drink

In reStructuredText, a line of text that happens to start with a number or an
initial is no list if the next line goes on without indentation:

.. markup-example::

   .. rst-example::

      A. Smith planted the first tree.
      It still stands.

   .. myst-example::

      A. Smith planted the first tree.
      It still stands.

If there is no next line, write ``\A. Smith``. In Markdown, a letter never starts a
list, but a number does, whatever the next line is: write ``7\. June``.

Definitions
-----------

A term, and below it, indented, what it means. Markdown needs the extension
``deflist`` for this (see :ref:`markdown-extensions`).

.. rst-example::

   Must
      The juice of freshly pressed fruit.

      It ferments within days.

   *Pomace*
      What is left in the press.

For terms that you link to from other pages, use a :doc:`glossary
<../links/glossary>`.

.. _option-lists:

Command-line options
--------------------

Options and their descriptions, at least two spaces apart. A description may
also start on the next line, indented. Markdown has no such list.

.. rst-example::

   -h, --help          Shows this help.
   -o FILE, --output FILE
                       Writes the recipe to a file.
   --fruit=NAME        The fruit to press.
   -n<count>           How many baskets. What stands in angle brackets may
                       contain spaces.
   /V                  The same as ``--verbose``, on Windows.
   --verbose
       Says more.

       And then some more.

To document a program with options that you can link to, use the ``option``
directive (see :doc:`../domains/command_options`).

Differences from Sphinx
-----------------------

- The full stop or the parentheses of a number are shown as you write them.
  Sphinx always shows a full stop.
- A definition cannot have a classifier (``term : classifier``).
- Field lists (``:name: value``) are shown as text, except for the
  ``:orphan:`` and ``:no-search:`` at the top of a page.

See also
--------

:doc:`quotes_and_lines`, for text that is indented without a marker.
