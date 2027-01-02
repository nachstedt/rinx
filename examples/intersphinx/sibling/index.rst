.. _sibling-index:

A sibling site
==============

This page belongs to a *second* site, ``//examples/intersphinx:sibling_site``,
built separately from rinx's documentation, ``//docs:site``. It links into that site through
the ``objects.inv`` every site writes — the other half of intersphinx:

* The documentation's home page: :ref:`rinx:home`. Labels need the inventory's
  name in front.
* Its page on these very links: :external:ref:`intersphinx-example`, which never
  searches this site.
* A Python class it documents: :py:class:`Basket`. The site's ``rinx.toml`` lists
  the domain ``py`` in ``unprefixed_types``, so it needs no prefix.
* A glossary term it defines: :term:`pomace`, whose type ``std:term`` is listed on
  its own.
* Any of those through ``:any:``, which searches the listed types: :any:`Basket`,
  and with the prefix every type: :any:`rinx:home`.
* A whole page, through ``:external:doc:`` — a bare ``:doc:`` never leaves
  this site, as in Sphinx — named as the inventory lists it, from the other
  site's source root: :external:doc:`docs/features/links/references`.

None of those targets is defined anywhere in this site. Its ``inventories``
name the documentation's inventory with a site-relative base URL, so the links
work wherever the two sites are deployed side by side.
