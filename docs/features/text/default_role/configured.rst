.. _default-role-configured:

Single backquotes as links
==========================

The library of this page has ``default_role = "any"``, so text in backquotes is a
link, to whatever has that name:

.. rst-example::

   See `lists`, or `how to quote someone <block-quotes>`.

``.. default-role::`` still changes the default for the rest of the page. Without
a name, it does not go back to the library's choice but to the title of a work:

.. rst-example::

   .. default-role::

   `The Apple Grower` is a title again.
