.. _ignored-roles-index:

Roles of your own extensions
============================

A Sphinx project may use roles that only its extensions know. List them as
``ignored_roles``, and the page shows their text without a warning:

.. markup-example::

   .. rst-example::

      Fixed in :issue:`4321`, as :cite:p:`knuth1984` suggested.

   .. myst-example::

      Fixed in {issue}`4321`, as {cite:p}`knuth1984` suggested.

**Bazel setup:** the list is in the :ref:`parser configuration <parser-config>` of
the library:

.. literalinclude:: rinx_parser.toml
   :language: toml
   :caption: rinx_parser.toml

.. code-block:: python

   rinx_library(
       name = "docs",
       srcs = ["index.rst"],
       parse_config = "rinx_parser.toml",
   )

A role that rinx knows cannot be ignored.

See also
--------

- :doc:`../unknown_directives`, for roles that are not in the list.
- :doc:`../../text/roles`, to define a role.
