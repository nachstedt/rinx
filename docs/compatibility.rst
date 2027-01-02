.. _compatibility:

Supported features
==================

Everything in `reStructuredText <https://docutils.sourceforge.io/rst.html>`__,
`Sphinx <https://www.sphinx-doc.org/>`__ and popular Sphinx extensions, and how
much of it rinx supports. :ref:`MyST Markdown <compatibility-myst>` has a section
of its own. Each feature links to its page, which shows how to use
it and what is different. The notes here are the short version.

If you use something that rinx does not know, you get a warning, and your page
shows :doc:`what you wrote <features/problems/unknown_directives>`.

.. list-table::
   :header-rows: 1

   * - Status
     - Meaning
   * - ✅
     - Supported.
   * - ✅ ℹ️
     - Supported, with deliberate deviations listed in the notes.
   * - 🔶
     - Partially supported: the notes list what is still missing.
   * - ❌
     - Not supported.

Heading adornments
------------------

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - :doc:`Headings <features/text/headings>`, underlined
     - ✅ ℹ️
     - - A line shorter than four characters below a longer title is text.
   * - :doc:`Headings <features/text/headings>`, with a line above **and** below
     - ✅ ℹ️
     - - A title whose lines differ is reported, and still a heading.
   * - :ref:`Ids of headings <heading-ids>`, the ``#pruning`` in an address
     - ✅ ℹ️
     - - A repeated title gets ``pruning-1`` and one without Latin letters
         ``section-1``, as in docutils. Sphinx counts both as ``id1``, ``id2``.
   * - Section titles inside nested content (block quotes, lists, tables,
       directive content)
     - ✅ ℹ️
     - - Reported, as in docutils, but kept as headings.
   * - Per-document level reset vs. project-wide level tracking
     - 🔶
     - - Heading levels are assigned per document.
   * - Inline markup and roles inside heading text
     - ✅
     -

.. _compatibility-inline-markup:

Inline markup
-------------

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - :doc:`Emphasis <features/text/inline_markup>` (``*text*``) and strong
       emphasis (``**text**``)
     - ✅
     -
   * - :doc:`Inline literals <features/text/inline_markup>` (double-backquoted
       text)
     - ✅
     -
   * - :ref:`Links to sections <ref-role>` (``:ref:``)
     - ✅ ℹ️
     - - A label without a title shows its name; Sphinx warns.
   * - :doc:`features/text/roles`: ``:program:``
     - ✅
     -
   * - :doc:`Web links and targets <features/links/hyperlinks>`, named and
       anonymous
     - 🔶
     - - A bare web or e-mail address is not turned into a link.
       - A name given to two things is reported and links to neither.
       - A line that starts with ``.. _`` and is no target is reported, not
         hidden as a comment.
   * - :doc:`Targets in a sentence <features/links/hyperlinks>` (``_`text```)
     - ✅ ℹ️
     - - ``:ref:`` without a title shows the target's name; Sphinx warns.
   * - :doc:`Smart typography <features/text/typography>` (``"``, ``'``,
       ``---``, ``--``, ``...``)
     - 🔶
     - - The quotes are always English.
       - ``smartquotes_action`` and ``smartquotes_excludes`` are missing.
   * - Inline-markup recognition rules (start/end-string context)
     - ✅
     -
   * - :ref:`Backslash escapes <backslash-escapes>`
     - ✅
     -
   * - :doc:`Formulas <features/media/math>` in a sentence (``:math:``)
     - ✅ ℹ️
     - - MathML made by the build, not MathJax in the browser.
   * - :doc:`Links to equations <features/media/math>` (``:eq:``)
     - ✅
     -
   * - .. _compatibility-math-numref:

       ``:math:numref:`` role
     - ❌
     - ``:eq:`` does the same.
   * - :ref:`Links to anything <any-role>` (``:any:``)
     - ✅ ℹ️
     - - A name of several things is reported, not linked to the first.
       - Terms and labels without a title are found; Sphinx misses them.
   * - :ref:`Links to pages <doc-role>` (``:doc:``)
     - ✅ ℹ️
     - - A leading ``/`` stands for the root of the workspace, and ``extdocs:/`` for that
         of :ref:`another module <external-modules>`, as in every path.
       - The path may end in ``.rst`` or ``.md``.
   * - :doc:`features/media/downloads` (``:download:``)
     - ✅ ℹ️
     - - The file must be declared in ``downloads``, and lie below the source root.
       - It keeps its path under ``_downloads/``.
   * - :doc:`Links by number <features/links/numref>` (``:numref:``)
     - ✅ ℹ️
     - - Sections that ``.. sectnum::`` numbers have a number, too.
       - ``numfig_format`` takes ``{number}``, but not ``{name}``.
   * - :doc:`features/text/roles`: ``:code:``
     - ✅ ℹ️
     - - Simpler HTML, and other grammars than Pygments'.
   * - :doc:`PEP, RFC, CVE and CWE <features/links/registry_roles>`
       (``:pep:``, ``:rfc:``, ``:cve:``, ``:cwe:``)
     - ✅ ℹ️
     - - ``:cve:`` checks its target.
       - The addresses are set in ``rinx.toml``, not in ``docutils.conf``.
   * - :doc:`Plain links to PEPs and RFCs <features/links/registry_roles>`
       (``:pep-reference:``, ``:rfc-reference:``)
     - ✅ ℹ️
     - - ``pep_file_url_template`` is not supported.
   * - :doc:`Index entries in a sentence <features/links/index_entries>`
       (``:index:``)
     - ✅
     -
   * - :doc:`features/text/roles`: ``:sub:``/``:subscript:`` and
       ``:sup:``/``:superscript:``
     - ✅ ℹ️
     - - Plain text in the navigation and the page title.
   * - :doc:`Default role <features/text/default_role/index>` (single-backquoted
       text without a role), and a role written after the text
       (```text`:role:``)
     - ✅ ℹ️
     - - An unknown library ``default_role`` fails the build.
   * - :doc:`features/text/roles`: ``:title-reference:``/``:title:``/``:t:``
     - ✅ ℹ️
     - - Plain text in the navigation and the page title.
   * - .. _compatibility-semantic-roles:

       Semantic markup roles (``:abbr:``, ``:command:``, ``:dfn:``,
       ``:file:``, ``:guilabel:``, ``:kbd:``, ``:mailheader:``,
       ``:makevar:``, ``:manpage:``, ``:menuselection:``, ``:mimetype:``,
       ``:newsgroup:``, ``:regexp:``, ``:samp:``)
     - ❌
     - - Shown as written and reported as ``interpreted.unsupported-role``,
         which the language server shows as information in a Sphinx project.
   * - .. _compatibility-docutils-roles:

       docutils' explicit roles (``:emphasis:``, ``:strong:``, ``:literal:``,
       ``:abbreviation:``/``:ab:``, ``:acronym:``/``:ac:``, ``:raw:``)
     - ❌
     - - Shown as written and reported as ``interpreted.unsupported-role``.

