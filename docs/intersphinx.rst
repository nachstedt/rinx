.. _intersphinx:

Linking between documentation sites
===================================

Every ``rinx_site`` writes an ``objects.inv``, Sphinx's inventory of the
targets it defines, and can link into other sites through theirs — Sphinx's
intersphinx, with one difference: an inventory is a **pinned build input**,
never downloaded while building. See
:doc:`decisions/023-inventories` for why.

Linking into another site
-------------------------

Declare the inventory, then list it on the site:

.. code-block:: python

   load("@rinx//:defs.bzl", "rinx_inventory", "rinx_site")

   rinx_inventory(
       name = "python",
       src = "@python_objects_inv//file",
       base_url = "https://docs.python.org/3.13/",
   )

   rinx_site(
       name = "site",
       deps = [":docs"],
       inventories = [":python"],
   )

and fetch the file with a checksum in ``MODULE.bazel``:

.. code-block:: python

   http_file = use_repo_rule("@bazel_tools//tools/build_defs/repo:http.bzl", "http_file")

   http_file(
       name = "python_objects_inv",
       url = "https://docs.python.org/3.13/objects.inv",
       sha256 = "…",
   )

Pin a **versioned** URL. An unversioned one (``/3/objects.inv``) is republished
with every docs build, so its checksum stops matching; bumping the version is
then a deliberate change: update the URL, ``base_url`` and ``sha256`` together.
Vendoring the file in the repository works just as well, and is what
``examples/intersphinx/`` does.

The target's name is the inventory's name in documents (Sphinx's
``intersphinx_mapping`` key); set ``inventory_name`` to use another. It cannot be the
name of a :ref:`namespace <namespaces>` in the site, such as that of your own module.

Writing references
------------------

Write the inventory's name in front of the target. This works for every role
that an inventory has targets for, except ``:doc:``, which takes
``:external:doc:`` instead (see :ref:`below <external-role>`):

.. markup-example::
   :no-result:

   .. rst-example::

      :py:class:`python:dict`, :term:`python:bytecode`, :option:`python:-O`
      :ref:`python:tut-intro`                  — shows the title Python gives the label
      :ref:`the tutorial <python:tut-intro>`   — an explicit title still wins
      :any:`python:dict`                       — any entry type

   .. myst-example::

      {py:class}`python:dict`, {term}`python:bytecode`, {option}`python:-O`
      {ref}`python:tut-intro`                  — shows the title Python gives the label
      {ref}`the tutorial <python:tut-intro>`   — an explicit title still wins
      {any}`python:dict`                       — any entry type

The link does not show the prefix: the first one reads ``dict``.

Markdown can also link with ``inv:``, see :ref:`markdown-links`.

.. _unprefixed-types:

Without a prefix
~~~~~~~~~~~~~~~~

For some types the prefix is only in the way. List them as ``unprefixed_types``
in the site's :ref:`rinx.toml <site-config>`:

.. code-block:: toml

   unprefixed_types = ["py", "std:term"]

Now ``:py:class:`dict``` and ``:term:`bytecode``` lead to Python's documentation,
unless this site has such a class or term, which always comes first. Of several
inventories, the first one in ``inventories`` that has the target wins.
``:ref:`` still needs the prefix.

An entry is a whole domain or a single type, spelled as an inventory spells it:

.. list-table::
   :header-rows: 1

   * - Entry
     - What needs no prefix
   * - ``py``
     - Everything from Python: ``py:class``, ``py:function``, ``py:module``, …
   * - ``py:class``
     - Python classes. ``:py:class:`` also finds exceptions, which are
       ``py:exception``: the type of what is found counts, not the role.
   * - ``c``, ``cpp``, ``js``, ``rst``
     - Everything from these domains. rinx has no roles for the last three, but
       ``:any:`` and Markdown links find their targets.
   * - ``std:label``
     - Labels, for ``:ref:``, also those of another :ref:`namespace <namespaces>` of
       this site, which ``:numref:`` then finds as well
   * - ``std:term``
     - Glossary terms, for ``:term:``
   * - ``std:cmdoption``
     - Command line options, for ``:option:``
   * - ``std:envvar``, ``std:confval``, ``std:token``
     - Other things that ``:any:`` finds
   * - ``std:doc``
     - Pages, for ``:any:`` and Markdown links. ``:doc:`` names a page by its
       path and never leaves this site without ``external``.
   * - ``cmake:command``, ``cmake``
     - A type or a domain that an extension of Sphinx adds, if one of the
       ``inventories`` has it
   * - ``entity:req``
     - An entity type of the site's ``entity_schema``, one by one; ``entity``
       alone is an error. This has no effect yet, since entity roles do not
       search inventories.

