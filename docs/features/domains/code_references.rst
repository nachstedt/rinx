.. _code-references:

Links to code
=============

The roles of :doc:`Python <python>` and :doc:`C <c>` link to what is described
anywhere on the site. They work alike.

What the link shows
-------------------

.. markup-example::

   .. rst-example::

      - The name as you write it: :py:func:`orchard.press`
      - Its last part: :py:func:`~orchard.press`
      - Another text: :py:func:`the press <orchard.press>`
      - No link at all: :py:func:`!orchard.sing`

   .. myst-example::

      - The name as you write it: {py:func}`orchard.press`
      - Its last part: {py:func}`~orchard.press`
      - Another text: {py:func}`the press <orchard.press>`
      - No link at all: {py:func}`!orchard.sing`

Functions and methods get ``()`` behind their names. You may write it as well.

.. _function-parentheses:

To show no ``()``, set ``add_function_parentheses = false`` in the :ref:`parser
configuration <parser-config>`, as the library of :doc:`this page
<function_parentheses_off/index>` does.

How the name is found
---------------------

A name is looked up as it is, and then as a part of what is around the link: the
class, the module, or the C namespace.

With a dot in front, the search starts close by. If nothing fits there, it takes
any name that ends like this:

.. markup-example::

   .. rst-example::

      :py:func:`.press` finds ``orchard.press`` from any page.

   .. myst-example::

      {py:func}`.press` finds `orchard.press` from any page.

Upper and lower case matter. If a name only differs in that, the warning suggests
it: *did you mean 'MAX_APPLES'?*

.. _default-domain:

Without the domain
------------------

The role ``func`` is short for ``py:func``, and the directive ``function`` for
``py:function``. If a library describes C, change what they are short for.

**Bazel setup:**

.. code-block:: python

   rinx_library(
       name = "c_api",
       srcs = ["index.rst"],
       default_domain = "c",
   )

Differences from Sphinx
-----------------------

- If a name with a dot in front fits several objects, there is no link and the
  warning lists them. Sphinx links to the first.
- A role only links to an object of its own kind. The exceptions are classes and
  exceptions in Python, which stand for each other, and macros in C, which can
  stand for functions and members.
- The general index says a little less, such as ``Basket.add (method)``.

See also
--------

- :doc:`../links/intersphinx/index`, for links to Python's own documentation.
- ``link.broken-object`` and ``link.ambiguous-target`` in :ref:`diagnostics`.
