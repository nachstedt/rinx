.. _needimport:

Importing a needs.json
======================

The ``needimport`` directive reads the ``needs.json`` that sphinx-needs writes, and turns
each need in it into an entity of your page.

.. markup-example::

   .. rst-example::

      .. needimport:: needs.json

      The press can count on :need:`PM_REQ_1`.

   .. myst-example::

      ```{needimport} needs.json
      ```

      The press can count on {need}`PM_REQ_1`.

The file here comes from the maker of the press. Imported entities are entities
like all others: you can link to them, list them, draw them and connect yours to
them.

The path is relative to the document, or to the source root if it starts with
``/``.

**Bazel setup:** list the file in the ``parse_data`` of the library:

.. code-block:: python

   rinx_library(
       name = "docs",
       srcs = glob(["*.rst", "*.md"]),
       entity_schema = "entities.toml",
       parse_data = ["needs.json"],
   )

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Option
     - Effect
   * - ``version``
     - The version to import. Without it, the ``current_version`` of the file.
   * - ``ids``
     - Import only these needs.
   * - ``filter``
     - Import only the needs that this :ref:`filter <entity-filters>` selects.
   * - ``id_prefix``
     - Put this in front of the ids, and in front of the links between the
       imported needs.
   * - ``tags``
     - Add these to the ``tags`` of every imported entity.

An id can exist only once in a site. ``id_prefix`` makes room for a need that
you import twice:

.. markup-example::

   .. rst-example::

      .. needimport:: needs.json
         :version: 1.0
         :id_prefix: OLD_
         :tags: outdated

      .. entity-table::
         :filter: "PM_REQ" in id
         :columns: id, title, tags

   .. myst-example::

      ```{needimport} needs.json
      :version: 1.0
      :id_prefix: OLD_
      :tags: outdated
      ```

      ```{entity-table}
      :filter: '"PM_REQ" in id'
      :columns: id, title, tags
      ```

A name for the file
-------------------

If many documents import the same file, give it a name in the schema:

.. code-block:: toml

   [import_keys]
   press_maker = "needs.json"

.. markup-example::

   .. rst-example::

      .. needimport:: press_maker
         :filter: type == "spec"
         :id_prefix: KEY_

   .. myst-example::

      ```{needimport} press_maker
      :filter: type == "spec"
      :id_prefix: KEY_
      ```

The path is relative to the schema. The file still belongs into ``parse_data``.
A name goes before a file of the same name.

What the schema decides
-----------------------

- Your schema has to declare the types of the needs. A need of another type is
  left out, with a warning.
- Values are checked as if you had written them.
- A field that the schema does not know gets a warning, unless it is empty or one
  of those that sphinx-needs keeps for itself, such as ``lineno``.
- Back-links in the file are ignored. rinx finds them itself.
- The text of a need becomes the text of the entity. It is read in the
  format of your page, so import texts in reStructuredText into a page of that format.

Differences from sphinx-needs
-----------------------------

- Nothing is downloaded: ``http`` addresses are refused.
- ``needs_import_keys`` is ``[import_keys]`` in the schema. A name that is not
  there gets a warning.
- ``hide``, ``collapse``, ``layout``, ``style`` and ``template`` are not
  supported. The schema decides :doc:`how entities look <appearance>`.
- ``pre_template``, ``post_template``, ``setup``,
  ``allow_type_coercion`` and ``parse_by_doctype`` are not supported.
- A ``needs.json`` cannot hold :ref:`named sections <entity-schema>`.
- A warning about the text of a need has no line number, so a ``noqa`` comment cannot
  silence it.

See also
--------

- :doc:`sphinx_needs`, for moving a whole project.
- :ref:`diagnostics`: the codes that start with ``needimport.``.
