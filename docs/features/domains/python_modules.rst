.. _python-modules:

Python modules
==============

The ``py:module`` directive starts the description of a module. What follows on the page
belongs to that module, without standing in the directive:

.. markup-example::

   .. rst-example::

      .. py:module:: orchard
         :synopsis: Everything between blossom and cider.
         :platform: Unix, Windows

      .. py:function:: press(fruit)

         Makes juice of *fruit*.

   .. myst-example::

      ```{py:module} orchard
      :synopsis: Everything between blossom and cider.
      :platform: Unix, Windows
      ```

      ```{py:function} press(fruit)
      Makes juice of *fruit*.
      ```

The full name of the function is ``orchard.press``. On this page, the short one
is enough:

.. markup-example::

   .. rst-example::

      Both :py:func:`press` and :py:func:`orchard.press` lead to the
      same function of :py:mod:`orchard`.

   .. myst-example::

      Both {py:func}`press` and {py:func}`orchard.press` lead to the
      same function of {py:mod}`orchard`.

The options ``synopsis``, ``platform`` and ``deprecated`` do not show here. They are in
the module index, and in the tooltip of a link to the module.

Pages about a module
--------------------

A guide may use a module that another page describes. The ``py:currentmodule`` directive
makes its short names work, and shows nothing. ``None`` ends that:

.. markup-example::

   .. rst-example::

      .. py:currentmodule:: orchard.cellar

      A :py:class:`Barrel` must not be moved.

      .. py:currentmodule:: None

   .. myst-example::

      ```{py:currentmodule} orchard.cellar
      ```

      A {py:class}`Barrel` must not be moved.

      ```{py:currentmodule} None
      ```

Objects from elsewhere
----------------------

An object with the ``module`` option belongs to that module instead of the current one:

.. markup-example::

   .. rst-example::

      .. py:class:: Barrel
         :module: orchard.cellar

         Described here, but it is :py:class:`orchard.cellar.Barrel`.

   .. myst-example::

      ```{py:class} Barrel
      :module: orchard.cellar

      Described here, but it is {py:class}`orchard.cellar.Barrel`.
      ```

The module index
----------------

The :ref:`module index <modindex>` lists all modules of the site with their
synopsis. Submodules fold into their package, and a deprecated module says so:

.. markup-example::

   .. rst-example::

      .. py:module:: orchard.cellar
         :synopsis: Where the cider waits.
         :deprecated:

   .. myst-example::

      ```{py:module} orchard.cellar
      :synopsis: Where the cider waits.
      :deprecated:
      ```

Link to the index with the ``ref`` role and the name ``modindex`` or ``py-modindex``.

**Bazel setup:** ask the ``rinx_site`` for the index:

.. code-block:: python

   rinx_site(
       name = "site",
       domain_indices = ["py-modindex"],
       deps = [":docs"],
   )

If all your modules start with the same name, they all stand under the same
letter. ``modindex_common_prefix`` in the :ref:`configuration of the site
<site-config>` ignores that name:

.. code-block:: toml

   modindex_common_prefix = ["tools."]

With this, the following module is under *L*:

.. markup-example::

   .. rst-example::

      .. py:module:: tools.ladder
         :synopsis: Goes up, and mostly down again.

   .. myst-example::

      ```{py:module} tools.ladder
      :synopsis: Goes up, and mostly down again.
      ```

Differences from Sphinx
-----------------------

- The module index is off unless you ask for it. Without it, a link to
  ``modindex`` is broken.
- The index folds without JavaScript.
- A synopsis over several lines is joined with spaces, also in the tooltip.
