.. _references:

Links to pages and sections
===========================

The ``ref`` role links to a label, ``doc`` to a page, and ``any`` to whatever has
that name. Each shows the title of its target.

.. markup-example::

   .. rst-example::

      Read :ref:`doctests`, then :doc:`glossary`.

   .. myst-example::

      Read {ref}`doctests`, then {doc}`glossary`.

In Markdown, ``[](#doctests)`` and ``[](glossary.rst)`` do the same, see
:ref:`markdown-links`.

You can choose another text, as in every role that makes a link:

.. markup-example::

   .. rst-example::

      Read :ref:`how to test examples <doctests>`, then
      :doc:`the glossary <glossary>`.

   .. myst-example::

      Read {ref}`how to test examples <doctests>`, then
      {doc}`the glossary <glossary>`.

A target that does not exist is a warning, or an error if the site is built with
``strict_links = True``.

.. _ref-role:

Sections
--------

Put a label above the title of a section. In reStructuredText, leave blank lines
around it:

.. markup-example::
   :no-result:

   .. rst-example::

      .. _pruning-in-winter:

      In winter
      ---------

   .. myst-example::

      (pruning-in-winter)=
      ## In winter

The ``ref`` role with ``pruning-in-winter`` then links there from any page, and shows
*In winter*. Labels have to be unique in the whole site.

Figures, tables, code blocks and many other things take a label with their
``name`` option. A label can stand above anything else as well, even above a
paragraph. It has no title then, so give the link a text:

.. markup-example::

   .. rst-example::

      .. _oldest-tree:

      The oldest tree stands by the gate.

      Meet at :ref:`the oldest tree <oldest-tree>`.

   .. myst-example::

      (oldest-tree)=
      The oldest tree stands by the gate.

      Meet at {ref}`the oldest tree <oldest-tree>`.

This also works for a piece of a sentence that is marked as a target, in
:ref:`reStructuredText <hyperlinks>` or, with an extension, in
:ref:`Markdown <markdown-attributes>`, and for a label that stands for another label.

.. _doc-role:

Pages
-----

The ``doc`` role takes the path of a page without ``.rst`` or ``.md``, relative
to the page you write on. A path that starts with ``/`` is relative to the root of
the workspace:

.. markup-example::

   .. rst-example::

      :doc:`../media/math` or :doc:`/docs/features/media/math`

   .. myst-example::

      {doc}`../media/math` or {doc}`/docs/features/media/math`

.. _any-role:

Anything
--------

The ``any`` role looks for labels, pages, terms, command-line options, equations,
entities, and Python and C objects:

.. markup-example::

   .. rst-example::

      - A label: :any:`doctests`
      - A page: :any:`glossary`
      - A term: :any:`pomace`
      - An option: :any:`cider-press --strength`
      - A function: :any:`orchard.press`
      - An equation: :any:`baskets`

   .. myst-example::

      - A label: {any}`doctests`
      - A page: {any}`glossary`
      - A term: {any}`pomace`
      - An option: {any}`cider-press --strength`
      - A function: {any}`orchard.press`
      - An equation: {any}`baskets`

If the name fits several things, none is linked, and the warning
``link.ambiguous-any`` lists the roles to choose from. To write even less in
reStructuredText, make ``any`` the role for text in :doc:`single backquotes
<../text/default_role/index>`.

Text that only looks like a link
--------------------------------

With ``!`` in front of the target, ``doc``, ``any``, ``numref``, ``download`` and the
roles of Python and C show the text and link nowhere:

.. markup-example::

   .. rst-example::

      The page :doc:`!harvest-2031` is not written yet.

   .. myst-example::

      The page {doc}`!harvest-2031` is not written yet.

Differences from Sphinx
-----------------------

``ref``
   - ``!`` has no special meaning, nor has it in ``term``, ``option`` and ``eq``.
   - A label without a title shows its name if the link has no text. Sphinx
     warns.
   - A label that a page defines twice is linked to neither place. Sphinx links
     to the last.

``doc``
   - A path that starts with ``/`` is relative to the root of the workspace, not
     to the directory of the documentation.
   - The path may end in ``.rst`` or ``.md``.
   - A link to an unknown page is marked on the page. Sphinx shows plain text.

``any``
   - Sphinx links to the first thing of several with the same name.
   - Terms of a glossary and labels without a title are found. Sphinx 9 misses
     them.

See also
--------

- :doc:`numref`, to show the number of a figure.
- :doc:`intersphinx/index`, to use the same roles for other sites.
- :doc:`../domains/index`, for the roles of Python and C.
