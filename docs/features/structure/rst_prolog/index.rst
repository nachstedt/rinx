.. _rst-prolog-index:

Text for all pages
==================

``rst_prolog`` is a file that is read at the start of each page, and
``rst_epilog`` is one for the end. They are the place for names, roles and links
that all pages use. This page has such a prolog:

.. literalinclude:: prolog.rst
   :language: rst

And this epilog:

.. literalinclude:: epilog.rst
   :language: rst

So it can use what is defined there:

.. rst-example::

   Welcome to |orchard| in |year|. Find us on the map_, or run
   :python:`print("apple")`.

Pages in Markdown get neither of the two.

**Bazel setup:** both are attributes of the ``rinx_library``. Do not list the
files in ``srcs``.

.. code-block:: python

   rinx_library(
       name = "orchard",
       srcs = ["index.rst"],
       rst_epilog = "epilog.rst",
       rst_prolog = "prolog.rst",
   )

If a page starts with fields such as ``:orphan:``, the prolog follows them.

Differences from Sphinx
-----------------------

- Both are files, not strings in ``conf.py``. The language server also reads them
  from ``conf.py``, if they are plain strings there.
- A mistake in one of them is reported in that file, not on each page.

See also
--------

- :doc:`../../text/substitutions` and :doc:`../../text/roles`.
- :doc:`../includes`, for text that only some pages need.
