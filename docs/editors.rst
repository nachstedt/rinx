.. _editors:

Other editors
=============

The language server is the ``rinx`` binary itself, run as ``rinx lsp``. It speaks the Language Server Protocol over standard input and output, so any editor with a language client can use it. The :ref:`VS Code extension <vscode>` is one such client. This page configures three others: Neovim, Helix and Emacs.

Each configuration below is a file in the repository, under ``editors/``, and continuous integration runs every one in its editor against the server. Neovim and Emacs are checked for diagnostics, the quick fix writing a ``.. noqa:``, hover, go to definition, find references, rename, the outline, the workspace search, folding, coloured names, and completion of references, domain objects, directives and role names. Helix, which cannot be scripted, is checked for finding the server, showing its diagnostics and offering the quick fix. In all three, a Markdown page is checked for its diagnostics, and in Neovim and Emacs also for completion.

.. _editors-markdown:

Markdown
--------

The configurations are for reStructuredText and for :ref:`Markdown <features-markdown>`. In these editors the server reads Markdown in a Sphinx project whose ``conf.py`` declares ``myst_parser`` or ``myst_nb``. It says nothing about any other Markdown file, such as a README.

You may already use another server for Markdown, such as marksman. How the two get along depends on the editor, and is said with each below. In the pages of a Sphinx project the other server may report links as broken that are none, as it does not know MyST.

Installing the server
---------------------

Each configuration starts ``rinx`` from the ``PATH``. Install it with Cargo:

.. code-block:: console

   $ cargo install --git https://github.com/nachstedt/rinx rinx

In a Bazel workspace depending on rinx, ``bazel build @rinx//:rinx`` builds the version the workspace's documentation build uses. Put that binary on the ``PATH``, or name its path in place of ``rinx`` below.

Neovim
------

Neovim 0.11 or later, with no plugin. Put this in ``init.lua``, or in a file of its own under ``~/.config/nvim/plugin/``:

.. literalinclude:: ../editors/neovim/rinx.lua
   :language: lua

The server's root is the nearest directory above the file holding ``conf.py``, or else ``MODULE.bazel``, or else the Git repository. A reStructuredText file outside every one is checked on its own, with no project around it. For Markdown, only a ``conf.py`` starts the server.

Neovim runs several servers for one file, so another one for Markdown stays as you configured it, and works beside rinx.

On Linux, Neovim does not watch files for a language server unless asked, so renaming or deleting a file in another program goes unnoticed until the document is opened again. To have it watch, add ``capabilities = { workspace = { didChangeWatchedFiles = { dynamicRegistration = true } } }`` to the table above.

Helix
-----

Add this to ``~/.config/helix/languages.toml``, or to ``.helix/languages.toml`` in the project:

.. literalinclude:: ../editors/helix/languages.toml
   :language: toml

``hx --health rst`` then lists ``rinx`` among the configured language servers. The server's root is the nearest directory above the file holding ``conf.py`` or ``MODULE.bazel``, or else the workspace Helix opened.

Helix asks all servers listed for a language. The list above has rinx first and then the two that Helix has for Markdown by itself, of which it skips those you have not installed. With this in your own configuration, Helix starts rinx for every Markdown file, where it stays silent outside a Sphinx project. To avoid that, put the part for Markdown only into the project's ``.helix/languages.toml``.

Emacs
-----

Emacs 29 or later, through Eglot, which is built in. Put this in ``init.el``:

.. literalinclude:: ../editors/emacs/rinx-eglot.el
   :language: lisp
   :start-at: ;; Eglot

The last line matters only on Emacs 31.1. That release shows Flymake's diagnostics only in files listed in ``trusted-content``, Eglot's among them, so without it a file shows hover and completion but no diagnostics. Later releases exempt Eglot themselves.

Eglot runs one server for a file. In a Sphinx project that is rinx, for both formats. In any other Markdown file, Eglot keeps to the server it has for it, and starts it only if you ask. Markdown needs ``markdown-mode``, which is a package, or ``markdown-ts-mode`` of Emacs 31.

The server's root is the project Emacs finds for the file, usually its version-control repository. Within it, each document still belongs to the nearest ``conf.py`` (see :ref:`vscode-sphinx-projects`). lsp-mode works as well, as a client registered for ``rst-mode`` running ``rinx lsp``, but this configuration is not tested.

What every editor gets
----------------------

The server behaves the same in every editor. :ref:`vscode-diagnostics` describes what it does, and none of it depends on VS Code:

