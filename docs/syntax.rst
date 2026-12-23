.. _syntax:

Supported syntax
================

rinx implements the parts of reStructuredText and Sphinx that documentation
projects use most, and grows from there. This page is an overview;
:ref:`compatibility` lists every construct with its deviations.
:ref:`features` shows each construct rendered.

A construct rinx does not know is never dropped silently. An unknown directive
is reported as a warning and drawn as a visible error block quoting its source.
A role rinx does not know is reported and keeps the source it was written as,
unless the library's ``rinx_parser.toml`` ignores it (see
:ref:`parser-config`), when it is shown as its text.

reStructuredText
----------------

Supported:

- Headings, lists, quotations, inline markup, smart typography, roles,
  substitutions and comments: :ref:`features-text`.
- Links to the web and to targets on the page: :ref:`features-links`.
- Drawn tables, list tables and CSV tables: :ref:`features-tables`.
- ``.. include::``, ``.. contents::`` and ``.. sectnum::``. Substitutions and
  roles every page shares can live in a library's ``rst_prolog`` or
  ``rst_epilog`` file, which is parsed with each document (see :ref:`rules`).

Not yet supported: footnotes and citations, field lists beyond a document's
leading ``:orphan:``, ``.. raw::``, ``.. class::``, ``.. role::`` with a base
other than ``code``, ``sub`` or ``sup``, ``.. topic::``,
``.. sidebar::`` and ``.. parsed-literal::``.

Sphinx
------

Supported:

- ``.. toctree::`` (including ``:glob:``, ``:numbered:``, ``:maxdepth:`` and
  ``:hidden:``), with navigation, previous/next links and the general index.
- Links to pages, sections, numbers, terms, PEPs and other sites, the glossary
  and the general index: :ref:`features-links`.
- Images, figures, diagrams, math and downloads: :ref:`features-media`.
- Admonitions, ``.. seealso::`` and version changes: :ref:`features-boxes`.
- Literal blocks, code blocks, code from a file and tested examples:
  :ref:`features-code`.
- The Python domain (``py:function``, ``py:class``, ``py:method``,
  ``py:module``, … and their roles), the C domain (``c:function``,
  ``c:struct``, ``c:macro``, …) and the standard domain's ``.. program::`` and
  ``.. option::``. A module's ``:synopsis:`` is shown in the Python Module
  Index, which a site enables with ``domain_indices`` (see :ref:`rules`),
  and as the tooltip of every ``:mod:`` link. Every object takes
  ``:no-index:`` (for a second description of something documented
  elsewhere), ``:no-index-entry:`` and ``:no-contents-entry:``, a signature
  may wrap with a trailing backslash, and an option the object does not take
  is reported as ``directive.unknown-option``. Object and option names are
  case-sensitive, as in Sphinx: ``PyObject_Malloc`` and ``PyObject_MALLOC``
  are two objects, and a reference that differs only in case is reported
  with the spelling it may have meant.
- Publishing an ``objects.inv`` for other sites; see :ref:`intersphinx`.

Not yet supported: autodoc, ``.. only::``, and the ``:envvar:`` and
``:confval:`` objects.

Extensions
----------

These directives come from popular Sphinx extensions and are always
available. rinx has no ``extensions =`` setting.

- **sphinx-design:** :doc:`dropdowns <features/boxes/dropdown>`,
  :doc:`grids <features/boxes/grid>` and
  :doc:`buttons <features/boxes/button_link>`.
- **sphinx-needs:** project-defined entities with ``needtable``,
  ``needflow``, ``needsequence``, ``needpie``, ``needbar``, ``needimport`` and
  ``needextend``, under their own names and rinx's. See :ref:`entities`.
- **sphinxcontrib-plantuml:** ``.. uml::`` and ``.. plantuml::``:
  :doc:`diagrams <features/media/diagrams>`.
- **sphinx-simplepdf:** ``.. if-builder::``.
- **sphinx-immaterial** and **sphinx-toolbox:** ``.. rst-example::``, which shows
  :doc:`reStructuredText and its result <features/code/rst_example>`.
- Jinja-templated sources, which a Sphinx project gets from a ``source-read``
  hook, with ``jinja = True`` on the library.

Diagnostics
-----------

Every warning names its file, line and column, and carries a stable code such
as ``link.broken-ref``. A ``.. noqa: <code>`` comment silences the codes it
names for the block that follows it; in the editor, a diagnostic's quick fix
writes one. :ref:`diagnostics` lists every code.
