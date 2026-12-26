.. _registry-roles:

PEP, RFC, CVE and CWE
=====================

These roles link to public documents by their number, and list them in the
:doc:`general index <index_entries>`.

.. markup-example::

   .. rst-example::

      Style matters (:pep:`8`), teapots cannot brew coffee (:rfc:`2324`),
      and somebody checked :cve:`2024-3094` for :cwe:`506`.

   .. myst-example::

      Style matters ({pep}`8`), teapots cannot brew coffee ({rfc}`2324`),
      and somebody checked {cve}`2024-3094` for {cwe}`506`.

.. list-table::
   :header-rows: 1
   :widths: 15 55 30

   * - Role
     - Links to
     - Takes
   * - ``pep``
     - A Python Enhancement Proposal
     - ``8``
   * - ``rfc``
     - A Request for Comments of the IETF
     - ``2324``
   * - ``cve``
     - A known vulnerability of a program
     - ``2024-3094``
   * - ``cwe``
     - A kind of weakness in programs
     - ``787``

A ``#`` leads to a section. You can also choose another text:

.. markup-example::

   .. rst-example::

      See :pep:`8#naming-conventions`, :rfc:`2324#section-2.3.2` and
      :pep:`The Zen of Python <20>`.

   .. myst-example::

      See {pep}`8#naming-conventions`, {rfc}`2324#section-2.3.2` and
      {pep}`The Zen of Python <20>`.

Anything that is not a number, or for ``cve`` a year and a number, is shown as
written and reported. That includes ``CVE-2024-3094``, since the role adds the
``CVE``.

To link to a mirror, set ``pep_base_url`` or ``rfc_base_url`` in the
:ref:`configuration of the site <site-config>`.

Without index and bold
----------------------

docutils has two plainer roles. They take a number only, and make no entry in
the index:

.. markup-example::

   .. rst-example::

      :pep-reference:`8` and :rfc-reference:`2822#section-3`

   .. myst-example::

      {pep-reference}`8` and {rfc-reference}`2822#section-3`

Differences from Sphinx
-----------------------

- Only the digits 0 to 9 make a number. Sphinx also takes ``+8`` or ``8_0``.
- The ``cve`` role checks its target. Sphinx takes anything, and makes a broken link of
  ``CVE-2024-3094``.
- The addresses are set in ``rinx.toml``, not in ``docutils.conf``.
  ``pep_file_url_template`` is not supported.
- The anchors that the index links to are numbered in another order.