- Diagnostics as you type, with the build's codes and messages, linking to :ref:`diagnostics`. This includes the problems an ``.. include::`` brings in, and broken references once you pause.
- Completion of every role's targets — labels, documents, terms, numbers, equations, options, domain objects and entity ids, the names of other namespaces, and the targets of loaded inventories — of directive names, options and option values, of role names, of file paths and of the codes in a ``noqa`` comment. In Markdown also of links, substitutions, front matter and the languages of code.
- Hover, go to definition, find references and rename on references.
- A quick fix on every diagnostic a ``.. noqa:`` can silence, writing that comment above the block holding it.
- On a Sphinx project's documents and its ``conf.py``, the source action ``source.migrateToRinx``, writing the project's Bazel build as ``rinx init --from-sphinx`` does, for an editor that creates the files a workspace edit names.
- The document's outline: its sections, with the objects and entities written in them.
- A search of the workspace's sections, labels, terms, objects and entities (``workspace/symbol``).
- Folding of sections, directives, comments, literal blocks and tables, and the names the markup writes coloured by kind (semantic tokens). The Neovim snippet above links each kind's highlight group to a standard one; elsewhere, a theme colours ``directive``, ``option``, ``role``, ``reference`` and ``substitution`` tokens as it chooses.
- Reading a Sphinx project's ``conf.py``, and the extensions it declares (see :ref:`vscode-sphinx-projects`).
- Inventories that ``intersphinx_mapping`` names as files (see :ref:`vscode-intersphinx`).
- Watching the workspace for files created, changed or deleted by other programs, when the editor announces that it watches files for a server. In any other editor, the server looks again for the files that links and embedded images name when a document is opened.

What only VS Code has
---------------------

Some features need the editor to do something for the server, and only the VS Code extension does so far:

- The live preview.
- The panel drawing the project analysis. Any client can ask for its data, with ``rinx/analyseProject`` below.
- Downloading inventories. The server never touches the network, so in other editors an inventory named by an address is not loaded, and references into it are hints rather than warnings.
- Running ``conf.py``. The server needs to be told which interpreter to run it in, and only in a trusted workspace (see :ref:`vscode-running-conf`). Elsewhere, ``conf.py`` is only read.
- Reading a Bazel workspace's sites as the build does. The server never runs Bazel, so it needs to be handed each site's manifest (see :ref:`vscode-bazel-projects`). Elsewhere, a Bazel workspace is read as a folder, so neither what fails the build nor the quick fix adding a missing ``deps`` entry is shown.
- The status bar, which shows the scan's progress and the project. Other editors show the protocol's own progress reports, where they support them.

Protocol extensions
^^^^^^^^^^^^^^^^^^^

A client can offer what VS Code offers through these messages. Each one is opt-in, so a client that knows none of them gets a working server:

- ``rinx/analyseProject``, a request from the client, optionally naming a document, answered with what each project (or that document's) writes that rinx does not support: its declared extensions, and each unknown or unsupported directive, role and option with its count, the extension providing it, its row on :ref:`compatibility` and the first places it is written. ``rinx lsp --check`` prints the counts for a whole folder as ``analysis``.
- ``rinx/status``, a notification from the server, with the index's state (``indexing`` or ``ready``), the number of documents indexed, and the projects found. A client may ignore it.
- ``rinx/documentProject``, a request from the client naming a document, answered with the project holding it, in the form ``rinx/status`` names projects, or ``null``. VS Code asks it to know which Markdown files are pages.
- The ``fetchInventories`` initialization option. With it, the server sends ``rinx/fetchInventory`` requests naming an address, and the client answers with the downloaded inventory.
- The ``evaluateConf`` initialization option. With it, the server sends a ``rinx/confInterpreter`` request for each ``conf.py`` it could not read, and the client answers with an interpreter or none. The client sends a ``rinx/confInterpreterChanged`` notification when its answer would change.
- The ``bazelManifests`` initialization option. With it, the server sends a ``rinx/bazelManifests`` request for each workspace folder holding ``MODULE.bazel`` or a ``WORKSPACE`` file, and the client answers with the paths of the ``<site>.lsp_manifest.json`` files that ``bazel build --output_groups=lsp_manifest`` wrote, the workspace and execution roots, and optionally the preferred site — or none. The client sends a ``rinx/bazelManifestsChanged`` notification when its answer would change.
- The ``reopenCompletion`` initialization option. With it, choosing an option whose values complete — a choice, or a relation's ids — carries VS Code's ``editor.action.triggerSuggest`` command, so the client asks for the values at once. A client that runs no such command should leave it out.

The exact shapes are in ``crates/lsp/src/server/`` in the repository.
