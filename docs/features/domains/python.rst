.. _python-objects:

Python objects
==============

A directive describes a function, a class or another object. A role links to it.

.. markup-example::

   .. rst-example::

      .. py:function:: pick(tree, *, gently=True)

         Takes the ripe fruit from *tree*.

      In October, call :py:func:`pick` every day.

   .. myst-example::

      ```{py:function} pick(tree, *, gently=True)
      Takes the ripe fruit from *tree*.
      ```

      In October, call {py:func}`pick` every day.

rinx does not read your code. You write the descriptions yourself.

The ``py:`` may be left out, as in ``function`` and ``func``, unless the
library has another :ref:`default domain <default-domain>`.

Kinds of objects
----------------

.. list-table::
   :header-rows: 1
   :widths: 55 45

   * - Directive
     - Role
   * - | ``py:function``
       | ``py:decorator``
     - ``py:func``
   * - ``py:class``
     - ``py:class``
   * - ``py:exception``
     - ``py:exc``
   * - | ``py:method``
       | ``py:classmethod``
       | ``py:staticmethod``
       | ``py:decoratormethod``
     - ``py:meth``
   * - ``py:attribute``
     - ``py:attr``
   * - ``py:data``, for variables and constants
     - ``py:data`` or ``py:const``
   * - ``py:module``, see :doc:`python_modules`
     - ``py:mod``

Classes
-------

What stands inside a class belongs to it. Write its name without the class there,
and with the class in links from outside:

.. markup-example::

   .. rst-example::

      .. py:class:: Basket(size)

         Holds fruit. Not for rain water.

         .. py:attribute:: load
            :type: int
            :value: 0

            In kilograms.

         .. py:method:: add(fruit)

            Puts *fruit* on top.

         .. py:method:: borrow()
            :classmethod:

            Takes one from the neighbour.

      Fill it with :py:meth:`Basket.add`, and watch :py:attr:`Basket.load`.

   .. myst-example::

      ````{py:class} Basket(size)
      Holds fruit. Not for rain water.

      ```{py:attribute} load
      :type: int
      :value: 0

      In kilograms.
      ```

      ```{py:method} add(fruit)
      Puts *fruit* on top.
      ```

      ```{py:method} borrow()
      :classmethod:

      Takes one from the neighbour.
      ```
      ````

      Fill it with {py:meth}`Basket.add`, and watch {py:attr}`Basket.load`.

Outside the class, a ``py:method`` directive can also describe ``Basket.add(fruit)``.

Exceptions
----------

They work like classes. The roles ``py:exc`` and ``py:class`` each find both:

.. markup-example::

   .. rst-example::

      .. py:exception:: WaspError(OrchardError)
         :final:

         Raised if somebody else was at the fruit first.

      Catch :py:exc:`WaspError`, but not the wasp.

   .. myst-example::

      ```{py:exception} WaspError(OrchardError)
      :final:

      Raised if somebody else was at the fruit first.
      ```

      Catch {py:exc}`WaspError`, but not the wasp.

Decorators
----------

.. markup-example::

   .. rst-example::

      .. py:decorator:: washed

         Washes the fruit before the function gets it.

      :py:func:`washed` is a function like any other.

   .. myst-example::

      ```{py:decorator} washed
      Washes the fruit before the function gets it.
      ```

      {py:func}`washed` is a function like any other.

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 35 65

   * - Option
     - Effect
   * - ``type``, ``value``
     - Of an attribute or a variable, shown below its name.
   * - ``async``
     - Marks a function or a method as a coroutine.
   * - ``classmethod``, ``staticmethod``, ``abstractmethod``
     - What kind of method it is.
   * - ``final``
     - Marks a class or an exception that has no subclasses.
   * - ``canonical``
     - Where an attribute really comes from. This is shown, and no more.
   * - ``module``
     - The module it belongs to, if not the current one.
   * - ``no-index-entry``
     - Leaves it out of the general index.
   * - ``no-index``
     - Leaves it out of the index, and lets no link lead to it.

Several objects at once
-----------------------

In reStructuredText, objects that share a description stand below each other, and a
long line goes on behind a backslash. In Markdown, a directive describes one object,
in one line. Write a directive for each. If they have the same name, all but one need
the ``no-index`` option, which the next section shows.

.. rst-example::

   .. py:data:: BRAMLEY
                BOSKOOP
      :type: str

      The two best apples for a cake.

   .. py:function:: bake(apples, *, flour=200, sugar=100, \
                         butter=100)

      Bakes a cake of :py:data:`BRAMLEY` or :py:data:`BOSKOOP`.

A second description
--------------------

If two places describe the same object, links would not know where to go. Give one
of them the ``no-index`` option:

.. markup-example::

   .. rst-example::

      .. py:function:: pick(tree)
         :no-index:

         In short: takes fruit from a tree. See :py:func:`pick`.

   .. myst-example::

      ```{py:function} pick(tree)
      :no-index:

      In short: takes fruit from a tree. See {py:func}`pick`.
      ```

Differences from Sphinx
-----------------------

- The ``py:property`` directive is not supported.
- There is no autodoc, since rinx does not run your code.
- ``canonical`` is not supported for anything but attributes, and makes no
  second name for links.
- ``final`` is missing for methods, and ``abstract`` for classes.
- ``annotation``, ``no-typesetting``, ``single-line-parameter-list`` and other
  options for wrapping are not supported.
- ``no-contents-entry`` has no effect, since rinx lists no objects in the
  contents of a page.
- The roles ``py:obj``, ``py:deco`` and ``py:type`` are not supported.
- An option that an object does not take is a warning, not an error.
- An object that is described twice is linked to neither place. Sphinx links to
  the one it read last.

See also
--------

- :doc:`code_references`, for shorter names and texts of your own.
- :doc:`../code/doctests`, to test the examples in a description.