Domain-object roles are listed under their domain in
:ref:`compatibility-domains` below.

Block-level elements
--------------------

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - :doc:`Bullet lists <features/text/lists>`
     - ✅
     -
   * - :doc:`Enumerated lists <features/text/lists>`
     - ✅ ℹ️
     - - Shown with the punctuation as written: ``(a)`` or ``a.``.
   * - :doc:`Definition lists <features/text/lists>`
     - 🔶
     - - Term classifiers (``term : classifier``) are not supported.
   * - Field lists
     - 🔶
     - - Only a document's leading field list, which may stand below comments
         and targets, is read, and only ``:orphan:`` and ``:no-search:``
         (``:nosearch:``) are interpreted.
       - Field lists are shown as text, and so are a leading ``:abstract:`` and
         ``:dedication:``, which docutils makes topics of.
   * - :ref:`Option lists <option-lists>`
     - ✅
     -
   * - :doc:`Literal blocks <features/code/literal_blocks>`
     - ✅
     -
   * - Blocks nested in each other
     - ✅ ℹ️
     - - At most 32 deep, an ``.. include::`` counting as one level; deeper
         blocks are reported and shown as written.
   * - :ref:`Block quotes and attributions <block-quotes>`
     - ✅ ℹ️
     - - An indented comment does not start one.
   * - :ref:`Line blocks <line-blocks>`
     - ✅
     -

Tables
------

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - :doc:`Grid tables <features/tables/tables>`
     - ✅
     -
   * - :doc:`Simple tables <features/tables/simple_tables>`
     - ✅
     -
   * - :doc:`A title for a drawn table <features/tables/table_directive>`
       (``.. table::``)
     - ✅
     -
   * - :doc:`List tables <features/tables/list_table>` (``.. list-table::``)
     - ✅
     -
   * - :doc:`CSV tables <features/tables/csv_table>` (``.. csv-table::``)
     - ✅ ℹ️
     - No ``:url:``; files in UTF-8 only.

.. _compatibility-directives:

Directives
----------

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - A directive's block: arguments, options and content
     - ✅ ℹ️
     - - Missing or surplus arguments, content for a directive that takes
         none, and no content for one that needs some are reported and the
         directive is read anyway, where docutils discards it.
       - Text directly below the options, before a blank line, starts the
         content; docutils refuses it as an invalid option block.
       - An option the directive does not take warns as
         ``directive.unknown-option``; one Sphinx or the extension takes and
         rinx does not, as ``directive.unsupported-option``, saying what to
         write instead. Both are ignored, where docutils discards the
         directive.
       - An option given twice under the same spelling warns as
         ``directive.duplicate-option`` and a flag written with a value as
         ``directive.flag-with-value``; both are read, where docutils
         discards the directive.
       - A value an option does not take is reported and the option ignored;
         of a list of classes, only the names nothing is left of are. docutils
         discards the directive.
   * - :doc:`Table of contents <features/structure/toctree/index>`
       (``.. toctree::``)
     - 🔶
     - - ``:class:`` is not supported.
       - The title an entry gives to a page with several top-level titles
         replaces the first of them; Sphinx ignores it.
       - An entry with a suffix names only a document of that format:
         ``page.md`` does not name ``page.rst``, as it does in Sphinx.
       - A page too deep for ``:numbered: 2`` in one toctree gets its number
         from another that lists it higher up; Sphinx may leave it without one.
       - A page or section whose title shows no text, such as only an image
         without ``:alt:``, is listed by its document name or ``id``; Sphinx
         gives an empty link.
   * - :doc:`Code blocks <features/code/code_blocks>` (``.. code-block::``,
       ``.. sourcecode::``)
     - ✅ ℹ️
     - - Other grammars than Pygments'; sessions and tracebacks are not
         highlighted.
   * - :doc:`features/code/code_blocks` (``.. code::``)
     - ✅
     -
   * - :ref:`highlight-directive` (``.. highlight::``)
     - ✅ ℹ️
     - - Applies to the rest of the document, not just the enclosing block.
   * - :doc:`features/links/index_entries` (``.. index::``)
     - 🔶
     - - ``:name:`` is not supported.
   * - :doc:`Admonitions <features/boxes/admonitions>` (``.. note::``,
       ``.. attention::``, ``.. caution::``, ``.. danger::``, ``.. error::``,
       ``.. hint::``, ``.. important::``, ``.. tip::``, ``.. warning::``,
       ``.. admonition::``)
     - ✅ ℹ️
     - - A reference to the ``:name:`` of an ``.. admonition::`` shows its title.
         Sphinx has no text for it.
       - The class ``dropdown`` folds the text, as ``:collapsible:`` does, and
         ``toggle-shown`` beside it starts it unfolded. In Sphinx this takes the
         extension sphinx-togglebutton.
   * - :doc:`features/boxes/seealso` (``.. seealso::``)
     - 🔶
     - - ``:collapsible:`` is not supported, and the class ``dropdown`` does not
         fold the text.
   * - :doc:`Version changes <features/boxes/version_changes>`
       (``.. versionadded::``, ``.. versionchanged::``, ``.. deprecated::``)
     - ✅ ℹ️
     - A comment above the text does not move the label to a line of its own.
   * - .. _compatibility-versionremoved:

       ``.. versionremoved::``
     - ❌
     -
   * - :doc:`features/media/images` (``.. image::``)
     - ✅ ℹ️
     - - The file must be declared in ``images``, and lie below the source root.
       - ``:scale:`` needs a ``:width:`` or ``:height:``.
       - The ``logo.*`` wildcard is not supported.
   * - :doc:`features/media/figures` (``.. figure::``)
     - ✅ ℹ️
     - - As ``.. image::``.
   * - :doc:`features/structure/includes` (``.. include::``)
     - ✅ ℹ️
     - - ``:parser:`` takes the names for reStructuredText and MyST Markdown, and
         ``:encoding:`` is UTF-8 only.
       - The path of an include within an included file starts at the folder of
         that file.
       - The file must be declared in ``parse_data``, and not in ``srcs``, and lie below
         the source root.
   * - :doc:`Code from a file <features/code/literalinclude>`
       (``.. literalinclude::``)
     - ✅ ℹ️
     - - ``:pyobject:`` is not supported.
       - The file must be declared in ``parse_data``, and lie below the source root.
   * - :doc:`Tested examples <features/code/doctests>`
       (``sphinx.ext.doctest``: ``.. doctest::``, ``.. testcode::``,
       ``.. testoutput::``, ``.. testsetup::``, ``.. testcleanup::``)
     - ✅ ℹ️
     - - Run by a Bazel test, not by the site build.
       - Code whose lines are all indented is run without that indentation;
         Sphinx fails it.
   * - :doc:`Doctest blocks <features/code/doctests>` (``>>>`` without a
       directive)
     - ✅
     -
   * - :doc:`features/structure/contents` (``.. contents::``)
     - ✅ ℹ️
     - - Titles above the list do not lead back to it.
   * - :doc:`features/structure/sectnum` (``.. sectnum::``,
       ``.. section-numbering::``)
     - ✅ ℹ️
     - - ``:prefix:`` and ``:suffix:`` are trimmed of whitespace.
   * - :doc:`Equations <features/media/math>` (``.. math::``)
     - 🔶
     - - ``math_number_all`` and ``math_numfig`` are not supported.
       - LaTeX nests at most 32 levels deep, a ``\frac{}{}`` counting as two; a
         formula nested deeper is reported and shown as written.
       - ``\eqref`` finds only a ``\label`` of the same formula, on a line with a
         ``\tag`` or a number of its own, which an equation that rinx numbers
         does not have; any other is reported.
       - Text in a formula (``\text``, ``\mbox`` and the like) holds no ``$…$``,
         and ``\textnormal`` and ``\textup`` do not stand inside it; either is
         reported.
   * - .. _compatibility-autodoc:

       autodoc (``.. automodule::``, ``.. autofunction::``, …)
     - ❌
     - - Out of scope: it would import user code.
   * - :doc:`Rubrics <features/text/rubric>` (``.. rubric::``)
     - ✅
     -
   * - .. _compatibility-topic:

       ``.. topic::``, ``.. sidebar::``
     - ❌
     -
   * - .. _compatibility-epigraph:

       ``.. epigraph::``, ``.. highlights::``, ``.. pull-quote::``
     - ❌
     -
   * - .. _compatibility-compound:

       ``.. compound::``, ``.. container::``
     - ❌
     -
   * - .. _compatibility-parsed-literal:

       ``.. parsed-literal::``
     - ❌
     -
   * - .. _compatibility-raw:

       ``.. raw::``
     - ❌
     -
   * - .. _compatibility-class:

       ``.. class::`` / ``.. rst-class::``
     - ❌
     - - docutils' directive setting a class on the next element is not
         implemented.
       - Under the ``py`` default domain a bare ``.. class::`` is
         ``.. py:class::``, as in Sphinx: it documents a Python class, without
         a warning. Under ``c`` it is reported as ``directive.unknown``.
       - ``.. rst-class::``, Sphinx's name for docutils' meaning, is reported
         as ``directive.unknown``.
   * - Letter case of directive, role and option names
     - ✅ ℹ️
     - - Ignored, as in docutils and Sphinx: ``.. Note::``, ``:PEP:`8```.
       - An entity type, section, field or role an entity schema declares with
         capitals is found too, and one written exactly as declared always
         means itself; docutils never finds such a name. When two of them
         differ only in letter case, any other spelling means the lower-case
         one, or is reported if there is none.
       - Also after ``external:``, as in ``:external:Ref:``, which Sphinx
         reports as unknown.
   * - Roles rinx does not implement
     - ✅ ℹ️
     - - Shown as the source they were written as, and reported: a role
         docutils or Sphinx defines as ``interpreted.unsupported-role``, any
         other as ``interpreted.unknown-role``, as docutils reports it. The
         latter includes the bare name of a role of another domain than the
         default, such as ``:macro:`` where ``py`` is the default domain.
       - A library's ``rinx_parser.toml`` may list them as ``ignored_roles``,
         which are then shown as their text, as docutils' generic role shows
         it, and not reported.
   * - :doc:`Roles of your own <features/text/roles>` (``.. role::``)
     - 🔶
     - - Only based on ``code``, ``sub`` or ``sup``.
       - Cannot replace a role that rinx has.
   * - :doc:`features/text/default_role/index` (``.. default-role::``)
     - ✅
     -
   * - .. _compatibility-meta:

       ``.. meta::``
     - ❌
     -
   * - .. _compatibility-centered:

       ``.. centered::``
     - ❌
     -
   * - .. _compatibility-hlist:

       ``.. hlist::``
     - ❌
     -
   * - .. _compatibility-productionlist:

       ``.. productionlist::``
     - ❌
     -
   * - .. _compatibility-only:

       ``.. only::``
     - ❌
     - - :doc:`if-builder <features/structure/if_builder>` covers the builder
         case.
   * - .. _compatibility-authors:

       ``.. sectionauthor::``, ``.. moduleauthor::``, ``.. codeauthor::``
     - ❌
     -
   * - .. _compatibility-target-notes:

       ``.. target-notes::``
     - ❌
     -