The list is empty by default, and an entry that names nothing fails the build.
``:any:`` and a plain Markdown link, such as ``[](#dict)``, search the listed
types alone. So a name you mistyped does not lead to another site by chance, and
what a page links to does not change because that site added a label.

.. tip::

   In Sphinx, everything but pages needs no prefix. This line does the same for
   its own domains:

   .. code-block:: toml

      unprefixed_types = ["c", "cpp", "js", "py", "rst", "std:cmdoption", "std:confval", "std:envvar", "std:label", "std:term", "std:token"]

   ``rinx init --from-sphinx`` writes the list for a project with an
   ``intersphinx_mapping``, without the types in its
   ``intersphinx_disabled_reftypes``. If the project reads Markdown, the list has
   every type, since links such as ``[](#dict)`` do not follow that setting in
   Sphinx. Add those that other extensions define.

If a reference lacks its prefix, the warning names both ways to fix it:

.. code-block:: text

   warning: index.rst:4:5: link.broken-ref: broken ref 'tut-intro' (the inventory 'python' has it as std:label: write 'python:tut-intro', or add 'std:label' to unprefixed_types in rinx.toml)

.. _external-role:

Choosing where to search
~~~~~~~~~~~~~~~~~~~~~~~~

To pick an inventory, or to skip this site, as in Sphinx:

.. markup-example::
   :no-result:

   .. rst-example::

      :ref:`python:tut-intro`             — a `name:` prefix, tried after the target as written
      :external:py:class:`dict`           — any inventory and type, never this site
      :external+python:ref:`tut-intro`    — the `python` inventory only
      :external:doc:`tutorial/index`      — a page, named as the inventory lists it

   .. myst-example::

      {ref}`python:tut-intro`             — a `name:` prefix, tried after the target as written
      {external:py:class}`dict`           — any inventory and type, never this site
      {external+python:ref}`tut-intro`    — the `python` inventory only
      {external:doc}`tutorial/index`      — a page, named as the inventory lists it

A label of another :ref:`namespace <namespaces>` of this site counts as external, and is
found before those of the inventories.

``external`` works on ``ref``, ``doc``, ``term``, ``option``, ``any`` and every
domain role. An external ``doc`` target is the other
site's document name exactly as written — never relative to the page it is
written on, and without a leading ``/``.

.. list-table::
   :header-rows: 1

   * - Code
     - Meaning
   * - ``link.broken-ref``, ``link.broken-object``, …
     - Found neither here nor in any inventory searched — the role's usual code.
       Also for a target that lacks its prefix.
   * - ``link.unknown-inventory``
     - ``external+name`` names neither an inventory the site declares nor a namespace.

Both are ordinary render warnings: a ``noqa`` comment silences them and
``strict_links = True`` makes them fatal. A file that is not an inventory, or two
inventories with one name, fails the build instead, since no document could
have caused it.

Letting other sites link into yours
-----------------------------------

Nothing to configure: ``objects.inv`` is written at the site's root. A Sphinx
project lists it in ``intersphinx_mapping`` like any other. Another
``rinx_site`` can depend on it without building the pages, through the
``inventory`` output group:

.. code-block:: python

   filegroup(
       name = "docs_objects_inv",
       srcs = ["//docs:site"],
       output_group = "inventory",
   )

   rinx_inventory(
       name = "docs",
       src = ":docs_objects_inv",
       base_url = "../docs/",   # relative to this site's root when deployed side by side
   )

``examples/intersphinx/BUILD.bazel``'s ``sibling_site`` is exactly this.

What the inventory lists
------------------------

Documents (``std:doc``), every internal label (``std:label``, with the title a bare
``ref`` would show), glossary terms, options, Python and C objects, and the
general index. Unlike Sphinx it also lists labels without a title, so an
entity or a named directive can be linked from another site; like Sphinx it
lists no equations. A label that several :ref:`namespaces <namespaces>` of the site define
has the name of one in front, as ``extdocs:installation``, unless it is that of the site's
own module.

Live preview
------------

The VS Code preview resolves against the inventories the language server has
loaded, kept whole rather than pruned as the build's index prunes them, so a
reference you have just written to any external target resolves at once (see
:ref:`vscode-preview`).
