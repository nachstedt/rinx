# 56. A report of all warnings

## Status

Accepted.

## Context

A phase prints its warnings to stderr, and Bazel shows that only when the action runs.
Once a build has succeeded, building again shows nothing, so a project that has warnings
and keeps building loses sight of them. Bazel has no option that replays the output of an
action that is up to date.

The parse warnings were also in the `.ast`, which is an input of the index, and through it
of every page. A warning that moved to another line therefore changed it, although no
later phase read the warnings.

## Decision

- **A file, in an output group.** `--output_groups=+warnings` on a `rinx_site` writes
  `<name>.warnings.txt`. Being an output, it is complete whatever was cached, and a CI job
  can keep it. It is not among the default outputs, so a normal build does not pay for
  merging it.
- **All phases.** Parsing, indexing, rendering and the Python module index each
  write what they print to a sidecar, `--warnings-sidecar`, as well. A report without broken
  links would look complete and not be. Checking the toctrees and the assets is not
  included, as these steps know errors only.
- **Errors are left out.** They fail the action, whose outputs Bazel then discards, and
  a failed action runs again in the next build. `strict_links` behaves as before.
- **One value, two texts.** A phase makes a `BuildWarning` of each finding that
  `rinx_ast::retain_reportable` lets through. The line on the terminal and the one in the
  report are both its `Display`.
- **The sidecars are JSON with separate fields** (file, line, column, including document, code and
  message), so that the report is sorted by line as a number, and a later check can
  count warnings or judge them by code. `RinxInfo.parse_warnings` carries those of the libraries.
- **Only the merge reads them.** They contain line numbers, so as an input of the index, a
  render or a diagram they would run it again for every edit above a warning.
- **The `.ast` has no diagnostics.** `rinx parse` takes them out before it writes the file.
  An edit that only moves a parse warning leaves the `.ast` as it was.
  In memory they are still a field of the `Document`, which is to become one of the
  parse instead (issue #1034).

## Considered

- *Documenting `rinx lsp --check` instead.* It prints JSON and reads a project without its
  Bazel configuration unless it is given the manifest.
- *Letting warnings fail the build.* A failed action is not cached, so they could not be
  missed, but this suits only a project without any. It is planned as an option of its own
  (issue #1033), on top of the same sidecars.
- *Extending the `domain_warnings` sidecar.* The benchmark script compares it with a list
  of accepted warnings by object type, which no other warning has. It stays as it is.

## Consequences

- Each document has two more small files, and the site one or two.
- References and the ranges of `.. noqa:` still have line numbers in the `.ast`, as the
  later phases report at them. An edit that moves one of those still changes the file.
- Messages of PlantUML and Pagefind are not in the report.
- An action that starts to print a warning has to write a sidecar too. Nothing enforces it.
