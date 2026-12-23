.. _rst-example-page:

Source and Result
=================

``.. rst-example::`` shows a piece of reStructuredText twice: as it is written,
and as what it renders to. The content is written once, so the two always
agree.

.. rst-example::

   .. tip::

      Water the plants **before** noon.

A caption, a label and text in between
--------------------------------------

The argument is a caption for the source, ``:name:`` a label for the whole
example, and ``:output-prefix:`` puts text between the source and the result:

.. rst-example:: A list of *fruits*
   :name: example-fruits
   :output-prefix: This becomes:

   - Apples
   - Pears

     - Conference
     - Williams

``:output-prefix:`` without a value uses a default text:

.. rst-example::
   :output-prefix:

   Term
      Its definition.

:ref:`The list of fruits <example-fruits>` is linked to like anything else with
a label.

Shaping the source
------------------

``:emphasize-lines:``, ``:dedent:`` and ``:force:`` act on the source as they
do on a ``.. code-block::``, and ``:class:`` adds classes to the whole example:

.. rst-example::
   :emphasize-lines: 2
   :class: wide-example

   .. dropdown:: A closed box
      :color: success

      Its content.

sphinx-toolbox's name
---------------------

``.. rest-example::`` is the same directive under the name sphinx-toolbox gives
it:

.. rest-example::

   H\ :sub:`2`\ O is water.
