.. _compatibility:

Compatibility status
====================

How rinx relates to `reStructuredText
<https://docutils.sourceforge.io/rst.html>`__, `Sphinx
<https://www.sphinx-doc.org/>`__ and the Sphinx extensions it supports,
construct by construct. :ref:`syntax` is the overview; this page is the full
list. Notes only name what is missing or behaves differently.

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
   * - Underline-only headings
     - ✅ ℹ️
     - - An underline shorter than four characters silently degrades to
         text; docutils reports it at info level.
       - A title directly below paragraph text is text, as in docutils, but
         reported.
   * - Overlined headings (``===`` above **and** below the text)
     - ✅ ℹ️
     - - An underline that differs from its overline is reported and still
         makes a heading; docutils drops the block with an error.
       - An overline with no underline, or two adornments with no title
         between them, are reported and stay text; docutils drops the block.
   * - Section titles inside nested content (block quotes, lists, tables,
       directive content)
     - ✅ ℹ️
     - - Reported, as docutils does, but kept as a heading that sets no level
         for the document; docutils drops it.
       - Allowed in Python and C object descriptions, as in Sphinx, and in
         ``.. include::`` and ``.. if-builder::`` content.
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
   * - Bold (``**text**``) and italic (``*text*``)
     - ✅
     -
   * - Inline literals (double-backquoted text)
     - ✅
     -
   * - ``:ref:`` role
     - ✅ ℹ️
     - - A label on a figure, table or code block without a caption shows
         the label; Sphinx warns.
   * - ``:term:`` role
     - ✅
     -
   * - ``:program:`` role
     - ✅
     -
   * - Domain-object role target modifiers: ``!target``, ``~target``,
       ``.target``, trailing ``target()``
     - ✅
     -
   * - Named and anonymous hyperlink references
     - ✅ ℹ️
     - - A named reference resolves within its own document, as in docutils:
         against its external targets, labels and section titles.
       - Embedded URIs may be relative (``<#anchor>``, ``<page.html>``) or
         aliases (``<name_>``), targets may be indirect (``.. _a: b_``), and
         the text of `` `text <uri>`_ `` names a target, all as in docutils.
       - A target's name ends at a colon followed by a blank or the end of
         the line, so ``.. _py:mod: url`` names ``py:mod``, as do the escaped
         ``.. _py\:mod: url`` and the backquoted ``.. _`py: mod`: url``. A
         ``.. _`` line that is no target is reported as ``target.malformed``
         and kept as a paragraph. The name and the destination may wrap onto
         indented lines. Blanks after the ``_`` are allowed, where
         docutils silently reads the line as a comment.
       - A name one document gives two meanings — two labels, a label and a
         ``:name:``, or two different URLs — is reported as
         ``target.duplicate-name`` at the later definition, as docutils'
         "Duplicate explicit target name". Neither definition is a target:
         ``name_`` and ``:ref:`` report ``link.ambiguous-target`` rather than
         link the last one, as Sphinx does for a duplicate label. Only the
         first definition writes its anchor ``id``.
       - A name starting with an underscore is written escaped or in
         backquotes (``.. _`_a`: url``): ``.. __a: url`` is malformed.
       - An anonymous target without a destination (``.. __:``, or ``__`` on
         a line of its own) leads to what follows it.
       - A target without a destination directly above another target leads
         where that one does (chaining). ``:ref:`` reaches an indirect target
         of a label or section, but none leading to a URL, as in Sphinx.
       - A document with more or fewer anonymous references than anonymous
         targets links as many as pair up, in order; docutils links none.
       - A label or section whose ``id`` would be a glossary term's, an
         equation's, an entity's or an index entry's gets a number after
         it, wherever it is written. Sphinx numbers a term written later
         instead.
   * - Inline internal targets (``_`text```)
     - ✅ ℹ️
     - - ``:ref:`` and ``:any:`` without a title show the target's name; Sphinx
         warns, as an inline target has no title.
   * - Smart typography (``"``, ``'``, ``---``, ``--``, ``...``)
     - 🔶
     - - The quotes are always English; there is no ``language`` setting.
       - ``smartquotes`` is set per library, in its ``rinx_parser.toml``.
         ``smartquotes_action`` and ``smartquotes_excludes`` are missing.
       - A link showing nothing but its URL shows it unchanged.
   * - Inline-markup recognition rules (start/end-string context)
     - ✅
     -
   * - Backslash escapes
     - ✅
     -
   * - ``:math:`` role
     - ✅ ℹ️
     - - Rendered to MathML at build time, not by MathJax in the browser.
       - Stretchy brackets need a locally installed math font.
   * - ``:eq:`` role
     - ✅
     -
   * - .. _compatibility-math-numref:

       ``:math:numref:`` role
     - ❌
     - ``:eq:`` does the same.
   * - ``:any:`` role
     - ✅ ℹ️
     - - A target naming several things is reported as
         ``link.ambiguous-any`` and not linked; Sphinx warns and links the
         first.
       - Glossary terms are found; Sphinx 9's ``:any:`` misses them.
       - A label above no heading is found, showing the label, as ``:ref:``
         does here; Sphinx's ``:any:`` does not find it.
       - Entities are found, since each is a label.
   * - ``:doc:`` role
     - ✅ ℹ️
     - - A leading ``/`` resolves from the Bazel workspace root, where every
         document's path starts, not from the directory holding the site's
         sources — as a toctree entry's does.
       - A target ending in ``.rst`` is found; Sphinx looks for a document
         named ``….rst`` and finds nothing.
       - An unknown document is drawn as a broken link and reported as
         ``link.broken-doc``; Sphinx shows the target as plain text.
   * - ``:download:`` role
     - ✅ ℹ️
     - - A file keeps its path from the Bazel workspace root under
         ``_downloads/``; Sphinx copies it to ``_downloads/<hash>/<name>``.
       - A leading ``/`` resolves from the Bazel workspace root, as
         ``:doc:``'s does.
       - A file not declared in the library's ``downloads`` fails the build
         as ``download.undeclared``; Sphinx warns and shows the text unlinked.
   * - ``:numref:`` role
     - ✅ ℹ️
     - - A title Sphinx could not apply, such as one with no ``%s`` or
         ``{number}``, is reported while parsing as
         ``numref.invalid-format``; Sphinx warns while resolving it, and
         crashes on an unbalanced brace.
       - An unknown label is drawn as a broken link and reported as
         ``link.broken-numref``; Sphinx shows the text.
       - A section numbered by ``.. sectnum::`` shows its number; Sphinx
         numbers only sections a ``:numbered:`` toctree reaches.
       - ``numfig_format`` accepts ``{number}``, which Sphinx cannot write
         in front of a caption, and refuses ``{name}`` when the site config
         loads.
       - ``:external:numref:`` is refused as ``numref.external``, since an
         ``objects.inv`` holds no numbers.
   * - ``:code:`` role
     - ✅ ℹ️
     - - Rendered as ``<code class="code">``, without docutils'
         ``docutils literal notranslate`` classes or the
         ``<span class="pre">`` around each word, as an inline literal is.
       - Highlighted by syntect's grammars rather than Pygments, as a code
         block is. A language no grammar highlights is reported as
         ``code-role.unknown-language``; Sphinx warns as
         ``misc.highlighting_failure``.
   * - ``:pep:`` role
     - ✅ ℹ️
     - - Only ASCII digits are a number: ``+8``, ``8_0`` and non-ASCII
         digits, which Python's ``int()`` accepts, are refused.
       - A target that is not a number is reported as ``pep.invalid-number``
         and shown as its source text; Sphinx reports an error and shows a
         ``problematic`` node.
       - The PEP index is ``rinx.toml``'s ``pep_base_url``, not a
         ``docutils.conf`` setting.
       - Its index anchor is numbered after the document's ``.. index::``
         anchors rather than in document order among them.
   * - docutils' ``:pep-reference:`` role
     - ✅ ℹ️
     - - Only ASCII digits are a number, as for ``:pep:``.
       - A target that is not a number from 0 to 9999 is reported as
         ``pep-reference.invalid-number`` and shown as its source text;
         docutils reports an error and shows a ``problematic`` node.
       - The PEP index is ``rinx.toml``'s ``pep_base_url``, and the page is
         always ``pep-%04d``: docutils' ``pep_file_url_template`` cannot be
         changed.
   * - ``:rfc:`` role
     - ✅ ℹ️
     - - Only ASCII digits are a number, as for ``:pep:``.
       - A target that is not a number is reported as ``rfc.invalid-number``
         and shown as its source text; Sphinx reports an error and shows a
         ``problematic`` node.
       - The RFC index is ``rinx.toml``'s ``rfc_base_url``, not a
         ``docutils.conf`` setting.
       - Its index anchor is numbered after the document's ``.. index::``
         anchors, as for ``:pep:``.
   * - ``:cve:`` role
     - ✅ ℹ️
     - - A target must be a year and a sequence number (``2024-3094``),
         optionally followed by ``#`` and an anchor; anything else is
         reported as ``cve.invalid-id`` and shown as its source text.
         Sphinx accepts any target, so a full ``CVE-2024-3094`` links
         ``id=CVE-CVE-2024-3094`` there without a warning; here it is
         refused with a hint to drop the prefix.
       - Its index anchor is numbered as for ``:pep:``.
   * - ``:cwe:`` role
     - ✅ ℹ️
     - - Only ASCII digits are a number, as for ``:pep:``; anything else is
         reported as ``cwe.invalid-number`` and shown as its source text.
       - Its index anchor is numbered as for ``:pep:``.
   * - docutils' ``:rfc-reference:`` role
     - ✅ ℹ️
     - - Only ASCII digits are a number, as for ``:pep:``.
       - A target that is not a number of at least 1 is reported as
         ``rfc-reference.invalid-number`` and shown as its source text;
         docutils reports an error and shows a ``problematic`` node.
       - The RFC index is ``rinx.toml``'s ``rfc_base_url``.
   * - ``:index:`` role
     - ✅ ℹ️
     - - Its index anchor is numbered after the document's ``.. index::``
         anchors, in document order among the registry roles' anchors, as
         for ``:pep:``.
       - An entry its type cannot split is reported as
         ``index-role.invalid-single``, ``index-role.invalid-pair``,
         ``index-role.invalid-triple``, ``index-role.invalid-see`` or
         ``index-role.invalid-seealso`` while parsing, and makes no entry;
         Sphinx warns only while building the index. The text is shown in
         both.
   * - ``:sub:``/``:subscript:`` and ``:sup:``/``:superscript:`` roles
     - ✅ ℹ️
     - - A section title holding one shows it as plain text in the
         navigation and the page title, as for emphasis; Sphinx keeps the
         markup in its toctree.
   * - Default role (single-backquoted text without a role), and a role
       written after the text (```text`:role:``)
     - ✅ ℹ️
     - - An unknown library ``default_role`` fails the build; Sphinx warns.
   * - ``:title-reference:``/``:title:``/``:t:`` role
     - ✅ ℹ️
     - - A section title holding one shows it as plain text in the
         navigation and the page title, as for emphasis.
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
   * - Bullet lists
     - ✅
     -
   * - Enumerated lists
     - ✅ ℹ️
     - - The prefix and suffix are rendered, so ``(a)`` and ``a.`` differ in
         the HTML; Sphinx drops them.
   * - Definition lists
     - 🔶
     - - Term classifiers (``term : classifier``) are not supported.
   * - Field lists
     - 🔶
     - - Only a document's leading field list, which may stand below comments
         and targets, is read, and only ``:orphan:`` is interpreted.
       - Field lists are shown as text, and so are a leading ``:abstract:`` and
         ``:dedication:``, which docutils makes topics of.
   * - Option lists
     - ✅
     -
   * - Literal blocks
     - ✅
     -
   * - Blocks nested in each other
     - ✅ ℹ️
     - - At most 32 deep, an ``.. include::`` counting as one level; deeper
         blocks are reported and shown as written.
   * - Block quotes and attributions
     - ✅ ℹ️
     - - An indented comment does not nest into a block quote.
   * - Line blocks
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
   * - Grid tables
     - ✅
     -
   * - Simple tables
     - ✅
     -
   * - ``.. table::``
     - ✅
     -
   * - ``.. list-table::``
     - ✅
     -
   * - ``.. csv-table::``
     - ✅ ℹ️
     - - ``:url:`` is not supported: the build never fetches.
       - ``:encoding:`` is UTF-8 only.
       - ``:delim:``, ``:quote:`` and ``:escape:`` must be ASCII.
       - ``:delim: tab`` also splits content written in the document; docutils
         expands its tabs to spaces first and makes one column of it.
       - A ``:file:`` must be declared in ``parse_data``.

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
     - - Missing or surplus arguments, and content for a directive that
         takes none, are reported and the directive is read anyway, where
         docutils discards it.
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
   * - ``.. toctree::``
     - 🔶
     - - ``:class:`` is not supported.
   * - ``.. code-block::``
     - ✅ ℹ️
     - - Session and traceback languages (``pycon``, ``console``, ``pytb``,
         …) render unhighlighted.
       - A few grammars (e.g. ``powershell``) fall back to plain text with
         ``code-block.highlight-failed``.
   * - ``.. code::``
     - ✅
     -
   * - ``.. highlight::``
     - ✅ ℹ️
     - - Applies to the rest of the document, not just the enclosing block.
   * - ``.. index::``
     - 🔶
     - - ``:name:`` is not supported.
   * - ``.. index::`` ``see``/``seealso`` entries
     - ✅
     -
   * - Admonitions (``.. note::``, ``.. warning::``, …,
       ``.. admonition::``)
     - 🔶
     - - ``:class:`` and ``:name:`` are not supported.
   * - ``.. seealso::``
     - 🔶
     - - ``:class:``, ``:name:`` and ``:collapsible:`` are not supported.
   * - ``.. versionadded::``, ``.. versionchanged::``,
       ``.. deprecated::``
     - ✅
     -
   * - .. _compatibility-versionremoved:

       ``.. versionremoved::``
     - ❌
     -
   * - ``.. image::``
     - ✅ ℹ️
     - - A ``:scale:`` without ``:width:`` or ``:height:`` is dropped with
         ``image.scale-no-dimensions``.
       - ``:loading: embed`` on an external URL links it instead.
       - The ``logo.*`` wildcard is not supported.
       - Images keep their source path under ``_images/`` instead of being
         flattened.
   * - ``.. figure::``
     - ✅ ℹ️
     - - As ``.. image::``.
       - ``:figwidth: image`` becomes CSS ``width: fit-content``.
   * - ``.. include::``
     - ✅ ℹ️
     - - ``:parser:`` is not supported.
       - ``:encoding:`` is UTF-8 only.
       - Options that select nothing are reported, as is ``:code:`` beside
         ``:literal:``.
       - ``:number-lines:`` must be positive; zero or a negative number is
         reported.
       - Includes nest at most 16 deep, and files included repeatedly add up to
         at most 16 MiB.
       - The file must be declared in ``parse_data``, and not in ``srcs``.
   * - ``.. literalinclude::``
     - ✅ ℹ️
     - - ``:pyobject:`` is refused; use ``:start-after:``/``:end-before:``.
       - ``:dedent:`` removes only whitespace, never text.
       - ``:lineno-match:`` is refused with a discontinuous ``:lines:``.
       - Of two options that contradict each other, one is reported and
         ignored, where Sphinx shows nothing.
       - The path a ``:caption:`` without a value shows is never read as
         markup.
       - ``:encoding:`` is UTF-8 only.
       - The file must be declared in ``parse_data``.
   * - ``sphinx.ext.doctest`` directives (``.. doctest::``,
       ``.. testcode::``, …)
     - ✅ ℹ️
     - - Executed by the opt-in ``rinx_doctest_tests`` target, not by the
         site build (see :ref:`rules`).
   * - Doctest blocks (``>>>`` without a directive)
     - ✅
     -
   * - ``.. contents::``
     - ✅ ℹ️
     - - Cannot backlink sections that come before it.
   * - ``.. sectnum::`` / ``.. section-numbering::``
     - ✅ ℹ️
     - - ``:depth: 0`` means unlimited.
       - ``:start: 0`` is refused.
       - An unset ``:suffix:`` is empty, not a non-breaking space.
       - ``:prefix:`` and ``:suffix:`` are trimmed of whitespace.
   * - ``.. math::``
     - 🔶
     - - Multi-line equations use ``aligned`` instead of ``split`` (same
         layout).
       - ``math_number_all`` and ``math_numfig`` are not supported: only
         labelled equations are numbered, per document.
       - Under ``:nowrap:``, environments such as ``align`` restart their
         count in every directive.
       - An equation whose ``id`` another equation of the page has (``a_b``
         and ``a b``), or whose label leaves nothing for one, is numbered
         ``equation-0``, ``equation-1``, …; Sphinx writes one ``id`` twice.
   * - .. _compatibility-autodoc:

       autodoc (``.. automodule::``, ``.. autofunction::``, …)
     - ❌
     - - Out of scope: it would import user code.
   * - .. _compatibility-topic:

       ``.. topic::``, ``.. sidebar::``, ``.. rubric::``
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
   * - ``.. role::``
     - 🔶
     - - Only a role derived from ``code`` (``.. role:: python(code)``), with
         ``:language:`` and ``:class:``, or from ``sub``, ``subscript``,
         ``sup`` or ``superscript`` (``.. role:: chem(sub)``), with
         ``:class:``. Any other base, or none, is reported as
         ``role.unsupported-base`` and the role is not defined.
       - A name rinx already gives a role (``:ref:``, ``:code:``, an entity
         role, …) is refused as ``role.builtin-name``; docutils lets a
         document replace it.
       - ``:class:`` names are normalized as docutils does, except that a
         non-ASCII letter is not reduced to its ASCII base first.
       - ``:language: none`` highlights nothing and adds no ``highlight``
         class; Sphinx adds ``highlight none``.
   * - ``.. default-role::``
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
     - - ``.. if-builder::`` covers the builder case.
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
   * - ``.. dropdown::`` (sphinx-design)
     - ✅ ℹ️
     - - The bundled octicons are newer than sphinx-design's: ``commit`` is
         unknown, 57 newer names are accepted.
       - ``sd_custom_directives`` and per-directive option defaults are not
         supported.
   * - ``.. grid::`` / ``.. grid-item::`` (sphinx-design)
     - ✅ ℹ️
     - - ``sd_custom_directives`` and per-directive option defaults are not
         supported.
       - Breakpoints use Bootstrap's widths; sphinx-design's stylesheet is
         not bundled.
   * - ``.. button-link::`` (sphinx-design)
     - ✅ ℹ️
     - - No ``reference external`` classes on the link.
       - ``:ref-type:`` is refused.
       - ``:outline:`` without ``:color:`` warns.
       - A reference inside the label renders as its text.
   * - .. _compatibility-sphinx-design:

       ``:octicon:`` role, material icons, ``.. button-ref::``,
       ``.. card::``, ``.. grid-item-card::``, ``.. tab-set::``
       (sphinx-design)
     - ❌
     -
   * - ``.. needtable::`` (sphinx-needs), as ``.. entity-table::``
     - ✅ ℹ️
     - - ``:style: datatables`` is refused.
       - ``:show_filters:``, ``:show_parts:``, ``:filter-func:``,
         ``:filter_warning:``, ``:cypher:``, ``:export_id:``,
         ``:max_items:``, ``:page_size:``, ``:sort_by:``, ``:style_row:``,
         ``:style_col:`` and ``:tags:``/``:status:``/``:types:`` are not
         supported.
       - Rows are ordered by id unless ``:sort:`` is given.
   * - ``.. needflow::`` (sphinx-needs), as ``.. entity-flow::``
     - ✅ ℹ️
     - - Without ``:relations:``, every declared relation is drawn, not just
         ``links``.
       - Edges to entities outside the filter are not drawn.
       - ``:direction:`` is ``TB`` or ``LR`` only.
       - ``:show_filters:``, ``:show_legend:``, ``:highlight:``,
         ``:border_color:``, ``:filter-func:``, ``:cypher:``,
         ``:filter_warning:``, ``:export_id:``, ``:max_items:``,
         ``:sort_by:``, ``:engine:``, ``:alt:``, ``:height:``, the
         ``:root_id:`` family and ``:tags:``/``:status:``/``:types:`` are
         refused.
       - Needs ``diagrams = True`` on the library.
   * - ``.. needsequence::`` (sphinx-needs), as ``.. entity-sequence::``
     - ✅ ℹ️
     - - ``:relations:`` is mandatory.
       - Several starts share one visited set: nothing is drawn twice.
       - Every lifeline is declared with its title.
       - An unknown start warns; the other starts are still drawn.
       - ``:show_filters:``, ``:show_legend:``, ``:show_link_names:``,
         ``:highlight:``, ``:filter-func:``, ``:sort_by:``, ``:export_id:``,
         ``:filter_warning:``, ``:height:``, ``:engine:`` and
         ``:tags:``/``:status:``/``:types:`` are refused.
       - Needs ``diagrams = True`` on the library.
   * - ``.. needpie::`` (sphinx-needs), as ``.. entity-pie::``
     - ✅ ℹ️
     - - ``:labels:`` of the wrong length warns; the wedges are still drawn.
       - ``:explode:``, ``:shadow:``, ``:style:``, ``:filter-func:``,
         ``:filter_warning:``, ``:cypher:`` and
         ``:tags:``/``:status:``/``:types:`` are refused.
   * - ``.. needbar::`` (sphinx-needs), as ``.. entity-bar::``
     - ✅ ℹ️
     - - A ragged row is padded with zeros and warns.
       - A label list of the wrong length keeps the data and warns.
       - A rotation that is not whole degrees is refused.
       - ``:style:`` and ``:status:``/``:tags:``/``:types:``/``:cypher:``
         are refused.
   * - .. _compatibility-needlist:

       ``.. needlist::`` (sphinx-needs)
     - ❌
     -
   * - ``.. needimport::`` (sphinx-needs)
     - ✅ ℹ️
     - - The file must be declared in ``parse_data``; a URL is refused.
       - ``needs_import_keys`` is the ``[import_keys]`` table of the entity
         schema; an undeclared key is refused.
       - ``:hide:``, ``:collapse:``, ``:layout:``, ``:style:``,
         ``:template:``, ``:pre_template:``, ``:post_template:``,
         ``:allow_type_coercion:`` and ``:parse_by_doctype:`` are refused.
       - Named sections cannot be imported.
       - Warnings from imported prose carry no position.
   * - ``.. needextend::`` (sphinx-needs), as ``.. entity-update::``
     - ✅ ℹ️
     - - Renders a box by default; set ``show_entity_updates`` to hide it.
       - The original value and every change stay traceable.
       - Conflicting updates warn.
       - ``id``, ``type``, ``type_name``, ``docname``, ``title`` and
         sections cannot be changed.
   * - ``.. needservice::`` (sphinx-needs)
     - ❌
     - - Refused: the build never queries external services. Import a
         ``needs.json`` with ``.. needimport::`` instead.
   * - Dynamic functions (``[[copy('id')]]``, sphinx-needs)
     - ❌
     -
   * - ``.. uml::`` / ``.. plantuml::`` (sphinxcontrib-plantuml)
     - ✅ ℹ️
     - - Needs ``diagrams = True`` on the library.
       - Laid out by the ELK engine bundled in PlantUML, never a Graphviz
         ``dot`` on the host, so layouts differ from a Sphinx build's.
       - Text is measured with the DejaVu fonts the build brings, never the
         host's, whatever font a diagram names, so a Linux host needs no fonts
         installed.
       - ``:scale:`` without ``:width:`` warns.
       - ``:save:``, ``:alt:``, ``:height:``, ``:max-width:``,
         ``:html_format:`` and ``:latex_format:`` are refused.
       - ``:config:`` names a preamble in ``rinx.toml``'s ``[uml_configs]``.
   * - ``.. needuml::`` / ``.. needarch::`` (sphinx-needs), as
       ``.. entity-diagram::`` / ``.. entity-arch::``
     - ✅ ℹ️
     - - As ``.. uml::``.
       - ``imports()`` takes an explicit id.
   * - ``.. if-builder::`` (sphinx-simplepdf)
     - ✅ ℹ️
     - - No ``<div class="docutils container">`` wrapper, so headings inside
         stay sections.
       - An unknown builder name warns.
       - An empty selected body warns.
   * - .. _compatibility-rst-example:

       ``.. rst-example::`` (sphinx-immaterial), also as
       ``.. rest-example::`` (sphinx-toolbox)
     - ✅ ℹ️
     - - Either name takes the options of both, except ``:tab-width:``.
       - ``.. myst-example::`` is not supported.
       - The other directives and roles of both extensions are not supported.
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
   * - ``:no-index:``, ``:no-index-entry:`` and ``:no-contents-entry:``
       (and ``:noindex:``, ``:noindexentry:``, ``:nocontentsentry:``)
     - 🔶
     - - ``:no-contents-entry:`` has no effect, since rinx lists no objects
         in a local table of contents.
   * - .. _compatibility-no-typesetting:

       ``:no-typesetting:``
     - ❌
     - - Warns as ``directive.unsupported-option``; on a ``.. py:module::``,
         where Sphinx accepts it and does nothing, it does nothing.
   * - Signatures wrapped with a trailing backslash
     - ✅
     -
   * - An option an object does not take
     - ✅ ℹ️
     - - Warns, as Sphinx errors.
   * - A label, term, equation, object or entity defined in two documents,
       or twice in one
     - ✅ ℹ️
     - - Defines nothing, and every document defining it is warned; Sphinx
         warns and links to the definition it read last, which depends on
         the order documents are read in.
       - Defined twice in one document, it is warned at each later
         definition, under the same code; only the first writes its anchor
         ``id``. Several signatures of one name in one directive are one
         description, as in Sphinx.
       - A reference to it is reported as ``link.ambiguous-target``, and a
         labelled equation is not numbered.

Python (``py``)
~~~~~~~~~~~~~~~

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - ``.. py:function::`` and ``:func:``
     - 🔶
     - - ``:canonical:``, ``:annotation:`` and the signature wrapping options
         (``:single-line-parameter-list:``, …) are not supported, on this
         and every Python object below.
   * - ``.. py:module::`` and ``:mod:``
     - ✅ ℹ️
     - - ``:synopsis:``, ``:platform:`` and ``:deprecated:`` are shown only
         in the Python Module Index and a ``:mod:`` link's tooltip, as in
         Sphinx; a synopsis wrapped over several lines is joined with a
         space, where Sphinx keeps the line break in the tooltip.
   * - Python Module Index (``py-modindex.html``)
     - ✅ ℹ️
     - - Opt-in with ``domain_indices = ["py-modindex"]`` on ``rinx_site``,
         where Sphinx writes it whenever a module is documented.
       - Submodules fold without JavaScript, behind a checkbox toggle.
       - ``:ref:`modindex``` and ``:ref:`py-modindex``` are broken links on
         a site without the index, where Sphinx links a page it never wrote.
   * - ``.. py:currentmodule::`` and the ``:module:`` option
     - ✅
     -
   * - ``.. py:data::`` and ``:data:``/``:const:``
     - ✅
     -
   * - ``.. py:method::`` and ``:meth:``
     - 🔶
     - - ``:final:`` is not supported.
   * - ``.. classmethod::`` / ``.. staticmethod::``
     - ✅
     -
   * - ``.. py:class::`` and ``:class:``
     - 🔶
     - - ``:abstract:`` is not supported.
   * - ``.. py:attribute::`` and ``:attr:``
     - 🔶
     - - ``:canonical:`` is shown but creates no alias.
   * - .. _compatibility-py-roles:

       ``:py:obj:``, ``:py:deco:``, ``:py:type:`` roles
     - ❌
     -
   * - ``.. py:exception::`` and ``:exc:``
     - 🔶
     - - ``:abstract:`` is not supported.
   * - ``:exc:``/``:class:`` resolving to either kind
     - 🔶
     - - ``:obj:`` is not supported.
   * - Qualification by nesting and by ``.. py:module::``
     - ✅
     -

C (``c``)
~~~~~~~~~

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - ``.. c:function::`` and ``:func:``
     - 🔶
     - - ``:single-line-parameter-list:`` is not supported, on this and
         every C object below.
       - ``:no-index:`` is accepted, which Sphinx's C domain refuses.
   * - ``.. c:macro::`` and ``:macro:``
     - ✅
     -
   * - ``.. c:struct::``, ``.. c:union::``, ``.. c:member::``,
       ``.. c:var::`` and their roles
     - ✅
     -
   * - ``:data:`` role
     - ✅
     -
   * - ``.. c:type::`` and ``:type:``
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
   * - ``.. c:namespace::``, ``.. c:namespace-push::``,
       ``.. c:namespace-pop::``
     - ✅ ℹ️
     - - An unmatched push inside a body ends with that body.
   * - Name extraction from C declarations
     - 🔶
     - - Multiple declarators, K&R definitions, expressions in array sizes
         and macro wrappers such as ``PyAPI_FUNC(...)`` fall back to a
         heuristic with a warning.

Standard (``std``)
~~~~~~~~~~~~~~~~~~

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - ``.. option::`` / ``.. cmdoption::`` and ``:option:``
     - ✅
     -
   * - ``.. program::``
     - ✅
     -
   * - ``.. glossary::`` and ``:term:``
     - ✅ ℹ️
     - - A directive or target between the entries is reported
         (``glossary.dropped-markup``), which Sphinx drops without a word, and
         text above the first term is shown.
       - A ``:term:`` that several terms match only in another case is reported
         as ``link.ambiguous-target`` and not linked; Sphinx links the last
         one it read.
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
   * - Several signatures per directive
     - ✅
     -
   * - Default domain for unprefixed directives and roles
     - ✅
     -
   * - Target resolution order
     - ✅ ℹ️
     - - The requested object type is checked in every search tier.
       - An ambiguous suffix match does not resolve; Sphinx links the first.
   * - Explicit ``title <target>`` in domain roles
     - ✅
     -
   * - Targets nested in tables, lists and directive bodies
     - ✅
     -
   * - General-index entries for domain objects
     - ✅ ℹ️
     - - Simplified entry text, e.g. ``Greeter.greet (method)``.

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
   * - ``:external:`` / ``:external+name:``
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
   * - Transitions
     - ✅ ℹ️
     - - Not validated against section boundaries.
   * - Comments
     - ✅ ℹ️
     - - ``.. image::logo.png`` and ``.. note  ::``, a directive rinx knows
         without the blank after its ``::`` or with too many before it, are
         read as that directive; docutils silently reads them as comments.
       - A name that differs from a directive's only in blanks or punctuation,
         as in ``.. code block:: python``, is reported as
         ``directive.unknown`` and shown rather than read as a comment.
   * - Substitutions
     - 🔶
     - - ``raw`` substitutions are not supported.
       - ``replace`` definitions refer to each other at most 32 deep, and the
         content put in place of references adds up to at most 16 MiB a
         document, where docutils limits the text of one definition.
       - ``date`` is refused: it would make the build depend on the clock.
       - A definition with only a blank out of place (``.. |a|replace:: x``) or
         with several paragraphs is reported as ``substitution.malformed``, as
         in docutils, but still defines the name.
       - An inline target in a ``replace`` definition is reported as
         ``substitution.malformed`` and shown as its text; docutils refuses
         the whole definition.
       - A ``unicode`` code naming no character and an image's horizontal
         ``:align:`` are reported, as in docutils, but the name is still
         defined.
       - A substitution reference that is also a hyperlink reference
         (``|name|_``, ``|name|__``) is shown as text.
   * - Footnotes and citations
     - ❌
     -
   * - Jinja-templated sources (a ``source-read`` hook in ``conf.py``)
     - ✅ ℹ️
     - - Opt-in with ``jinja = True``; ``jinja_context`` replaces
         ``html_context``.
       - Whitespace control, computed template names and undefined values
         are refused.
       - Template names resolve from the source root.
   * - ``rst_prolog`` and ``rst_epilog``
     - ✅ ℹ️
     - - Files set per library (``rst_prolog``/``rst_epilog`` attributes),
         not strings in ``conf.py``.
       - A mistake in one is reported at its line in that file.
       - The language server reads them from ``conf.py`` when they are
         literal strings.
   * - Site-wide general index (``genindex.html``)
     - ✅ ℹ️
     - - Own markup, not Sphinx's.

Diagnostics
-----------

.. list-table::
   :header-rows: 1
   :widths: 40 8 52

   * - Feature
     - Status
     - Notes
   * - ``path:line:column`` on every warning
     - ✅
     -
   * - Positions for ``.. math::`` LaTeX errors
     - 🔶
     - - Point at the body's first line, not the offending character.
   * - Positions inside ``.. csv-table::`` cells
     - 🔶
     - - Reported without a position.
   * - Stable diagnostic codes
     - ✅ ℹ️
     - - rinx extension.
   * - ``.. noqa:`` suppression comments
     - ✅ ℹ️
     - - rinx extension; ``noqa.unknown-code`` reports a mistyped code.
   * - Unknown directives
     - ✅ ℹ️
     - - A warning and a visible error block quoting the source; Sphinx
         errors.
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
   * - User-declared entity types (``.. req::``, …)
     - ✅
     -
   * - Typed attributes
     - ✅
     -
   * - Named prose sections
     - ✅
     -
   * - Typed relations and derived back-links
     - ✅
     -
   * - Entity roles
     - ✅
     -
   * - Explicit, derived and generated ids
     - ✅
     -
   * - Value patterns (sphinx-needs' ``schemas.json`` ``pattern``)
     - ✅ ℹ️
     - - Rust ``regex`` dialect: no lookaround or backreferences.
       - Conditional and network rules are not converted.
   * - sphinx-needs configuration (``needs_*``, ``ubproject.toml``,
       ``schemas.json``) as an entity schema
     - ✅ ℹ️
     - - Converted by ``rinx needs_schema`` for the build, and read by the
         language server from ``conf.py`` and its ``needs_from_toml``.
       - Need types, fields, links, statuses, ``needs_id_required``,
         ``needs_import_keys`` and type-scoped ``schemas.json`` rules carry
         over; constraints, variants, global options, computed links and
         conditional or network rules are reported, not converted.
       - Every field and link is declared on every type, as sphinx-needs
         scopes none.
   * - Filter strings
     - ✅ ℹ️
     - - Arithmetic, ordering comparisons, attribute access, calls other
         than ``startswith``/``endswith`` and ``filter_func`` are refused.
   * - JSON Schema for the entity schema file
     - ✅ ℹ️
     - - Checks structure only; the build checks references.
   * - Per-type presentation templates
     - ✅
     -