.. _compatibility-extension-directives:

Extension directives
--------------------

rinx has no ``extensions =`` setting: a supported extension directive is
always available, and its name cannot be used by an entity schema.

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - :doc:`Dropdowns <features/boxes/dropdown>` (``.. dropdown::``,
       sphinx-design)
     - ✅ ℹ️
     - No project-wide defaults for the options.
   * - :doc:`Grids <features/boxes/grid>` (``.. grid::``,
       ``.. grid-item::``, sphinx-design)
     - ✅ ℹ️
     - No project-wide defaults for the options.
   * - :doc:`Buttons <features/boxes/button_link>` (``.. button-link::``,
       sphinx-design)
     - ✅ ℹ️
     - ``:ref-type:`` is refused.
   * - .. _compatibility-sphinx-design:

       ``:octicon:`` role, material icons, ``.. button-ref::``,
       ``.. card::``, ``.. grid-item-card::``, ``.. tab-set::``
       (sphinx-design)
     - ❌
     -
   * - :doc:`Tables of entities <entities/tables>` (``.. entity-table::``, ``..
       needtable::`` of sphinx-needs)
     - ✅ ℹ️
     - - ``:style: datatables`` and the options that call Python are not
         supported.
   * - :doc:`Flowcharts of entities <entities/flowcharts>` (``..
       entity-flow::``, ``.. needflow::`` of sphinx-needs)
     - ✅ ℹ️
     - - Draws every relation, not just ``links``.
       - ``:highlight:``, ``:root_id:`` and others are not supported.
   * - :doc:`Sequence diagrams of entities <entities/sequence_diagrams>` (``..
       entity-sequence::``, ``.. needsequence::`` of sphinx-needs)
     - ✅ ℹ️
     - - ``:relations:`` is mandatory.
   * - :doc:`Pie charts <entities/charts>` (``.. entity-pie::``, ``..
       needpie::`` of sphinx-needs)
     - ✅ ℹ️
     - - ``:explode:``, ``:shadow:`` and ``:style:`` are not supported.
   * - :doc:`Bar charts <entities/charts>` (``.. entity-bar::``, ``..
       needbar::`` of sphinx-needs)
     - ✅ ℹ️
     - - ``:style:`` is not supported.
   * - .. _compatibility-needlist:

       ``.. needlist::`` (sphinx-needs)
     - ❌
     -
   * - :doc:`Importing needs <entities/importing>` (``.. needimport::`` of
       sphinx-needs)
     - ✅ ℹ️
     - - Nothing is downloaded.
       - The options for layouts and templates are not supported.
   * - :doc:`Updating entities <entities/updates>` (``.. entity-update::``,
       ``.. needextend::`` of sphinx-needs)
     - ✅ ℹ️
     - - Contradicting updates warn, and the title cannot be changed.
   * - ``.. needservice::`` (sphinx-needs)
     - ❌
     - - Refused, since a build asks no services. :doc:`Import a needs.json
         <entities/importing>` instead.
   * - Dynamic functions (``[[copy('id')]]``, sphinx-needs)
     - ❌
     -
   * - :doc:`features/media/diagrams` (``.. uml::`` / ``.. plantuml::`` of
       sphinxcontrib-plantuml)
     - ✅ ℹ️
     - - Needs ``diagrams = True`` on the library.
       - A file with a diagram must be declared in ``parse_data``, and cannot
         ``!include`` another file of the project.
       - ``:alt:``, ``:height:``, ``:max-width:``, ``:html_format:`` and
         ``:latex_format:`` are not supported.
   * - :doc:`Architecture diagrams <entities/architecture>` (``..
       entity-diagram::``, ``.. entity-arch::``, ``.. needuml::`` and ``..
       needarch::`` of sphinx-needs)
     - ✅ ℹ️
     - - ``:save:`` is not supported, and ``imports()`` takes an id.
   * - :doc:`features/structure/if_builder` (``.. if-builder::`` of
       sphinx-simplepdf)
     - ✅ ℹ️
     - - An unknown builder name warns, and so does an empty block.
   * - .. _compatibility-rst-example:

       :doc:`features/code/rst_example` (``.. rst-example::`` and ``..
       myst-example::`` of sphinx-immaterial, ``.. rest-example::`` of sphinx-toolbox)
     - ✅ ℹ️
     - - ``:tab-width:``, and the other directives and roles of both extensions,
         are not supported.
   * - :ref:`Examples in both formats <markup-example>` (``..
       markup-example::``)
     - ✅ ℹ️
     - - A directive of rinx, which Sphinx does not know.
   * - .. _compatibility-simplepdf:

       ``.. ifinclude::``, ``.. pdfinclude::`` (sphinx-simplepdf)
     - ❌
     -
   * - .. _compatibility-needs-other:

       ``.. needreport::``, ``.. needextract::``, ``.. list2need::``,
       ``:need:`` and the other need roles (sphinx-needs)
     - ❌
     -
   * - .. _compatibility-autosummary:

       ``.. autosummary::`` (``sphinx.ext.autosummary``)
     - ❌
     - - Out of scope, as autodoc is: it would import user code.
   * - .. _compatibility-extlinks:

       Roles from ``extlinks`` (``sphinx.ext.extlinks``)
     - ❌
     - - Shown as written; the language server shows them as information.
   * - .. _compatibility-todo:

       ``.. todo::``, ``.. todolist::`` (``sphinx.ext.todo``)
     - ❌
     -
   * - .. _compatibility-graphviz:

       ``.. graphviz::``, ``.. graph::``, ``.. digraph::``
       (``sphinx.ext.graphviz``)
     - ❌
     -
   * - .. _compatibility-inheritance-diagram:

       ``.. inheritance-diagram::`` (``sphinx.ext.inheritance_diagram``)
     - ❌
     -
   * - .. _compatibility-ifconfig:

       ``.. ifconfig::`` (``sphinx.ext.ifconfig``)
     - ❌
     -
   * - .. _compatibility-sphinx-tabs:

       ``.. tabs::`` and its children (sphinx-tabs)
     - ❌
     -
   * - .. _compatibility-mermaid:

       ``.. mermaid::``, ``.. autoclasstree::`` (sphinxcontrib-mermaid)
     - ❌
     -
   * - .. _compatibility-bibtex:

       ``.. bibliography::``, ``:cite:`` and its forms (sphinxcontrib-bibtex)
     - ❌
     -

