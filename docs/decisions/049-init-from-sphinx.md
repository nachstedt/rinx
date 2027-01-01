# 49. `rinx init --from-sphinx` writes what the documents use

## Status

Accepted.

## Context

ADR-038 §7 makes legacy mode a way in: *Analyse project* (roadmap #36) says
what a Sphinx project writes that rinx lacks, and roadmap #37 writes its
Bazel build in one step. Two hand-written generators existed already: the
benchmarks' `render_corpus_build_file`s. Each hardcoded one corpus. They
globbed `srcs`, `images` and `parse_data` by extension, scanned the
transclusions with regular expressions, and read nothing from `conf.py`.

## Decision

### One generator, in the language server

The plan (`rinx_lsp::migration`) is computed from a project the server has
scanned. Two front ends apply it:

- `rinx init --from-sphinx <dir>` (`crates/worker/src/commands/init.rs`),
  which discovers and scans the directory in-process;
- the `source.migrateToRinx` source action on `conf.py`, which returns a
  workspace edit creating the files.

So every editor writes the same files, and both benchmarks now call `rinx
init` instead of their own generators. The action is offered only to a
client announcing `resourceOperations: ["create"]` with `documentChanges`,
and only once the scan has finished, since the plan depends on every
document's parse.

### Declarations are measured, not globbed

The library declares exactly what the documents need:

- `parse_data`: every file a parse read (`IndexedDocument::reads`).
- `images` and `downloads`: from `rinx_analyzer::required_declarations`.
  This is the inverse of `undeclared_assets` and `disabled_diagrams`, built
  from the same walks, so the build file and the build's own checks cannot
  disagree.
- `diagrams = True`: when a document draws a diagram.

`srcs` stays a glob, `**/*.rst`. Its excludes are not translated from
`exclude_patterns`, because Bazel's glob has no `[...]` and Sphinx's
patterns exclude whole directories. Instead they are measured: every `.rst`
file of the package that is not a document is excluded, and a directory
holding nothing else is excluded as one `dir/**`. A document in a
subpackage, or one whose suffix is not `.rst`, cannot be listed and is
reported.

`rst_prolog` and `rst_epilog` become `rst_prolog.txt` and `rst_epilog.txt`.
The `.txt` suffix keeps both the glob and Sphinx from taking them for
documents. Where `conf.py` has `.txt` in `source_suffix`, the two files have no
suffix.

### The module goes where Sphinx's source root is

- **An enclosing `MODULE.bazel`** gains a `bazel_dep` on rinx, unless it has
  one or is rinx's own. Nothing else of it is touched. Its packages name
  documents from its root, so `rinx.toml`'s `root_doc` is prefixed with the
  package's path.
- **Outside any module**, the `conf.py` directory becomes a module of its
  own. The build then names each document, and resolves each `/`-rooted
  path, from where Sphinx does. A module at the workspace folder's root
  would have prefixed every page's address and broken every `/`-rooted path
  in a nested `docs/`.

Such a module is nested inside a workspace folder that is no Bazel
workspace. The server now asks the client for the manifests of the folder's
Bazel workspace (`bazel_workspace_of`): the folder itself, or else a Sphinx
project's directory holding `MODULE.bazel`. The extension needed no change,
since it runs Bazel wherever it is asked to.

### What cannot be carried over is reported, never guessed

`MigrationFinding` names each case:

- a setting `conf.py` computes, or whose value rinx does not take;
- a setting that changes the site and that rinx does not have, unless it has
  Sphinx's default or names directories without a file. `left_out_settings.toml`
  lists them: a name it lacks may as well be a helper variable of `conf.py`, so
  it is not reported;
- an extension that `extension_profiles.toml` does not have, or whose effect no
  directive or role in a document would reveal (`lacks`). The build itself names
  each directive of a known one, such as autodoc;
- `setup()`, which only Sphinx calls;
- an `intersphinx_mapping` entry, which needs a pinned `rinx_inventory`
  that cannot be written without fetching;
- a file outside the source root, also one that a plain Markdown link names, if it
  is there: otherwise the link is as broken as any other;
- a missing file;
- a file in a subpackage;
- a document that is no `.rst`;
- an unconverted sphinx-needs construct.

For a file outside `conf.py`'s directory but in the Bazel workspace, the finding
gives the label to declare, since the build reads it by the same path. That is not
true for a `/`-rooted one (`/../a.txt`): `/` is `conf.py`'s directory to Sphinx and
the editor, but the workspace to a build, which refuses it (#422). A path that
leads above the workspace is refused: no label can name the file. The finding then
says to have the file below the source root and to change the path in the document.

### A path above the source root is refused

`rinx_ast::resolve_from_document` resolves the path of every file that a document
names, and fails for one that leads above the source root, also for one that comes
back (`../docs/a.png`), since nothing says what the root is called. Each construct
reports it as it reports a missing file: the build fails, and no `.. noqa:` changes
that. `image.above-source-root` and `download.above-source-root` are found while
parsing, so a plain `rinx parse` has them too.

The build used to drop each `..` above the root and read what was there, without a
word. So a migration could copy the file into the root and leave the documents as
they were, but a page could also show another file of that name. A wrong file is
worse than an edited path, so the edit is now part of the migration. Names of
documents (`:doc:`, toctrees) still stop at the root, as in Sphinx's
`docname_join`; its `relfn2path`, for files, does not.

The editor applies the rule to a Sphinx project too, before it is migrated. The
root is then that of the build it would get: the enclosing Bazel workspace, or else
`conf.py`'s directory. In an opened folder without a `conf.py`, it is the enclosing
workspace, or else the directory of the nearest `conf.py` above, since the folder
may be only a part of a project. Where there is neither, and for a document of no
project, the root is unknown, and paths are followed on the disk.

The settings only a migration needs (`project`, `version`/`release`,
`html_domain_indices`, `pep_base_url`, `rfc_base_url`,
`modindex_common_prefix`) are read quietly in `ConfFacts`. A computed one is
a migration finding, not a squiggle in `conf.py`, because it changes nothing
the editor shows. A `conf.py` run is still asked for them.

`language` is written to `rinx.toml` unless it is Sphinx's default, as the tag
a page's `<html lang>` gets (`zh_CN` is `zh-CN`). One that is no language code,
such as `german`, is a finding like a computed one. `None`, which Sphinx's
quickstart used to write, is the default there too, and so no finding.

A search needs no attribute, being on by default as in Sphinx. Only a project
whose `search.rst` lies in the workspace's root gets `search = False`, since
that document and the search page would be one file (ADR-053), and a finding
says so.

`init` never overwrites a file, and `--dry-run` reports without writing. The
entity benchmark uses that to bring its outside sources in before migrating.

## Consequences

- A `source-read` hook is invisible to reading `conf.py`, so `--jinja` says
  it; the editor's action cannot.
- The benchmarks' corpora are now built as a user's migration would be.
  CPython's `includes/*.rst`, which its `exclude_patterns` names, are no
  longer published as pages, and its root document is named rather than
  inferred.
- `entities.toml` written by a migration is the project's own: its header
  says so, unlike the regenerated output of `rinx needs_schema`.
