.. _intersphinx-example:

Links into other sites
======================

The roles you know also link into the documentation of other projects, if you
tell the site about them. This is Sphinx's intersphinx. All of these links lead
to Python's documentation:

.. markup-example::

   .. rst-example::

      - A class: :py:class:`dict`
      - A function: :func:`len`
      - A term: :term:`bytecode`
      - An option: :option:`-O`
      - A section: :ref:`tut-intro`
      - Whatever it is: :any:`ValueError`

   .. myst-example::

      - A class: {py:class}`dict`
      - A function: {func}`len`
      - A term: {term}`bytecode`
      - An option: {option}`-O`
      - A section: {ref}`tut-intro`
      - Whatever it is: {any}`ValueError`

Markdown has links with ``inv:`` as well, see :ref:`markdown-links`.

Your own site always comes first, then the others in the order in which the site
lists them.

The site says which types work like this, and all others need the name of the other site
in front. Here those are C functions:

.. markup-example::

   .. rst-example::

      :c:func:`python:PyObject_GetAttr`

   .. myst-example::

      {c:func}`python:PyObject_GetAttr`

The link does not show the name, and it also works for a type that does not need it. Without one that is needed, the
warning says what to write.

**Bazel setup:** name the inventory of the other site, a file that every Sphinx
and rinx site publishes as ``objects.inv``, and list it in ``inventories``:

.. code-block:: python

   rinx_inventory(
       name = "python",
       src = "python.inv",
       base_url = "https://docs.python.org/3.13/",
   )

   rinx_site(
       name = "site",
       deps = [":docs"],
       inventories = [":python"],
   )

List the types that need no name in front in the site's ``rinx.toml``, as whole domains
or single types. There are none by default:

.. code-block:: toml

   unprefixed_types = ["py", "std:cmdoption", "std:label", "std:term"]

:ref:`intersphinx` explains where to get the file, and how other sites link to
yours.

Choosing the site
-----------------

``external:`` in front of the name of a role skips your own site. ``external+python:``
looks only at the site with that name:

.. markup-example::

   .. rst-example::

      .. _typesmapping:

      This paragraph has a label that Python's documentation has too.

      - :ref:`Here <typesmapping>`
      - :external:ref:`typesmapping`
      - :external+python:py:func:`open`

   .. myst-example::

      (typesmapping)=
      This paragraph has a label that Python's documentation has too.

      - {ref}`Here <typesmapping>`
      - {external:ref}`typesmapping`
      - {external+python:py:func}`open`

A name in front of the target does the same, as above, if nothing is called that:

.. markup-example::

   .. rst-example::

      :ref:`python:typesmapping`

   .. myst-example::

      {ref}`python:typesmapping`

The ``doc`` role finds pages of other sites only with ``external:``.

Differences from Sphinx
-----------------------

- The build never downloads an inventory. It is a file that you declare.
- Without a list, each type needs the name in front. In Sphinx, none but pages does,
  and ``intersphinx_disabled_reftypes`` lists the exceptions. There it is for roles
  alone, here the list is also for Markdown links such as ``[](#dict)``.
- Inventories of version 1 are not supported.
- A name that no inventory has is reported as ``link.unknown-inventory``.
