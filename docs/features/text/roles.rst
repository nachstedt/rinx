.. _roles:

Roles
=====

A role gives a piece of text a meaning: ``:name:`text```. Most roles make
:doc:`links <../links/index>`. This page shows those that only change how the
text looks.

.. rst-example::

   Water is H\ :sub:`2`\ O, and :code:`press(2)` calls :program:`cider`.

.. list-table::
   :header-rows: 1
   :widths: 40 60

   * - Role
     - Effect
   * - ``:sub:``, ``:subscript:``
     - Text below the line.
   * - ``:sup:``, ``:superscript:``
     - Text above the line.
   * - ``:code:``
     - Inline code.
   * - ``:program:``
     - The name of a program.
   * - ``:title-reference:``, ``:title:``, ``:t:``
     - The title of a book or another work: see :doc:`default_role/index`.

A role starts and ends at the edge of a word. The backslash and space, as in
``H\ :sub:`2`\ O``, separate it from the letters around it and are not shown.

Roles of your own
-----------------

``.. role::`` defines a role for the rest of the page, based on one of the first
three:

.. rst-example::

   .. role:: chem(sub)

   .. role:: python(code)
      :language: python

   Glucose is C\ :chem:`6`\ H\ :chem:`12`\ O\ :chem:`6`.

   Call :python:`press(baskets=2, fruit="quince")`.

``:language:`` highlights the code. ``:class:`` gives the text CSS classes, and
without it the name of the role is its class. To have a role on every page, put
its definition in the library's :doc:`prolog
<../structure/rst_prolog/index>`.

``:code:`` differs from double backquotes in that a backslash escapes the next
character: ``:code:`a\*b``` shows :code:`a\*b`.

Differences from Sphinx
-----------------------

- A role of your own can be based on ``code``, ``sub`` or ``sup``, but on no
  other role, nor on none. It cannot replace a role that rinx has.
- Other roles that change the look of a text, such as ``:kbd:``,
  ``:guilabel:``, ``:file:`` and ``:strong:``, are not supported.
  :ref:`compatibility` lists them.
- Inline code is a plain ``<code class="code">``, without the classes and the
  ``<span>`` that docutils adds. It is highlighted by the same grammars as
  :doc:`code blocks <../code/code_blocks>`, and ``code-role.unknown-language``
  reports a language that has none.
- ``:language: none`` adds no ``highlight`` class.
- A non-ASCII letter in a ``:class:`` becomes a hyphen, not a similar ASCII
  letter.
- The sidebar and the page title show a role in a heading as plain text.

See also
--------

:doc:`../problems/ignored_roles/index`, for the roles of an extension that rinx
does not have.
