.. _default-role-index:

Single backquotes
=================

Text in single backquotes, with no role, gets the *default role*. That is the
title of a book or another work, unless you choose another one.

In Markdown, single backquotes stand for :ref:`code <inline-markup>`, so there is no
default role. Name the role instead:

.. markup-example::

   .. rst-example::

      `The Apple Grower` is on the shelf.

   .. myst-example::

      {title}`The Apple Grower` is on the shelf.

``title-reference``, ``title`` and ``t`` are names for the same role.

In reStructuredText, the role may also stand after the text:

.. rst-example::

   The sum is x\ `2`:sup:.

Another default for a page
--------------------------

The ``default-role`` directive takes the name of any role, even one :ref:`of your own
<roles>`. It holds for the rest of the page. Without a name, it goes back to the
title of a work. A name that no role has is reported, and changes nothing.
In Markdown, the directive has no effect.

.. rst-example::

   .. default-role:: code

   Call `press(2)`.

   .. default-role::

   Read `The Apple Grower`.

Another default for a library
-----------------------------

**Bazel setup:** set ``default_role`` on the library, as in Sphinx's
``conf.py``:

.. code-block:: python

   rinx_library(
       name = "docs",
       srcs = glob(["*.rst"]),
       default_role = "any",
   )

``any`` is a popular choice: it makes `text` in backquotes a link. The library of
the page :doc:`configured` is set up like this.

Differences from Sphinx
-----------------------

- An unknown ``default_role`` fails the build. Sphinx only warns.
- The sidebar and the page title show a role in a heading as plain text.

See also
--------

:ref:`any-role`, for the role ``any``.

.. toctree::
   :hidden:

   configured
