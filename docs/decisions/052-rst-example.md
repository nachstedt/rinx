# 52. `.. rst-example::` and `.. myst-example::`: source and result, written once

## Status

Accepted.

## Context

The example site showed what each construct renders to and almost never how it
is written, so a reader had to open the repository to learn the syntax. Two
workarounds exist without a feature of its own. Writing each example twice, in
a `.. code-block:: rst` and again as markup, lets the two drift apart. Keeping
each in a file read by both `.. literalinclude::` and `.. include::` takes one
tiny declared file per example.

Several Sphinx extensions have a directive for this:

| Directive | Extension | Beside the content |
|---|---|---|
| `rst-example`, `myst-example` | sphinx-immaterial (`theme_result.py`) | a caption as argument; `:output-prefix:`, `:class:`, `:name:` |
| `rest-example` | sphinx-toolbox (`rest_example.py`) | `:force:`, `:emphasize-lines:`, `:tab-width:`, `:dedent:` for the source |
| `example` | sphinx-examples | a title; `:class:`, `:reverse:`, `:no-container:` |
| `rstdemo` | sphinxcontrib-rstdemo | nothing |

## Decision

`.. rst-example::`, with sphinx-immaterial's argument, options, element
structure and class names. `.. rest-example::` is an alias. One node,
`Directive::RstExample`, records which was written, and either name takes the
options of both, as `.. entity-table::` and `.. needtable::` do.

- `rst-example` is preferred over `rest-example` for its interface: a caption
  and a label are what documentation of a syntax needs.
- `myst-example`, added with Markdown (ADR-054), is the same node with a third
  `RstExampleSource`. That says which format the content is parsed in and
  highlighted as, whatever the format of the page: a page about both can show
  both. In an RST page its content has link definitions of its own, as an
  included file has.
- `example` is not taken. The name is too general: a built-in directive's name
  cannot be used by a project's entity schema.
- `rstdemo` offers nothing the others do not.

The node holds the source as a `CodeBlock`, so it is rendered, highlighted and
captioned by the code block's own code, and the content parsed once as an
ordinary body, so its targets, entities and diagrams belong to the document
and a finding in it is reported once.

A captioned source block is numbered by `numfig` with the code blocks, as
sphinx-immaterial's is, which wraps it with Sphinx's `container_wrapper`.

## Consequences

- The content takes no section titles, as in both extensions. A page about
  headings, or about a directive acting on the whole document
  (`.. highlight::`, `.. default-role::`, `.. sectnum::`), shows its own source
  with `.. literalinclude::` instead.
- `rst-example`, `rest-example` and `myst-example` are not available as names of
  entity types and sections.

## Deviations

1. The name of the directive decides the format of the content and the language
   it is highlighted as. sphinx-immaterial takes both from the document.
2. `.. rest-example::` also gets the classes `results` and `result`, beside
   sphinx-toolbox's `rest-example`, so one stylesheet serves both names.
3. `:tab-width:` is reported as unsupported: tabs are expanded before any
   directive is read.
