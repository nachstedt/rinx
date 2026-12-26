.. _default-role-configured:

Single backquotes as links
==========================

The library of this page has ``default_role = "any"``, so text in backquotes is a
link, to whatever has that name. This is for reStructuredText only, since
backquotes mean code in Markdown:

.. rst-example::

   See `lists`, or `how to quote someone <block-quotes>`.

The ``default-role`` directive still changes the default for the rest of the
page. Without a name, it does not go back to the library's choice but to the
title of a work:

.. rst-example::

   .. default-role::

   `The Apple Grower` is a title again.