.. _compatibility-domains:

Domains
-------

Every domain
~~~~~~~~~~~~

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - :doc:`Objects left out of the index <features/domains/python>`
       (``:no-index:``, ``:no-index-entry:``)
     - ✅
     -
   * - ``:no-contents-entry:``
     - 🔶
     - - Has no effect, since rinx lists no objects in the contents of a page.
   * - .. _compatibility-no-typesetting:

       ``:no-typesetting:``
     - ❌
     - - Warns as ``directive.unsupported-option``; on a ``.. py:module::``,
         where Sphinx accepts it and does nothing, it does nothing.
   * - :doc:`Several signatures, and long ones <features/domains/python>`
     - ✅
     -
   * - An option an object does not take
     - ✅ ℹ️
     - - Warns, as Sphinx errors.
   * - The same label, term, equation, object or entity defined twice
     - ✅ ℹ️
     - - Every definition after the first of a page, and every page, gets a
         warning. Sphinx links to the definition it read last.
       - Each :ref:`namespace <namespaces>` may define a name, unless
         ``unprefixed_types`` lists its type. Entities are unique in the site.
       - A link to it is reported as ``link.ambiguous-target``, and an equation
         is not numbered.

Python (``py``)
~~~~~~~~~~~~~~~

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - :doc:`Functions <features/domains/python>` (``.. py:function::``,
       ``.. py:decorator::``, ``:py:func:``)
     - 🔶
     - - ``:canonical:``, ``:annotation:`` and the signature wrapping options
         (``:single-line-parameter-list:``, …) are not supported, on this
         and every Python object below.
   * - :doc:`Methods <features/domains/python>` (``.. py:method::``,
       ``.. py:classmethod::``, ``.. py:staticmethod::``,
       ``.. py:decoratormethod::``, ``:py:meth:``)
     - 🔶
     - - ``:final:`` is not supported.
   * - :doc:`Classes and exceptions <features/domains/python>`
       (``.. py:class::``, ``.. py:exception::``, ``:py:class:``,
       ``:py:exc:``)
     - 🔶
     - - ``:abstract:`` is not supported.
   * - :doc:`Attributes <features/domains/python>` (``.. py:attribute::``,
       ``:py:attr:``)
     - 🔶
     - - ``:canonical:`` is shown but creates no alias.
   * - :doc:`Variables and constants <features/domains/python>`
       (``.. py:data::``, ``:py:data:``, ``:py:const:``)
     - ✅
     -
   * - .. _compatibility-py-property:

       ``.. py:property::``
     - ❌
     -
   * - :doc:`Modules <features/domains/python_modules>` (``.. py:module::``,
       ``.. py:currentmodule::``, ``:module:``, ``:py:mod:``)
     - ✅
     -
   * - :ref:`Python module index <modindex>` (``py-modindex.html``)
     - ✅ ℹ️
     - - Opt-in with ``domain_indices = ["py-modindex"]`` on ``rinx_site``.
       - Submodules fold without JavaScript.
   * - .. _compatibility-py-roles:

       ``:py:obj:``, ``:py:deco:``, ``:py:type:`` roles
     - ❌
     -

C (``c``)
~~~~~~~~~

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - :doc:`Functions <features/domains/c>` (``.. c:function::``,
       ``:c:func:``)
     - 🔶
     - - ``:single-line-parameter-list:`` is not supported, on this and
         every C object below.
   * - :doc:`Macros <features/domains/c>` (``.. c:macro::``, ``:c:macro:``)
     - ✅
     -
   * - :doc:`Structures and variables <features/domains/c>`
       (``.. c:struct::``, ``.. c:union::``, ``.. c:member::``,
       ``.. c:var::``, ``:c:struct:``, ``:c:union:``, ``:c:member:``,
       ``:c:var:``, ``:c:data:``)
     - ✅
     -
   * - :doc:`Types <features/domains/c>` (``.. c:type::``, ``:c:type:``)
     - ✅
     -
   * - .. _compatibility-c-expr:

       ``:c:expr:``, ``:c:texpr:`` roles
     - ❌
     -
   * - .. _compatibility-c-enum:

       ``.. c:enum::`` / ``.. c:enumerator::``
     - ❌
     -
   * - :doc:`Namespaces <features/domains/c>` (``.. c:namespace::``,
       ``.. c:namespace-push::``, ``.. c:namespace-pop::``)
     - ✅ ℹ️
     - - A push inside an object ends with that object.
   * - Every C declaration
     - 🔶
     - - Some, such as those with several names or a macro around them, get a
         warning and a guessed name.

Standard (``std``)
~~~~~~~~~~~~~~~~~~

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - :doc:`features/domains/command_options` (``.. program::``,
       ``.. option::``, ``.. cmdoption::``, ``:option:``)
     - ✅
     -
   * - :doc:`features/links/glossary` (``.. glossary::``, ``:term:``)
     - ✅ ℹ️
     - - A directive between the terms is left out with a warning.
       - A link that fits several terms only in another case is reported, not
         linked.
   * - .. _compatibility-envvar:

       ``.. envvar::`` and ``:envvar:``
     - ❌
     -
   * - .. _compatibility-confval:

       ``.. confval::`` and ``:confval:``
     - ❌
     -
   * - .. _compatibility-describe:

       ``.. describe::`` / ``.. object::``
     - ❌
     -
   * - .. _compatibility-keyword:

       ``:keyword:`` role
     - ❌
     -
   * - .. _compatibility-token:

       ``:token:`` role
     - ❌
     -

