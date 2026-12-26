.. _glossary-page:

Glossary
========

The ``glossary`` directive explains terms, and the ``term`` role links to the
explanation.

.. markup-example::

   .. rst-example::

      .. glossary::

         pomace
            What is left of the fruit in the press.

         must
            The juice of freshly pressed fruit. The rest is :term:`pomace`.

      Do not throw away the :term:`pomace`. Feed :term:`the rest <pomace>`
      to the pigs.

   .. myst-example::

      ```{glossary}
      pomace
         What is left of the fruit in the press.

      must
         The juice of freshly pressed fruit. The rest is {term}`pomace`.
      ```

      Do not throw away the {term}`pomace`. Feed {term}`the rest <pomace>`
      to the pigs.

A term can be linked to from every page of the site, and is listed in the
:doc:`general index <index_entries>`.

Several terms, one explanation
------------------------------

.. markup-example::

   .. rst-example::

      .. glossary::

         windfall
         fallen fruit
            Good for cider, if you are faster than the wasps.

   .. myst-example::

      ```{glossary}
      windfall
      fallen fruit
         Good for cider, if you are faster than the wasps.
      ```

Alphabetical order
------------------

The ``sorted`` option puts the terms in order:

.. markup-example::

   .. rst-example::

      .. glossary::
         :sorted:

         quince
            Hard, sour, and wonderful once cooked.

         medlar
            Eaten when it looks as if it were too late.

   .. myst-example::

      ```{glossary}
      :sorted:

      quince
         Hard, sour, and wonderful once cooked.

      medlar
         Eaten when it looks as if it were too late.
      ```

Terms and links
---------------

A term may contain markup. You link to it by its text alone. The first letter
decides where the index lists it, unless you write another key after a colon:

.. markup-example::

   .. rst-example::

      .. glossary::

         *Malus* tree
            An apple tree, for botanists.

         1st pressing : F
            The best juice. In the index, it stands under *F*.

      A :term:`malus tree` gives us the :term:`1st pressing`.

   .. myst-example::

      ```{glossary}
      *Malus* tree
         An apple tree, for botanists.

      1st pressing : F
         The best juice. In the index, it stands under *F*.
      ```

      A {term}`malus tree` gives us the {term}`1st pressing`.

As here, a link finds a term in another case. If two terms differ only in case,
such as ``Make`` and ``make``, write the one you mean exactly.

``std:glossary`` and ``std:term`` are other names for the two.

Differences from Sphinx
-----------------------

- In reStructuredText, a directive or a target between the terms is left out with a
  warning. Sphinx leaves it out silently. A comment is fine. In Markdown, every line
  that is not indented is a term, even a comment or a target.
- Text above the first term is shown.
- If only case tells two terms apart, and your link matches neither exactly, the
  build warns. Sphinx links to one of them.
