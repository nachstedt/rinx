.. _substitutions:

Substitutions
=============

A substitution gives a name to something you use often. Write the name between
two bars, and define it anywhere on the page.

This page is about reStructuredText. Markdown has
:ref:`substitutions of its own <markdown-substitutions>`, which you have to turn on.

.. rst-example::

   |press| makes |litres| a day.

   .. |press| replace:: The **big** press
   .. |litres| replace:: 600 litres

To share definitions between pages, put them in the library's :doc:`prolog
<../structure/rst_prolog/index>`, or in a file that each page :doc:`includes
<../structure/includes>`.

What a name can stand for
-------------------------

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Directive
     - Stands for
   * - ``replace``
     - Text with inline markup, and other substitutions.
   * - ``unicode``
     - Characters, given by their numbers.
   * - ``image``
     - An image in the line of text.

Characters
----------

``unicode`` is for characters that are hard to type or to see. A number can be
written as ``0xA9``, ``U+A9`` or ``&#xA9;``, among others. Other text stays as
it is, the spaces between are dropped, and what follows ``..`` is a comment:

.. rst-example::

   |copy| Pippinfield. The press weighs 200 |nbsp| kg.

   .. |copy| unicode:: 0xA9 .. copyright sign
   .. |nbsp| unicode:: U+A0 .. a space where no line breaks
      :trim:

The option ``ltrim`` removes the space before the name, ``rtrim`` the one after it, and
``trim`` both.

Images
------

``image`` takes the options of the :doc:`image directive <../media/images>`, except
``name``. Its ``align`` is ``top``, ``middle`` or ``bottom``:

.. rst-example::

   Look for the |apple| on the bottle.

   .. |apple| image:: ../data/apple.svg
      :alt: apple
      :align: middle
      :width: 24px

Where names are not replaced
----------------------------

A name inside emphasis or inline code stays as it is written. So does one that
the page does not define, and the build warns about it.

Differences from Sphinx
-----------------------

- ``raw`` and ``date`` are not supported. A date would change the site with every
  build.
- ``|name|_``, a substitution that is also a link, is shown as text.
- Definitions can refer to each other 32 deep, and what they add to a page is
  limited to 16 MiB.
- A definition with a mistake is reported, as in docutils, but often still
  used: one with several paragraphs or a missing space, an unknown character
  number, or an image with a horizontal ``align``.
- A link target in a ``replace`` is reported and shown as text. docutils
  refuses the definition.