Across domains
~~~~~~~~~~~~~~

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - :ref:`Default domain <default-domain>` for directives and roles without
       one
     - ✅
     -
   * - :doc:`Finding the target of a link <features/domains/code_references>`
     - ✅ ℹ️
     - - A name that fits several objects does not link. Sphinx links to the
         first.
       - A role links only to objects of its kind.
   * - :doc:`Text of a link <features/domains/code_references>`:
       ``title <target>``, ``!target``, ``~target``, ``.target``, ``target()``
     - ✅
     -
   * - Index entries for objects
     - ✅ ℹ️
     - - Simplified text, e.g. ``Greeter.greet (method)``.

Linking between sites (intersphinx)
-----------------------------------

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - Writing ``objects.inv``
     - ✅ ℹ️
     - - Labels without a title are listed too.
       - Anchors are rinx's own.
   * - Reading inventories (``intersphinx_mapping``)
     - ✅ ℹ️
     - - An inventory is a pinned build input, never fetched (see
         :ref:`intersphinx`).
       - Version 1 inventories are refused.
       - A target needs the inventory's name in front, unless the site lists its
         type (``unprefixed_types``, the opposite of
         ``intersphinx_disabled_reftypes``).
   * - :ref:`Namespaces <namespaces>` (``:ref:`extdocs:installation```)
     - ✅ ℹ️
     - Not in Sphinx, where a project has one set of names. A project with one
       namespace works the same.
   * - :doc:`Links into other sites <features/links/intersphinx/index>`
       (``:external:``, ``:external+name:``)
     - ✅
     -

Document structure
------------------

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - Nested sections
     - 🔶
     - - Sections are not nested in the document tree.
   * - :doc:`Transitions <features/text/headings>`
     - ✅ ℹ️
     - - One inside a list, a table or a quote is still shown.
   * - :doc:`features/text/comments`
     - ✅ ℹ️
     - - A mistyped directive is reported, not hidden as a comment.
   * - :doc:`features/text/substitutions`
     - 🔶
     - - ``raw`` and ``date`` are not supported.
       - A substitution that is also a link (``|name|_``) is shown as text.
   * - Footnotes and citations
     - ❌
     -
   * - :doc:`features/structure/jinja/index` (a ``source-read`` hook in
       ``conf.py``)
     - ✅ ℹ️
     - - Whitespace control, computed template names and undefined values
         are refused.
   * - :doc:`features/structure/rst_prolog/index` (``rst_prolog``,
       ``rst_epilog``)
     - ✅ ℹ️
     - - Files set per library, not strings in ``conf.py``.
   * - Site-wide general index (``genindex.html``)
     - ✅ ℹ️
     - - Own markup, not Sphinx's.
   * - :doc:`Search page <features/search>` (``search.html``)
     - ✅ ℹ️
     - - Opened from disk, a site finds names and titles only.
       - The class ``no-search``, which leaves out a part of a page, has no
         effect.
   * - Language of the site (``language``)
     - 🔶
     - - Set in ``rinx.toml``: the pages' ``lang`` and the search's word forms.
       - Labels such as "Note" stay English, and no translations
         (``locale_dirs``) are read.

.. _compatibility-myst:

MyST Markdown
-------------

