.. _unknown-directives-example:

Markup that rinx cannot read
============================

Each problem is a warning with the file, the line, the column and a code:

.. code-block:: text

   trees.rst:12:1: directive.unknown: unknown directive type 'mermaid'

The page shows the source, so that nothing is lost. The results below show it in
reStructuredText. On a Markdown page, you see your Markdown.

Unknown directives
------------------

.. markup-example::

   .. rst-example::

      .. noqa: directive.unknown

      .. mermaid:: From tree to glass

         graph LR;
           Tree --> Basket --> Press --> Glass;

   .. myst-example::

      % noqa: directive.unknown

      ```{mermaid} From tree to glass
      graph LR;
        Tree --> Basket --> Press --> Glass;
      ```

The comment in the first line :doc:`silences the warning <noqa>`. The box stays.

Directives with a mistake
-------------------------

The box says what is wrong. Here, the figure lacks its picture:

.. markup-example::

   .. rst-example::

      .. noqa: directive.missing-argument

      .. figure::

         The biggest apple of all times.

   .. myst-example::

      % noqa: directive.missing-argument

      ```{figure}
      The biggest apple of all times.
      ```

Unknown roles
-------------

They stay in the sentence, just as you wrote them:

.. markup-example::

   .. rst-example::

      .. noqa: interpreted.unknown-role, interpreted.unsupported-role

      Press :kbd:`Enter`, then :fruit:`apples`.

   .. myst-example::

      % noqa: interpreted.unknown-role, interpreted.unsupported-role

      Press {kbd}`Enter`, then {fruit}`apples`.

Sphinx knows ``kbd`` and rinx does not, yet. The warning is
``interpreted.unsupported-role`` for such a role, and ``interpreted.unknown-role``
for one that nobody knows.

Warnings and errors
-------------------

A build with warnings succeeds. With ``strict_links = True``, a link that leads
nowhere makes it fail.

Differences from Sphinx
-----------------------

- An unknown directive is a warning. For Sphinx, it is an error, and the page
  does not show the content.
- All warnings have a code.
- The place of a warning is less exact in two cases. For a mistake in a formula,
  it is the first line of the formula, and for one in a cell of a ``csv-table``
  there is none.

See also
--------

- :ref:`diagnostics`, for all codes and what they mean.
- :ref:`compatibility`, for what is not supported.
