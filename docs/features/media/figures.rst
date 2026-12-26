.. _figures:

Figures
=======

The ``figure`` directive shows a picture with a caption. The first paragraph is the
caption, and all that follows it is the legend.

.. markup-example::

   .. rst-example::

      .. figure:: ../data/apple.svg
         :alt: A red apple

         The *Braeburn*, picked in October

         It keeps until March if you

         - store it cool, and
         - keep the wasps out.

   .. myst-example::

      ```{figure} ../data/apple.svg
      :alt: A red apple

      The *Braeburn*, picked in October

      It keeps until March if you

      - store it cool, and
      - keep the wasps out.
      ```

Both are optional. For a legend without a caption, write an empty comment in
place of the caption, two dots or, in Markdown, a ``%``:

.. markup-example::

   .. rst-example::

      .. figure:: ../data/apple.svg
         :alt: A red apple
         :width: 60px

         ..

         A legend alone.

   .. myst-example::

      ```{figure} ../data/apple.svg
      :alt: A red apple
      :width: 60px

      %

      A legend alone.
      ```

Options
-------

A figure takes all the options of an :doc:`image <images>`, and two more. The
picture has to be declared in ``images`` as well.

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Option
     - Effect
   * - ``figwidth``
     - The width of the whole figure: a length, a percentage, or ``image`` for
       the width of the picture.
   * - ``figclass``
     - CSS classes for the whole figure. ``class`` is for the picture.
   * - ``align``
     - Moves the figure, with its caption.
   * - ``name``
     - A label, to link to the figure.

Width
-----

``width`` is the size of the picture. ``figwidth`` is the size of the figure
around it, in which the caption wraps:

.. markup-example::

   .. rst-example::

      .. figure:: ../data/apple.svg
         :alt: A red apple
         :width: 60px
         :figwidth: 200px

         An apple in a box of 200 pixels

      .. figure:: ../data/apple.svg
         :alt: A red apple
         :figwidth: image

         No wider than its apple

   .. myst-example::

      ```{figure} ../data/apple.svg
      :alt: A red apple
      :width: 60px
      :figwidth: 200px

      An apple in a box of 200 pixels
      ```

      ```{figure} ../data/apple.svg
      :alt: A red apple
      :figwidth: image

      No wider than its apple
      ```

Beside the text
---------------

.. markup-example::

   .. rst-example::

      .. figure:: ../data/apple.svg
         :alt: A red apple
         :align: right
         :figwidth: 160px
         :width: 80px

         From the oldest tree

      This apple grew on the oldest tree of the orchard, which stands
      by the gate and leans a little more every year. Nobody remembers
      who planted it, or what the variety is called. It is sour until
      October and best in December.

   .. myst-example::

      ```{figure} ../data/apple.svg
      :alt: A red apple
      :align: right
      :figwidth: 160px
      :width: 80px

      From the oldest tree
      ```

      This apple grew on the oldest tree of the orchard, which stands
      by the gate and leans a little more every year. Nobody remembers
      who planted it, or what the variety is called. It is sour until
      October and best in December.

An image in a figure
--------------------

In Markdown, the :ref:`figure-md <markdown-figures>` directive makes a figure of an
image written as ``![text](file)``. In reStructuredText, the content of the
``figure-md`` directive is an ``image`` directive and a paragraph, the caption.

Linking to a figure
-------------------

.. markup-example::

   .. rst-example::

      .. figure:: ../data/apple.svg
         :alt: A red apple
         :width: 60px
         :name: apple-figure

         An apple worth a link

      :ref:`apple-figure` is :numref:`apple-figure`.

   .. myst-example::

      ```{figure} ../data/apple.svg
      :alt: A red apple
      :width: 60px
      :name: apple-figure

      An apple worth a link
      ```

      {ref}`apple-figure` is {numref}`apple-figure`.

The number needs ``numfig`` in the site's :ref:`configuration <rules>`: see
:doc:`../links/numref`.

Differences from Sphinx
-----------------------

- Those of :doc:`images <images>`.
- ``figwidth`` with the value ``image`` leaves it to the browser to measure the picture
  (``width: fit-content``).
