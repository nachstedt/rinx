.. _entity-schema:

Declaring entity types
======================

The kinds of entity a project has are declared in a TOML file, usually called
``entities.toml``. A type needs no more than a name:

.. code-block:: toml

   [[entity_type]]
   name = "risk"

Now ``risk`` is a directive, with a text and an ``id`` option. What else it has
is up to you:

.. list-table::
   :header-rows: 1
   :widths: 20 50 30

   * - Declaration
     - What it is
     - In ``req``
   * - An **attribute**
     - A value: a word, a number, one of several choices, or a list. You can
       filter by it.
     - ``status``
   * - A **section**
     - A text with everything a page can hold: paragraphs, notes, code. You
       cannot filter by it.
     - ``verification-criteria``
   * - A **relation**
     - A connection to other entities. You can filter by it, in both
       directions.
     - ``links``
   * - A **role**
     - A way to link to entities from the text.
     - ``req``

**Bazel setup:** name the schema on every library that uses it, and on the
site:

.. code-block:: python

   rinx_library(
       name = "docs",
       srcs = glob(["*.rst", "*.md"]),
       entity_schema = "entities.toml",
   )

   rinx_site(
       name = "site",
       entity_schema = "entities.toml",
       deps = [":docs"],
   )

It has to be the same file; you get a warning if it is not. A library without
entities needs no schema. Every document of these libraries is read again when
the schema changes.

The type
--------

.. code-block:: toml

   [[entity_type]]
   name = "req"
   label = "Requirement"
   argument = { fields = ["title"] }
   id = { prefix = "REQ_" }

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Key
     - Effect
   * - ``name``
     - The name of the directive. Always needed.
   * - ``label``
     - What readers see. The name, unless you set it.
   * - ``argument``
     - What the argument of the directive means: the text behind its name.
   * - ``id``
     - How entities get their ids.
   * - ``template``
     - The template that draws the entity. See :doc:`appearance`.

The argument
~~~~~~~~~~~~

``fields`` names the attributes that the argument fills. Declare each of them as an
attribute as well. Without ``argument``, the directive takes none.

``{ fields = ["title"] }``
   The whole text is the title.

``{ fields = ["variety", "weight"], split = "comma" }``
   The text is split at its commas. You may write fewer parts than there are
   fields, but not more.

An attribute called ``title`` is the heading of the entity and the text of the
links to it. It is an ordinary attribute in every other way.

The id
~~~~~~

An id that you write is used as it is. For an entity without one, ``id`` in the
schema says what to do:

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Key
     - Effect
   * - ``from``
     - Build the id from these attributes, joined with ``_``. Characters that
       an id cannot hold become ``_``.
   * - ``prefix``
     - Put this in front of an id that is built or made up.
   * - ``required``
     - Do not make up ids: the ``id`` option is mandatory.
   * - ``pattern``
     - What every id should look like. One that does not gets a warning and is
       used all the same, so the links to it keep working.

.. code-block:: toml

   id = { required = true, pattern = "^REQ_[0-9]+$" }

Attributes
----------

.. code-block:: toml

   [[entity_type.attribute]]
   name = "status"
   label = "Status"
   type = "enum"
   values = ["open", "in_progress", "closed"]
   default = "open"

An attribute belongs to the ``[[entity_type]]`` above it. Its ``name`` is that
of the option.

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - ``type``
     - Values
   * - ``string``, ``text``
     - Any text.
   * - ``int``
     - A whole number.
   * - ``bool``
     - ``true`` or ``false``. The option without a value means ``true``.
   * - ``enum``
     - One of the ``values``.
   * - ``list<string>``
     - Several texts, separated by commas.
   * - ``list<enum>``
     - Several of the ``values``, separated by commas.

