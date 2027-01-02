Paths into the other module
===========================

Links: :doc:`OTHER:/shared/page`, :doc:`named <OTHER:/shared/titled>`, :any:`OTHER:/shared/many/one`.

To itself: :doc:`OWN:/cross/markdown`.

.. image:: OTHER:/shared/a.svg

.. figure:: OTHER:/shared/a.svg

   A figure

.. image:: OTHER:/shared/embedded.svg
   :loading: embed

:download:`OTHER:/shared/rows.csv`

.. include:: OTHER:/shared/part.txt

.. include:: OWN:/cross/own.txt

.. literalinclude:: OTHER:/shared/listing.txt

.. csv-table::
   :file: OTHER:/shared/rows.csv

.. uml:: OTHER:/shared/drawn.puml

{% include "OTHER:/shared/template.txt" %}

.. toctree::

   markdown
   OTHER:/shared/page
   Renamed <OTHER:/shared/titled>

.. toctree::
   :glob:

   OTHER:/shared/many/*
