.. _images:

Images
======

The ``image`` directive shows a picture. In Markdown, ``![text](file)`` does too, if you
need no options: see :ref:`markdown-text`.

.. markup-example::

   .. rst-example::

      .. image:: ../data/apple.svg
         :alt: A red apple

   .. myst-example::

      ```{image} ../data/apple.svg
      :alt: A red apple
      ```

The path is relative to the page. One that starts with ``/`` is relative to the
root of the workspace. A web address works too, and is linked as it is.

**Bazel setup:** name the file in the library's ``images``. The build fails if
a page shows a file that is not declared:

.. code-block:: python

   rinx_library(
       name = "docs",
       srcs = glob(["*.md", "*.rst"]),
       images = glob(["img/*"]),
   )

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Option
     - Effect
   * - ``alt``
     - Describes the picture for those who cannot see it. Leave the value empty
       if the picture is mere decoration.
   * - ``width``
     - A length such as ``60px`` or ``5em``, or a percentage of the line.
   * - ``height``
     - A length.
   * - ``scale``
     - A percentage, which ``width`` and ``height`` are multiplied by.
   * - ``align``
     - ``left``, ``center`` or ``right``.
   * - ``target``
     - Makes the picture a link.
   * - ``name``
     - A label, to link to the picture.
   * - ``class``
     - CSS classes for the picture.
   * - ``loading``
     - ``link``, ``lazy`` or ``embed``: how the page gets the picture.

Size
----

.. markup-example::

   .. rst-example::

      .. image:: ../data/apple.svg
         :alt: A small apple
         :width: 40px

      .. image:: ../data/apple.svg
         :alt: Half of a big apple
         :width: 160px
         :scale: 50

   .. myst-example::

      ```{image} ../data/apple.svg
      :alt: A small apple
      :width: 40px
      ```

      ```{image} ../data/apple.svg
      :alt: Half of a big apple
      :width: 160px
      :scale: 50
      ```

Beside the text
---------------

With ``left`` or ``right``, the text flows around the picture until the next
heading. With ``center``, it goes on below:

.. markup-example::

   .. rst-example::

      .. image:: ../data/apple.svg
         :alt: An apple on the left
         :align: left
         :width: 80px

      This apple grew on the oldest tree of the orchard, which stands
      by the gate and leans a little more every year. Nobody remembers
      who planted it, or what the variety is called. It is sour until
      October and best in December.

      .. image:: ../data/apple.svg
         :alt: An apple in the middle
         :align: center
         :width: 80px

   .. myst-example::

      ```{image} ../data/apple.svg
      :alt: An apple on the left
      :align: left
      :width: 80px
      ```

      This apple grew on the oldest tree of the orchard, which stands
      by the gate and leans a little more every year. Nobody remembers
      who planted it, or what the variety is called. It is sour until
      October and best in December.

      ```{image} ../data/apple.svg
      :alt: An apple in the middle
      :align: center
      :width: 80px
      ```

A picture that is a link
------------------------

``target`` is a web address, or the name of a target on the page followed by
an underscore. In the other direction, ``name`` lets you link to the picture:

.. markup-example::

   .. rst-example::

      .. image:: ../data/apple.svg
         :alt: An apple that leads to its options
         :target: Options_
         :name: linked-apple
         :width: 60px

      Click :ref:`the apple <linked-apple>`.

   .. myst-example::

      ```{image} ../data/apple.svg
      :alt: An apple that leads to its options
      :target: Options_
      :name: linked-apple
      :width: 60px
      ```

      Click {ref}`the apple <linked-apple>`.

How the page gets the picture
-----------------------------

``link`` is the default: the page names the file, and the browser loads it.
With ``lazy``, the browser waits until the reader has nearly scrolled there. With
``embed``, the picture is part of the page, which needs no other file then:

.. markup-example::

   .. rst-example::

      .. image:: ../data/generated_apple.svg
         :alt: A generated apple, embedded
         :loading: embed
         :width: 60px

   .. myst-example::

      ```{image} ../data/generated_apple.svg
      :alt: A generated apple, embedded
      :loading: embed
      :width: 60px
      ```

This picture is written by another rule, a ``genrule``. Declare its target in
``images``, and write its path as if it lay in the source tree.

Differences from Sphinx
-----------------------

- ``scale`` needs a ``width`` or a ``height``. rinx does not look into the
  file for its size.
- ``loading`` with the value ``embed`` does not fetch a picture from the
  web. It links to it.
- ``logo.*``, to choose among several formats, is not supported.
- Pictures keep their path below ``_images/``. Sphinx puts them all into one
  directory.

See also
--------

- :doc:`figures`, for a picture with a caption.
- :doc:`../text/substitutions`, for a small picture in a line of text.
