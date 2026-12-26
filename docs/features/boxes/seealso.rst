.. _seealso:

See also
========

The ``seealso`` directive points readers to related pages. It is an
:doc:`admonition <admonitions>` whose title is always "See also".

.. markup-example::

   .. rst-example::

      .. seealso::

         :doc:`admonitions` for every other kind of box.

   .. myst-example::

      ```{seealso}
      {doc}`admonitions` for every other kind of box.
      ```

On one line, or as a list
-------------------------

Text after the name of the directive is the first line of the body, so a single
pointer needs only one line. In Markdown, that line cannot hold backquotes, so a
role goes on the next one. Several pointers read best as a list:

.. markup-example::

   .. rst-example::

      .. seealso:: :pep:`8`, the style guide for Python code.

      .. seealso::

         - :ref:`version-changes`, for what is new in a release
         - Sphinx_, for its own description of the directive

      .. _Sphinx: https://www.sphinx-doc.org/en/master/usage/restructuredtext/directives.html#directive-seealso

   .. myst-example::

      ```{seealso}
      {pep}`8`, the style guide for Python code.
      ```

      ```{seealso}
      - {ref}`version-changes`, for what is new in a release
      - [Sphinx], for its own description of the directive
      ```

      [Sphinx]: https://www.sphinx-doc.org/en/master/usage/restructuredtext/directives.html#directive-seealso

Differences from Sphinx
-----------------------

- The option ``collapsible`` is not supported, and the class ``dropdown`` does
  not fold the box.