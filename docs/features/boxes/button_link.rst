.. _button-link-index:

Buttons
=======

The ``button-link`` directive draws a link to a web address as a button. The argument is
the address and the content is the label. It comes from sphinx-design and needs
no setup.

.. markup-example::

   .. rst-example::

      .. button-link:: https://www.sphinx-doc.org/
         :color: primary

         Read the *Sphinx* documentation

   .. myst-example::

      ```{button-link} https://www.sphinx-doc.org/
      :color: primary

      Read the *Sphinx* documentation
      ```

The label is inline markup. Without one, the button shows its address:

.. markup-example::

   .. rst-example::

      .. button-link:: https://docutils.sourceforge.io/

   .. myst-example::

      ```{button-link} https://docutils.sourceforge.io/
      ```

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 24 76

   * - Option
     - Effect
   * - ``color``
     - One of eleven colours: ``primary``, ``secondary``, ``success``,
       ``info``, ``warning``, ``danger``, ``light``, ``muted``, ``dark``,
       ``white`` or ``black``.
   * - ``outline``
     - Draws the colour as a border instead of a fill.
   * - ``shadow``
     - Raises the button.
   * - ``align``
     - ``left``, ``center``, ``right`` or ``justify``.
   * - ``expand``
     - Fills the width available.
   * - ``tooltip``
     - Text shown when hovering.
   * - ``click-parent``
     - Makes the whole box around the button clickable.
   * - ``class``
     - Classes for your own stylesheet.

Colours
-------

.. markup-example::

   .. rst-example::

      .. button-link:: https://example.com/
         :color: success

         Filled

      .. button-link:: https://example.com/
         :color: success
         :outline:

         Outlined

      .. button-link:: https://example.com/
         :color: success
         :shadow:

         Raised

   .. myst-example::

      ```{button-link} https://example.com/
      :color: success

      Filled
      ```

      ```{button-link} https://example.com/
      :color: success
      :outline:

      Outlined
      ```

      ```{button-link} https://example.com/
      :color: success
      :shadow:

      Raised
      ```

All eleven:

.. grid:: 2 3 4 4
   :gutter: 2

   .. grid-item::

      .. button-link:: https://example.com/
         :color: primary
         :expand:

         primary

   .. grid-item::

      .. button-link:: https://example.com/
         :color: secondary
         :expand:

         secondary

   .. grid-item::

      .. button-link:: https://example.com/
         :color: success
         :expand:

         success

   .. grid-item::

      .. button-link:: https://example.com/
         :color: info
         :expand:

         info

   .. grid-item::

      .. button-link:: https://example.com/
         :color: warning
         :expand:

         warning

   .. grid-item::

      .. button-link:: https://example.com/
         :color: danger
         :expand:

         danger

   .. grid-item::

      .. button-link:: https://example.com/
         :color: light
         :expand:

         light

   .. grid-item::

      .. button-link:: https://example.com/
         :color: muted
         :expand:

         muted

   .. grid-item::

      .. button-link:: https://example.com/
         :color: dark
         :expand:

         dark

   .. grid-item::

      .. button-link:: https://example.com/
         :color: white
         :expand:

         white

   .. grid-item::

      .. button-link:: https://example.com/
         :color: black
         :expand:

         black

Place and width
---------------

.. markup-example::

   .. rst-example::

      .. button-link:: https://example.com/
         :color: info
         :align: center
         :tooltip: Opens the orchard's calendar

         Hover over me

      .. button-link:: https://example.com/
         :color: info
         :expand:

         As wide as the page

   .. myst-example::

      ```{button-link} https://example.com/
      :color: info
      :align: center
      :tooltip: Opens the orchard's calendar

      Hover over me
      ```

      ```{button-link} https://example.com/
      :color: info
      :expand:

      As wide as the page
      ```

A clickable box
---------------

With the option ``click-parent``, a click anywhere in the surrounding
:doc:`grid cell <grid>` follows the link:

.. markup-example::

   .. rst-example::

      .. grid:: 2
         :gutter: 3

         .. grid-item::
            :outline:
            :padding: 3

            **Pick your own.** Every weekend in September.

            .. button-link:: https://example.com/
               :color: primary
               :click-parent:

               Book a tree

         .. grid-item::
            :outline:
            :padding: 3

            **Cider evening.** No link here, so nothing happens.

   .. myst-example::

      `````{grid} 2
      :gutter: 3

      ````{grid-item}
      :outline:
      :padding: 3

      **Pick your own.** Every weekend in September.

      ```{button-link} https://example.com/
      :color: primary
      :click-parent:

      Book a tree
      ```
      ````

      ````{grid-item}
      :outline:
      :padding: 3

      **Cider evening.** No link here, so nothing happens.
      ````
      `````

What rinx reports
-----------------

The button is drawn in every case but the first:

.. list-table::
   :header-rows: 1
   :widths: 50 50

   * - Written
     - Reported as
   * - No address
     - ``directive.missing-argument``, with the source shown in its place
   * - A colour or an alignment that does not exist
     - ``button-link.invalid-color``, ``button-link.invalid-align``
   * - The option ``outline`` without a ``color``, which draws nothing
     - ``button-link.unusable-outline``
   * - A link in the label, such as a reference or an image with a ``target``,
       which is shown without its link
     - ``button-link.nested-reference``

:ref:`diagnostics` explains every code.

Differences from Sphinx
-----------------------

Compared with sphinx-design:

- The ``button-ref`` directive is not supported, and neither is its option
  ``ref-type``, which only has a meaning there.
- ``outline`` without ``color`` is reported.
- A link inside the label, such as a reference, is reported and shown without
  its link. It shows the title of what it refers to, as elsewhere.
- The link does not carry the classes ``reference external``.