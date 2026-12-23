.. _if-builder-example:

Text for one format
===================

``.. if-builder::`` keeps its content only if the site is built in the format that
it names. rinx only builds ``html``, so everything else is left out. This is
useful for pages that Sphinx turns into a PDF, too.

.. rst-example::

   .. if-builder:: html

      Click on the apple.

   .. if-builder:: latex

      Turn the page to see the apple.

The directive comes from the Sphinx extension `sphinx-simplepdf
<https://sphinx-simplepdf.readthedocs.io/en/latest/directives.html>`_.

What is left out
----------------

What is left out is not even read. It may use directives that rinx does not know,
and pages that do not exist:

.. rst-example::

   There is nothing below this line.

   .. if-builder:: simplepdf

      .. some-pdf-only-directive::

      .. toctree::

         a_page_that_does_not_exist

What is kept
------------

What is kept becomes a part of the page, as if the directive were not there. It
may contain sections and labels:

.. code-block:: rst

   .. if-builder:: html

      .. _on-the-web:

      On the web
      ----------

      This is a section like any other.

Blocks can also stand in each other.

Differences from Sphinx
-----------------------

- A name that no builder has, such as ``htlm``, is reported. The extension leaves
  the content out silently.
- An empty block is reported if it would be kept.
- The content has no ``<div>`` of its own around it.
- ``.. only::`` of Sphinx is not supported.