A document whose name ends in ``.md`` is read as `MyST Markdown
<https://myst-parser.readthedocs.io/>`__, as MyST-Parser reads it for Sphinx. It
can stand beside ``.rst`` documents, in the same library and in the same toctree.
This is new. What is missing is reported, and shown on the page as you wrote it.
:ref:`features-markdown` shows how it is written.

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - :ref:`Headings, paragraphs, emphasis, lists, quotes, code, line breaks and
       transitions <markdown-text>`
     - ✅ ℹ️
     - - Every example of the `CommonMark specification
         <https://spec.commonmark.org/0.31.2/>`__ is read as it says.
       - A heading more than one level below the last is reported.
   * - :ref:`Tables <markdown-text>`
     - ✅ ℹ️
     - - A cell for which there is no column is reported.
   * - :ref:`Links to web and mail addresses <markdown-links>`
     - ✅ ℹ️
     - - A link to a script or a file of the reader's computer is reported.
   * - :ref:`Images <markdown-text>`
     - ✅ ℹ️
     - - The path is taken as written, and the title is shown.
   * - Raw HTML
     - ✅ ℹ️
     - - What it says to the search is ignored.
   * - :ref:`Comments <markdown-comments>` (``% text``) and block breaks (``+++``)
     - ✅
     -
   * - Full-text search, navigation, and links from other pages with ``:doc:``
     - ✅
     -
   * - :ref:`Directives <markdown-directives>` (a code fence with a name in braces, such as ``{note}``)
     - ✅ ℹ️
     - - Every directive of the tables above works, with the options and to the
         extent they say.
       - Options are lines ``:name: value``, or YAML between two lines ``---``.
         Their names may be in any case.
       - A ``#`` starts a comment there and is reported, since it is easily
         taken for a part of the value.
       - A flag with the value ``false`` or ``no`` is reported: it applies all
         the same.
       - Fields such as ``:param x:`` are no fields, as in Sphinx unless
         ``fieldlist`` is enabled. Directly below the fence, one is read as an
         option and reported; below a blank line, it is shown as text.
   * - :ref:`reStructuredText in a Markdown page <markdown-includes>` (``{eval-rst}``)
     - ✅ ℹ️
     - - A substitution defined in one can be used there and in later ones.
   * - :ref:`A figure made of Markdown <markdown-figures>` (``{figure-md}``)
     - ✅ ℹ️
     - - ``:name:`` is a name of the figure too. Sphinx passes over it.
       - Text behind the image is reported. Sphinx leaves it out.
       - It works in reStructuredText as well, as ``.. figure-md::`` with an
         ``.. image::`` in it.
   * - :ref:`Text from another file <markdown-includes>`
       (``{include}``), also of the other format
     - ✅ ℹ️
     - - ``:parser: rst`` reads the file as reStructuredText. MyST-Parser takes the
         option and reads Markdown all the same.
       - With ``:relative-images:`` or ``:relative-docs:``, the paths in an include
         within the file are right as well.
   * - Pages as :doc:`Jinja templates <features/structure/jinja/index>`, examples
       run as :doc:`tests <features/code/doctests>`, :doc:`diagrams
       <features/media/diagrams>`, :doc:`entities <entities/index>`
     - ✅
     - - ``rst_prolog`` and ``rst_epilog`` do not apply, as in Sphinx.
       - An example starting with ``>>>`` is only a test in ``{doctest}``, as in
         Sphinx.
   * - :ref:`Roles <markdown-directives>`, such as ``{ref}`name```
     - ✅ ℹ️
     - - Every role of the tables above works, to the extent they say.
       - A backslash in the text of a role is a character like any other.
       - The first line of a fence of backticks can hold no role, as it can hold
         no backtick. A fence of ``~~~`` can.
       - An unknown role is shown as you wrote it. Sphinx leaves its text out.
   * - ``{sub-ref}``
     - ❌
     - - Puts in the version, the date of today or the number of words of a page. Use
         ``{{ name }}`` of the extension ``substitution``.
   * - Comments that :doc:`suppress a diagnostic <features/problems/noqa>`
       (``% noqa: code``)
     - ✅
     - - An addition of rinx. An HTML comment suppresses nothing.
   * - :ref:`Front matter <front-matter>`
     - 🔶
     - - Its fields are what a field list at the head of a reStructuredText
         document is: ``orphan: true`` or ``no-search: true`` works.
       - An ``abstract`` and a ``dedication`` stay on the page, as their text.
       - Under ``myst`` are the settings of the page: see
         :ref:`parser-config`. Of a list with a wrong name, the others apply.
         Sphinx reports it and ignores the whole list.
       - The key ``html_meta`` is reported.
       - Front matter that is no valid YAML is shown as you wrote it. Sphinx
         leaves it out.
       - The YAML is read as YAML 1.2, with the values of YAML 1.1. A few things
         only Sphinx reads are reported: a quoted text, list or mapping that goes
         on at the start of a line (indent that line), ``[a]#comment``, and an
         emoji written as two ``\u`` escapes. A few things only YAML 1.2 allows
         are read, such as a tab between two values.
   * - :ref:`Targets <markdown-targets>` (``(name)=``)
     - ✅ ℹ️
     - - They label what follows them, as ``.. _name:`` does.
       - A heading in a quote or a list item starts no section, but can be linked
         to: from its own page by its id, from others by its slug.
   * - :ref:`Links to pages, headings, labels and files <markdown-links>` (``[](page.md#heading)``,
       ``[](#label)``, ``<project:…>``, ``<path:…>``)
     - ✅ ℹ️
     - - A heading is linked by its slug, where ``heading_anchors`` under
         ``[myst]`` in the :ref:`rinx_parser.toml <parser-config>` gives it one, or
         by its id on the page, which Sphinx reports.
       - A file must be declared in ``downloads``.
       - A name of several things leads to none of them. Sphinx takes the first
         and warns.
       - A page or name that is missing is reported, and the text stays.
       - The text of a heading in lower case (``[](<#my heading>)``) is no address
         for it, as it is with Sphinx. Use its slug or id.
   * - :ref:`Links into other sites <markdown-links>` (``<inv:key:domain:type#name>``, with ``*`` in any
       part)
     - ✅ ℹ️
     - - Matches with different addresses lead to none of them. Sphinx takes the
         first and warns.
       - The tooltip is that of every link into an inventory: “(in Python v3.14)”.
   * - Footnotes
     - ❌
     - - Not in reStructuredText either.
   * - Markdown in the language server and the VS Code extension
     - ✅ ℹ️
     - - The server checks the documents of a ``rinx_library``, and those of a Sphinx
         project with MyST-Parser.
         Any other Markdown file, such as a ``README.md``, is left to your editor.
       - Completion knows Markdown's spelling of everything it offers.

The optional syntax, which :ref:`markdown-extensions` shows. The names are those of
MyST-Parser's ``myst_enable_extensions``:

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Extension
     - Status
     - Notes
   * - ``alert``
     - ✅
     -
   * - ``amsmath``
     - ✅ ℹ️
     - - ``alignat``, ``flalign``, ``eqnarray`` and the matrices with a ``*`` are shown as
         LaTeX, with a warning, as in ``.. math::``.
       - The page shows a number, one for the whole environment.
   * - ``attrs_block``
     - ✅ ℹ️
     - - An attribute that changes nothing is reported, such as ``{foo=1}`` behind a
         link, or one above a formula or a directive in braces.
       - A wrong entry of ``emphasize-lines`` leaves out only itself.
       - Several definitions of one term in a list with the class ``glossary`` become
         one.
   * - ``attrs_inline``
     - ✅ ℹ️
     - - An attribute that changes nothing is reported, such as ``{foo=1}`` behind a
         link, or one above a formula or a directive in braces.
   * - ``attrs_image``
     - ✅ ℹ️
     - - As ``attrs_inline``, for images alone.
   * - ``colon_fence``
     - ✅ ℹ️
     - - Content between colons may start with ``---``, a line or a heading. Sphinx
         takes it for front matter and leaves it out.
   * - ``deflist``
     - ✅
     -
   * - ``dollarmath``
     - ✅ ℹ️
     - - A link to an equation shows the text it has. Sphinx shows the number.
   * - ``fieldlist``
     - ❌
     - - Refused with the reason, as is ``section_ref``.
   * - ``gfm_autolink``
     - ✅
     -
   * - ``html_admonition``
     - ✅ ℹ️
     - - Reads a ``<div>`` that has its ``</div>`` before the next blank line. Any other
         stays HTML, which Sphinx ends at the blank line.
   * - ``html_image``
     - ✅ ℹ️
     - - An ``<img>`` without ``src`` is reported and stays HTML.
   * - ``linkify``
     - ✅
     -
   * - ``replacements``
     - ✅
     -
   * - ``section_ref``
     - ❌
     -
   * - ``smartquotes``
     - ✅ ℹ️
     - - Leaves an address in an autolink as written.
   * - ``strikethrough``
     - ✅ ℹ️
     - - Gives no warning. Sphinx warns at each struck text that only HTML shows it,
         and puts the warning into the id of a heading.
   * - ``substitution``
     - ✅ ℹ️
     - - Expressions are evaluated with MiniJinja, which has most of the filters and
         tests of Jinja. ``tojson``, ``urlencode``, ``center``, ``wordwrap``, ``xmlattr`` and a few
         others are missing, and ``truncate`` takes its options by name.
       - ``*`` repeats a text but no list, and an expression has at most 1,000
         characters. ``strftime`` writes English names. Of ``env`` there are ``docname`` and
         ``metadata``, the latter for the page itself.
       - What cannot be put in place is shown as written. Sphinx leaves it out.
       - A directive that a substitution puts into a sentence ends the paragraph, as it
         does in a browser with Sphinx' page. Classes of ``attrs_block`` are set on each
         part of it. In a heading or in emphasis such a directive is refused.
       - The description of an image shows the text of a substitution in it. Sphinx
         leaves it out.
   * - ``tasklist``
     - ✅ ℹ️
     - - The text of a task's first paragraph names its box for screen readers
         (``aria-labelledby``). MyST-Parser leaves the box without a name.

The settings, which are ``myst_…`` in a ``conf.py`` and stand under ``[myst]`` in the
:ref:`rinx_parser.toml <parser-config>`:

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Setting
     - Status
     - Notes
   * - ``enable_extensions``
     - ✅ ℹ️
     - - Of a list with a wrong name in front matter, the others apply. Sphinx ignores
         the whole list.
   * - ``disable_syntax``
     - ✅ ℹ️
     - - A wrong name is reported. Sphinx says nothing.
   * - ``heading_anchors``, ``heading_anchors_html_ids``
     - ✅
     -
   * - ``heading_slug_func``
     - ✅ ℹ️
     - - Takes ``github``, ``gitlab`` or ``docutils``, and no Python function.
   * - ``all_links_external``, ``links_external_new_tab``
     - ✅
     -
   * - ``url_schemes``
     - ✅ ℹ️
     - - Takes no ``javascript``, ``vbscript``, ``data`` or ``file``, and a link that a
         template leads there is reported.
   * - ``fence_as_directive``
     - ✅ ℹ️
     - - An attribute above such a fence that has no effect is reported.
   * - ``number_code_blocks``
     - ✅ ℹ️
     - - A fence without a language counts as ``default``, also in a site that sets
         ``highlight_language``.
   * - ``title_to_header``
     - ✅
     -
   * - ``colon_fence_exact_match``, ``dmath_allow_labels``, ``dmath_allow_space``,
       ``dmath_allow_digits``, ``enable_checkboxes``, ``linkify_fuzzy_links``,
       ``strikethrough_single_tilde``
     - ✅
     -
   * - ``dmath_double_inline``
     - ✅ ℹ️
     - - The formula is a part of the paragraph. Sphinx writes a block into it, which
         HTML does not allow.
   * - ``substitutions``, ``sub_delimiters``
     - ✅ ℹ️
     - - Between the delimiters stands one expression, whatever they are.
   * - ``commonmark_only``, ``gfm_only``, ``ref_domains``, ``html_meta``,
       ``footnote_sort``, ``footnote_transition``, ``words_per_minute``,
       ``update_mathjax``, ``mathjax_classes``, ``suppress_warnings``,
       ``highlight_code_blocks``, ``inventories``
     - ❌
     - - Refused with the reason. :ref:`markdown-from-sphinx` says what to do instead.

Diagnostics
-----------

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - :doc:`Warnings <features/problems/unknown_directives>` with file, line,
       column and a code
     - ✅ ℹ️
     - - The codes are an addition of rinx.
   * - Positions for ``.. math::`` LaTeX errors
     - 🔶
     - - Point at the body's first line, not the offending character.
   * - Positions inside ``.. csv-table::`` cells
     - ✅ ℹ️
     - - The exact place, also in a quoted cell and in the file of ``:file:``.
   * - :doc:`features/problems/noqa` (``.. noqa:``)
     - ✅ ℹ️
     - - An addition of rinx.
   * - :doc:`Unknown directives <features/problems/unknown_directives>`
     - ✅ ℹ️
     - - A warning, and a box with the source on the page; Sphinx errors.
   * - :doc:`features/problems/ignored_roles/index` (``ignored_roles``)
     - ✅ ℹ️
     - - An addition of rinx.
   * - ``noqa.unused`` for a suppression that matched nothing
     - ❌
     -

Entities (rinx extension)
-------------------------

A project-declared construct vocabulary covering the ground of `sphinx-needs
<https://sphinx-needs.com/>`__; see :ref:`entities`.

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - :doc:`Entity types of your own <entities/schema>` (``.. req::``, …), with
       attributes, sections, relations, back-links, roles and ids
     - ✅
     -
   * - :ref:`Patterns for values and ids <entity-patterns>`
     - ✅ ℹ️
     - - No look-around and no backreferences.
   * - :ref:`Filters <entity-filters>`
     - ✅ ℹ️
     - - A language of rinx's own, close to Python's. Values cannot be compared
         by size.
   * - :doc:`Converting the settings of sphinx-needs <entities/sphinx_needs>`
       (``needs_*``, ``ubproject.toml``, ``schemas.json``)
     - ✅ ℹ️
     - - Constraints, variants, global options, computed links and conditional
         rules are reported, not converted.
   * - :doc:`Templates for entity types <entities/appearance>`
     - ✅
     -
   * - A JSON schema that checks the entity schema in an editor
     - ✅ ℹ️
     - - Checks the keys. Only the build checks what they refer to.