``name`` and ``type`` are always needed. The other keys are:

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Key
     - Effect
   * - ``label``
     - What readers see.
   * - ``values``
     - The choices. Only for ``enum`` and ``list<enum>``, which need it.
   * - ``default``
     - The value of an entity that sets none.
   * - ``required``
     - Every entity has to set a value. Cannot be combined with ``default``.
   * - ``pattern``
     - What a text, or each text of a list, has to look like.

A value that does not fit gets a warning and is left out.

.. _entity-patterns:

Patterns
~~~~~~~~

A ``pattern`` is a regular expression, here and in ``id``. It may match anywhere
in the value, so put it between ``^`` and ``$`` to describe the whole value:

.. code-block:: toml

   [[entity_type.attribute]]
   name = "ticket"
   type = "string"
   pattern = "^JIRA-[0-9]+$"

Patterns have the syntax of Rust's `regex
<https://docs.rs/regex/latest/regex/#syntax>`__ library, which has no
look-around and no backreferences.

Sections
--------

.. code-block:: toml

   [[entity_type.section]]
   name = "safety-comment"
   label = "Safety comment"
   multiple = true

With ``multiple``, an entity may have the section more than once. With
``required``, it must have it. The entity shows its sections in the order in
which the schema declares them. A section cannot have the name of a directive
that rinx already has, such as ``note``.

Relations
---------

.. code-block:: toml

   [[entity_type.relation]]
   name = "verifies"
   label = "Verifies"
   to = ["req"]
   required = true
   multiple = true
   incoming = "verified_by"
   incoming_label = "Verified by"

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Key
     - Effect
   * - ``name``, ``label``
     - The option, and what readers see.
   * - ``to``
     - The types it may lead to. Without it, any type.
   * - ``multiple``
     - More than one id may be given.
   * - ``required``
     - At least one id has to be given.
   * - ``incoming``, ``incoming_label``
     - The *back-link*: the name and the label of the connection as the other
       entity sees it. Without ``incoming``, the other entity shows nothing.

You declare a relation only on the type that writes it. The requirement gets its
``verified_by`` without a word about it in its own type.

Two relations may share a name, or a back-link. Only two things have to fit:

- Two relations with the same back-link on the same type need the same
  ``incoming_label``.
- A back-link cannot have the name of something that the type it appears on
  declares itself.

.. _entity-roles:

Roles
-----

The roles ``entity`` and ``ref`` reach every entity. Declare a role to say in the text
what kind of entity you mean, and to be warned when it is another kind:

.. code-block:: toml

   [[role]]
   name = "req"
   types = ["req"]

   [[role]]
   name = "need"
   types = ["req", "spec", "impl", "test"]

Without ``types``, the role accepts every entity.

Give a role, a type and a section a name of letters and digits, with single
``-``, ``_``, ``.``, ``+`` or ``:`` between them. In Markdown, a role's name
can only have ASCII letters and no ``.``. The build refuses a name that neither
reStructuredText nor Markdown can write.

Mistakes in the schema
----------------------

A schema with a mistake stops the build, which then lists all mistakes in the
file at once.

Your editor can help you before that. In VS Code, install *Even Better TOML*;
for other editors there is the `Taplo <https://taplo.tamasfe.dev/>`__ language
server. Begin the file with the address of the `JSON schema
<https://github.com/nachstedt/rinx/blob/main/schemas/entities.schema.json>`__
for it, and the editor completes the keys and marks those that do not exist:

.. code-block:: toml

   #:schema path/to/entities.schema.json

It checks names and types of the keys. Whether a relation leads to a type that
exists, for example, only the build can tell.

.. _example-schema:

The schema of these pages
-------------------------

The examples in this chapter use the following schema. The types ``req``,
``spec``, ``impl`` and ``test`` are those of sphinx-needs.

.. dropdown:: entities.toml

   .. literalinclude:: entities.toml
      :language: toml

See also
--------

- :doc:`sphinx_needs`, for turning the configuration of a sphinx-needs project
  into a schema.
- :ref:`rules`, for the attributes of ``rinx_library`` and ``rinx_site``.
