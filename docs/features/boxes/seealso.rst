.. _seealso:

See also
========

``.. seealso::`` points readers to related pages. It is an
:doc:`admonition <admonitions>` whose title is always "See also".

.. rst-example::

   .. seealso::

      :doc:`admonitions` for every other kind of box.

On one line, or as a list
-------------------------

Text after the ``::`` is the first line of the body, so a single pointer needs
only one line. Several read best as a list:

.. rst-example::

   .. seealso:: :pep:`8`, the style guide for Python code.

   .. seealso::

      * :ref:`version-changes`, for what is new in a release
      * Sphinx_, for its own description of the directive

   .. _Sphinx: https://www.sphinx-doc.org/en/master/usage/restructuredtext/directives.html#directive-seealso

Differences from Sphinx
-----------------------

- ``:collapsible:`` is not supported, and the class ``dropdown`` does not fold the
  box.
