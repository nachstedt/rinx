.. _migrating-sphinx-needs:

Migrating from sphinx-needs
===========================

What sphinx-needs calls a need is an entity here. Your documents can mostly stay
as they are, because rinx knows the directives by their old names, too. What
sphinx-needs has built in or reads from ``conf.py`` is in a :doc:`schema <schema>` here.

The schema
----------

``rinx init --from-sphinx`` writes the schema along with the rest of the
:ref:`Bazel build <getting-started>`. If your settings are in an
``ubproject.toml``, you can also turn them into a schema on their own:

.. code-block:: bash

   rinx needs_schema --ubproject ubproject.toml --output entities.toml

With ``--schemas schemas.json``, the rules in that file are converted as well.

Need types, fields, links, statuses, ``needs_id_required``,
``needs_import_keys`` and the rules for one type of need are converted. Every
type gets every field and every link, since sphinx-needs does not say which
belongs where. Constraints, variants, global options, links that a function
computes and rules with conditions have no equivalent. The command prints those
it finds, so that you can decide what to do about them.

In VS Code, you can edit the documents of a sphinx-needs project before you
migrate anything: see :ref:`vscode`.

Names
-----

.. list-table::
   :header-rows: 1
   :widths: 35 35 30

   * - sphinx-needs
     - rinx
     - Page
   * - ``.. needtable::``
     - ``.. entity-table::``
     - :doc:`tables`
   * - ``.. needflow::``
     - ``.. entity-flow::``
     - :doc:`flowcharts`
   * - ``.. needsequence::``
     - ``.. entity-sequence::``
     - :doc:`sequence_diagrams`
   * - ``.. needpie::``
     - ``.. entity-pie::``
     - :doc:`charts`
   * - ``.. needbar::``
     - ``.. entity-bar::``
     - :doc:`charts`
   * - ``.. needuml::``
     - ``.. entity-diagram::``
     - :doc:`architecture`
   * - ``.. needarch::``
     - ``.. entity-arch::``
     - :doc:`architecture`
   * - ``.. needextend::``
     - ``.. entity-update::``
     - :doc:`updates`
   * - ``.. needimport::``
     - ``.. needimport::``
     - :doc:`importing`
   * - ``:need:``
     - A :ref:`role <entity-roles>` in your schema
     - :doc:`schema`
   * - ``needs_import_keys``
     - ``[import_keys]`` in the schema
     - :doc:`importing`

Both names of a directive do the same. Only the codes of the warnings are always
those of rinx: ``entity-table.invalid-filter``, for example. How a directive
differs from the original is on its page.

What is missing
---------------

- Filters written in Python, and ``filter-func``. rinx has a
  :ref:`filter language <entity-filters>` of its own, which covers what most
  filters use and tells you about the rest.
- Dynamic functions, such as ``[[copy('id')]]``.
- ``.. needservice::``, since a build does not ask services on the internet.
  Save the needs with a last Sphinx build to a ``needs.json``, and
  :doc:`import <importing>` that.
- ``.. needlist::``, ``.. needreport::``, ``.. needextract::`` and
  ``.. list2need::``.
- The other roles of sphinx-needs, such as ``:need_outgoing:``.

What is new
-----------

- :ref:`Named sections <entity-schema>` with paragraphs, notes and code in them.
- Links that know what they should lead to.
- Values, ids and relations that are checked while you write.

See also
--------

- :ref:`compatibility`, for the state of every directive.
