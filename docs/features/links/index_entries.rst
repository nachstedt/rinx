.. _index-entries:

Index entries
=============

Each site has a `general index <../../../genindex.html>`_, like the last pages
of a book. The ``index`` directive adds what follows it to the index, and shows nothing.

.. markup-example::

   .. rst-example::

      .. index:: grafting

      Two trees can be joined into one.

   .. myst-example::

      ```{index} grafting
      ```

      Two trees can be joined into one.

Names of functions, classes and options, and the terms of a :doc:`glossary
<glossary>` are in the index without your help.

Kinds of entries
----------------

.. list-table::
   :header-rows: 1
   :widths: 45 55

   * - You write
     - The index lists
   * - ``grafting, budding``
     - Two entries
   * - ``single: apple; storage``
     - *storage* under *apple*
   * - ``pair: apple; storage``
     - *storage* under *apple*, and *apple* under *storage*
   * - ``triple: apple; pear; quince``
     - Each of the three with the other two
   * - ``see: perry; cider``
     - *perry*, see *cider*
   * - ``seealso: juice; must``
     - *juice*, see also *must*
   * - ``! grafting``
     - The entry in bold, as the main one

In reStructuredText, one directive can hold several of these, one on each line. In
Markdown, a directive takes a single line, so write one directive for each:

.. rst-example::

   .. index::
      ! single: apple; storage
      pair: wasp; harvest
      see: perry; cider

   Store apples in a cool place.

In a sentence
-------------

The ``index`` role adds its text to the index and shows it. Any other kind of entry goes
into angle brackets:

.. markup-example::

   .. rst-example::

      Turn the :index:`press` slowly, and :index:`clean it
      <pair: press; cleaning>` afterwards.

   .. myst-example::

      Turn the {index}`press` slowly, and {index}`clean it
      <pair: press; cleaning>` afterwards.

Differences from Sphinx
-----------------------

- The ``index`` directive does not take the ``name`` option.
- An entry that lacks a part, such as a pair with only one word, is reported
  where it is written.
