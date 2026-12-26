.. _c-objects:

C objects
=========

The directives take a declaration as it is written in C:

.. markup-example::

   .. rst-example::

      .. c:function:: int count_apples(const char *tree, int max)

         Counts the apples on *tree*, and gives up at *max*.

      :c:func:`count_apples` returns 0 in winter.

   .. myst-example::

      ```{c:function} int count_apples(const char *tree, int max)
      Counts the apples on *tree*, and gives up at *max*.
      ```

      {c:func}`count_apples` returns 0 in winter.

If a library is all about C, make C its :ref:`default domain <default-domain>`,
and leave out the ``c:``.

Kinds of objects
----------------

.. list-table::
   :header-rows: 1
   :widths: 55 45

   * - Directive
     - Role
   * - ``c:function``
     - ``c:func``
   * - ``c:macro``
     - ``c:macro``
   * - ``c:struct``
     - ``c:struct``
   * - ``c:union``
     - ``c:union``
   * - ``c:member``, ``c:var``
     - ``c:member``, ``c:var`` or ``c:data``
   * - ``c:type``
     - ``c:type``

Macros
------

.. markup-example::

   .. rst-example::

      .. c:macro:: MAX_APPLES

         More do not fit into the basket.

      .. c:macro:: HEAVIER(a, b)

         The heavier one of two apples.

      Never carry more than :c:macro:`MAX_APPLES`.

   .. myst-example::

      ```{c:macro} MAX_APPLES
      More do not fit into the basket.
      ```

      ```{c:macro} HEAVIER(a, b)
      The heavier one of two apples.
      ```

      Never carry more than {c:macro}`MAX_APPLES`.

Structures
----------

What stands inside a structure belongs to it:

.. markup-example::

   .. rst-example::

      .. c:struct:: basket

         .. c:member:: int count

            How many are in it.

         .. c:member:: struct basket *next

            The one below it.

      Read :c:member:`basket.count` first.

   .. myst-example::

      ````{c:struct} basket
      ```{c:member} int count
      How many are in it.
      ```

      ```{c:member} struct basket *next
      The one below it.
      ```
      ````

      Read {c:member}`basket.count` first.

The ``c:union`` directive works in the same way. A member can also be described on its
own, as ``int basket.count``.

Types
-----

A type can be a name, a ``typedef``, or a pointer to a function:

.. markup-example::

   .. rst-example::

      .. c:type:: unsigned long weight_t

         A weight in grams.

      .. c:type:: int (*taste_fn)(const char *apple, void *state)

         Returns how good it was, from 0 to 10.

      A :c:type:`taste_fn` must not eat the last apple.

   .. myst-example::

      ```{c:type} unsigned long weight_t
      A weight in grams.
      ```

      ```{c:type} int (*taste_fn)(const char *apple, void *state)
      Returns how good it was, from 0 to 10.
      ```

      A {c:type}`taste_fn` must not eat the last apple.

Namespaces
----------

The ``c:namespace`` directive puts a name in front of all that follows, and ``NULL``
ends that:

.. markup-example::

   .. rst-example::

      .. c:namespace:: cellar

      .. c:macro:: DEPTH

         Its full name is ``cellar.DEPTH``.

      .. c:namespace:: NULL

      Mind the stairs: :c:macro:`cellar.DEPTH`.

   .. myst-example::

      ```{c:namespace} cellar
      ```

      ```{c:macro} DEPTH
      Its full name is `cellar.DEPTH`.
      ```

      ```{c:namespace} NULL
      ```

      Mind the stairs: {c:macro}`cellar.DEPTH`.

``c:namespace-push`` adds a name to the current one, and ``c:namespace-pop`` takes it
away again. Within a structure or a type, the namespace ``NULL`` gives its content
names of its own:

.. markup-example::

   .. rst-example::

      .. c:type:: taste_t

         .. c:namespace:: NULL

         .. c:macro:: TASTE_SOUR

            For cakes.

      :c:macro:`TASTE_SOUR` needs no ``taste_t`` in front.

   .. myst-example::

      ````{c:type} taste_t
      ```{c:namespace} NULL
      ```

      ```{c:macro} TASTE_SOUR
      For cakes.
      ```
      ````

      {c:macro}`TASTE_SOUR` needs no `taste_t` in front.

Options
-------

``no-index-entry`` leaves an object out of the general index. ``no-index`` also
lets no link lead to it, for a second description.

Differences from Sphinx
-----------------------

- The directives ``c:enum`` and ``c:enumerator`` are not supported, nor are the roles
  ``c:expr`` and ``c:texpr``.
- Some declarations are not understood: several names in one, the old K&R style,
  calculations in the size of an array, and macros around a declaration such as
  ``PyAPI_FUNC(int)``. A warning says so, and the name is a guess.
- ``no-index`` works. Sphinx refuses it here.
- ``single-line-parameter-list`` is not supported.
- A ``c:namespace-push`` inside an object ends with that object.

See also
--------

:doc:`code_references`, for shorter names and texts of your own.
