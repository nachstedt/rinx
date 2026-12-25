.. _contents-index:

Contents of a page
==================

``.. contents::`` lists the sections of the page it is on.

.. rst-example::

   .. contents::

A click on the title of a section leads back to the list, unless the title holds
a link.

Part of a page
--------------

``:local:`` lists only what is below the section that you write in. The list has
no title then, unless you give one:

.. rst-example::

   .. contents:: In this section
      :local:

First the blossom
~~~~~~~~~~~~~~~~~

White, with a little pink.

Then the bees
~~~~~~~~~~~~~

They do the work.

Then the fruit
~~~~~~~~~~~~~~

We take the credit.

Fewer levels
------------

``:depth:`` limits how deep the list goes:

.. rst-example::

   .. contents:: On this page
      :depth: 1

Other options
-------------

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Option
     - Effect
   * - ``:backlinks: entry``
     - The title of a section leads back to its entry in the list. This is the
       default.
   * - ``:backlinks: top``
     - It leads to the top of the list.
   * - ``:backlinks: none``
     - It leads nowhere.
   * - ``:class: wide``
     - A CSS class for the list.
   * - ``:name: overview``
     - A label for links with ``:ref:``.

Differences from Sphinx
-----------------------

- Titles above the list do not lead back to it.

See also
--------

- :doc:`toctree/index`, to list other pages.
- :doc:`sectnum`, to number the sections.
