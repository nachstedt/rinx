# Benchmarking rinx

How to benchmark rinx against real Sphinx projects. What the results look like is on the documentation's [showcase page](../showcase.rst).

There are three benchmarks, measuring different things:

| Command | Corpus | Measures |
| --- | --- | --- |
| `bazel run //scripts:benchmark` | CPython documentation | Throughput, and general RST/Sphinx coverage |
| `bazel run //scripts:benchmark_entities` | useblocks' sphinx-needs demo | Entity-model coverage against a real sphinx-needs project |
| `bazel run //scripts:benchmark_myst` | the documentation of MyST-Parser and of mystmd | Markdown coverage, every gap with its reason |

The corpus-agnostic half of all lives in `scripts/benchmark_common.py`: cloning a pinned tag, generating the warm-up site, timing a `bazel build`, and diffing the resulting warnings against a hand-authored whitelist. Everything below the "Benchmarking the entity model" heading is specific to the second one, and below "Benchmarking Markdown" to the third.

## In CI

All benchmarks run in every CI run — on each pull request, on `main` and for a release — as the reusable `.github/workflows/benchmarks.yml`, and their rendered sites are published beside the documentation for the versions worth comparing against:

- `pr/<N>/benchmarks/` for a pull request, linked from its preview comment. When the site outgrows 900 MB, the previews with the lowest numbers lose theirs, and the page then leads to `main`'s (`docs/decisions/024-versioned-docs.md`),
- https://nachstedt.github.io/rinx/main/benchmarks/index.html for `main`,
- `vX.Y.Z/benchmarks/` for the newest release only; publishing a release removes the previous one's, while its documentation stays.

Each has a landing page linking the sites and their full reports.

The workflow's first step, `bazel run //scripts:benchmark_warmup`, compiles rinx into the disk cache the benchmarks share, in a generated workspace declared exactly as theirs are. The benchmark steps find the binary there, so each step's duration on the Actions page is close to its site build; the job summary's *Corpus build* line is the exact figure, with the benchmark's own warm-up already subtracted.

**A corpus that no longer builds fails CI, and so do two bars.** New warnings, whitelist entries that went stale and the timings are reported in the job's summary on the Actions page, never gated: the corpora are someone else's documentation, and a warning in them is a finding to triage rather than a regression. Timings on shared runners are too noisy to compare between runs. The bar is the language server's: how many warnings it shows across CPython's documents, all open, may not exceed `MAX_LSP_WARNINGS` in `scripts/benchmark.py` (see "7. Language Server Warnings" below). The other is the Markdown benchmark's: each of its warnings needs an entry in a whitelist (see "What the whitelists hold").

Two flags make that possible, and work locally too:

- `--site-out DIR`: Once the corpus has built, copy its rendered site into `DIR` (replacing what is there), with the full report as `report.txt` and the site's front page named in `entry.txt` — which is all `scripts/publish_pages.py` needs to publish it.

- `--summary-markdown FILE`: Append the summary as a Markdown table to `FILE` — in CI, `$GITHUB_STEP_SUMMARY`.

The published sites have to fit GitHub Pages' 1 GB limit together with every other version — the reason only the newest release keeps its benchmarks, and what made the sidebar collapse by default (`docs/decisions/031-collapsed-navigation.md`): before it, CPython's site alone was 612 MB. The summary's *Site size* line is there to keep an eye on that budget.

## The CPython benchmark

We use the **CPython Documentation** as our primary benchmark target because of its size, complexity, and widespread use of various Sphinx extensions and syntax.

### Running the Benchmark

The benchmark is managed by a Python script integrated into the Bazel workspace.

You can execute it by running:

```bash
bazel run //scripts:benchmark
```

#### What happens under the hood?

1. **Cloning**: The script automatically performs a shallow clone of the CPython repository into a temporary directory (`rinx_benchmark_cpython` under the system temp dir), at the **release tag** named by `PYTHON_VERSION` in `scripts/benchmark.py` — not at `main`.
2. **Bazel Project Generation**: The script writes the workspace around the clone (`MODULE.bazel`, pinning the Python toolchain) and a `rinx_parser.toml` beside `Doc/conf.py`, which ignores the roles CPython's own extensions add (`IGNORED_ROLES` in `scripts/benchmark.py`), so the build and the language server alike show them as their text (see [the parse configuration](../rules.rst)). `Doc/`'s own `BUILD.bazel` and `rinx.toml` are not written by the script: after the warm-up below, it runs `rinx init --from-sphinx Doc` (see [getting started](../getting_started.rst)), so the corpus is built exactly as a migrated project is — one `rinx_library` of the documents `conf.py` builds, declaring the files they read, show and link, and naming the `rinx_parser.toml` it finds.
3. **Warm-up build**: A second, one-document site (`bench_warmup/`, generated beside `Doc/`) is built first. Its only purpose is to compile the `rinx` binary and resolve the Rust, Java and Python toolchains *before* the clock starts on the documentation build — see "Rendering Time" below for why this is a separate build rather than a `bazel build @rinx//:rinx`.
4. **Execution**: After migrating `Doc/`, the script runs `bazel build //Doc:site`. This triggers `rinx` to parse, validate, and render every `.rst` file into HTML in parallel. The build currently succeeds outright against CPython's docs — toctree validation passes and HTML is produced for every page.
5. **Language server**: Once the build has succeeded, the script runs `rinx lsp --check Doc/` with the binary the build ran — found by `bazel cquery` among the warm-up site's dependencies, since it is built in the exec configuration. That is the language server driven in-process: it reads `Doc/conf.py` as an editor opening `Doc/` would, opens every document the project indexes, renders each one, and prints, as JSON, what it would show for every file, and each project's `analysis`: what its documents wrote that this build does not support. The script counts what is shown by severity for the summary, and the warnings by code for the full report; every construct tally below comes from that `analysis`, so the count exists once and reads the project as an editor does.
6. **Search**: It runs the queries of `scripts/search_queries.json` on the built site in headless Chrome, if there is one (see "8. Search Quality" below).
7. **Analysis**: The script writes the language server's tallies as frequency maps, beside the domain-object warnings the build wrote and the search's score, into its report.

#### Why the version is pinned

`PYTHON_VERSION` is the single place the benchmark's Python version is decided, and it pins *both* halves of the corpus so they cannot drift apart:

- the CPython release tag whose `Doc/` tree is cloned (`v3.14.2`), and
- the interpreter the generated workspace resolves, via a `python.toolchain(python_version = ...)` written into the injected `MODULE.bazel`.

This matters for two reasons. First, **doctests**: the script used to clone `main` while the interpreter came from rinx's own `MODULE.bazel`, so the documentation described a development version whose APIs the interpreter did not have. Every doctest exercising a newly added API failed for a reason that had nothing to do with rinx (`re.Pattern.prefixmatch`, `IPv4Network.next_network`, `PrettyPrinter(expand=...)`, `shlex.quote(force=...)` were all seen). Second, **reproducibility**: a benchmark against a moving branch produces numbers that change on their own, so a delta in `benchmark_result.txt` could never be attributed to a local change with confidence. A tag makes the corpus fixed.

Overriding it for a one-off comparison:

```bash
bazel run //scripts:benchmark -- --python-version 3.13.11
```

A version must exist on **both** sides to be usable: as a `v<version>` tag in the CPython repository, and as an entry in rules_python's `TOOL_VERSIONS` (`python/versions.bzl`) for the rules_python release this workspace depends on. CPython ships later 3.14.x tags than rules_python 2.0.0 has interpreters for, which is why the default is 3.14.2 rather than the newest patch release.

Note that `scripts/domain_warnings_whitelist.json` is tied to the pinned corpus: entries for documents that do not exist at that tag are pruned automatically. Changing `PYTHON_VERSION` will therefore churn the whitelist.

### Interpreting Results

The full analysis is far too long for a terminal, so the script writes it to `benchmark_result.txt` in the workspace root and prints only a compact summary (the two timings, then distinct/occurrence counts per category) to the screen, headed by the corpus and its version, after a pointer to that file. Everything described below — the frequency tables and the domain-object listings — lives in `benchmark_result.txt`; the terminal shows just the counts. (`benchmark_result.txt` is git-ignored.)

#### 1. Rendering Time
You will see two timings, one per `bazel build`:

```text
Dependency build finished in Y.YY seconds.
Documentation build succeeded in X.XX seconds.
(Excludes Y.YY seconds spent building rinx itself.)
```

`X.XX` is the number the benchmark is about: the raw time taken by Bazel to execute the `rinx` pipeline across the entire CPython documentation suite. Since Bazel runs these in parallel, this highlights the concurrency benefits of our architecture. `Y.YY` is the cost of compiling `rinx` and fetching its toolchains, which says nothing about documentation throughput and varies wildly with how warm the Bazel cache happened to be (it dominates everything after a `--clean`).

Keeping the two apart is why the warm-up site exists. Building `@rinx//:rinx` directly would not do: build tools are compiled in Bazel's *exec* configuration, so that would warm a differently-configured binary and leave the real one to be compiled inside the timed step. Building a trivial site warms exactly the configurations the corpus build reuses, at the cost of one tiny document.

Each build's output is captured (so the script can time and parse it), which means neither log is streamed to your terminal. They are written to `bazel_deps_build.log` and `bazel_build.log` in the generated workspace (`$TMPDIR/rinx_benchmark_cpython/`), on both success and failure — inspect them there to see exactly what the inner builds printed. The Bazel timing profile is written alongside it as `profile.json.gz` (drop it into https://ui.perfetto.dev/ or `chrome://tracing`).

#### 2. Unsupported Directives Summary
A sorted list of Sphinx directives that `rinx` encountered but doesn't yet recognize (each reporting `directive.unknown`, `.. noqa:` or not).

```text
Unsupported Directives Summary:
-------------------------------
doctest: 472
availability: 394
option: 356
audit-event: 191
...
```

This list serves as a prioritized roadmap for feature implementation. Implementing the most frequent missing directives will rapidly increase our compatibility with real-world Sphinx codebases.

Every one of these also reports `directive.unknown` and renders as a visible error block quoting its source, so the tally below and the corpus' own pages agree about what is missing.

#### 3. Malformed Directives Summary
The same shape, for directives `rinx` *does* implement whose content it had to refuse (`Directive::Malformed` nodes) — a `.. figure::` with no image path, a `.. csv-table::` whose data would not parse. These used to inflate the unsupported tally above, which made a document's mistake look like a gap in coverage. Each one has already reported its own diagnostic under the summary below, so this is a count rather than a roadmap.

#### 4. Unsupported Options and Roles Summaries
Options this build refuses, as `directive:option`, then three lists of roles: *unknown* ones nothing answers to, *unsupported* ones docutils or Sphinx defines and this build does not implement yet, and *ignored* ones the corpus' `rinx_parser.toml` names.

#### 5. Toctree Options / Parser Diagnostics Summaries
Two smaller summaries follow: which options `.. toctree::` directives write (e.g. `:caption:`, `:numbered:`, `:hidden:`), and aggregated parser diagnostics (e.g. malformed grid tables) emitted per document, suppressed ones included.

#### 6. Domain-Object Warnings vs. the Whitelist
The render step reports **domain-object** cross-references (`:func:`, `:py:class:`, `:c:type:`, …) that either fail to resolve or resolve only via an object-type alias fallback. Against a large corpus like CPython these number in the hundreds, and most are *expected* — references to stdlib/C-API symbols this doc set doesn't index. To separate those from genuine regressions, the benchmark diffs them against a checked-in whitelist.

**How it's wired:** each `render` action writes a machine-readable sidecar (`--warnings-output`, one `*.warnings.json` per document) into `bazel-bin/Doc/site_warnings/`. These are a non-default output group (`domain_warnings`) — they never land in the published site bundle, but they're produced on every build. `scripts/benchmark.py` globs them and compares against the whitelist.

**The whitelist** lives at `scripts/domain_warnings_whitelist.json` and is **hand-authored** — there is no record/regenerate mode. Its shape:

```json
{
  "entries": [
    {
      "doc_path": "Doc/library/xmlrpc.client",
      "kind": "object_type_mismatch",
      "target": "Fault",
      "comment": "Referenced as :exc: but defined as a class upstream; expected."
    }
  ]
}
```

The two `kind` values distinguish the two failure modes:
- `domain_object_reference` — the reference **didn't resolve at all**. Its `requested_type` records the object type the role asked for (the "missed type"), e.g. `py:class`.
- `object_type_mismatch` — the reference **did** resolve, but to a different object type than the role asked for (via the alias fallback, e.g. `class`/`exception` or `c`'s `function`/`macro`). It carries both `requested_type` and `resolved_type`.

An entry is matched to a warning by the exact triple `(doc_path, kind, target)` — the `requested_type`/`resolved_type` fields are informational, not part of the identity. `comment` is a free-text note explaining why the warning is accepted; it's yours to write and is preserved across runs.

The benchmark prints the new (non-whitelisted) warnings as two separate, most-frequent-first sections so the two failure modes don't drown each other out — the leading number on each line is that warning's occurrence count across the corpus:
- **Unresolved Domain-Object References** — `domain_object_reference` warnings, shown as `doc: 'target' (referenced as <missed type>)`.
- **Domain-Object Type Mismatches** — `object_type_mismatch` warnings, shown as `doc: 'target' (<requested> -> <resolved>)`.

It then prints a count of occurrences suppressed by the whitelist, and a **Stale Whitelist Entries** list (entries that no longer match any emitted warning).

**Auto-pruning:** stale entries are removed from the whitelist file automatically, but only when the warning data is trustworthy — the Bazel build succeeded **and** at least one sidecar was found. Otherwise pruning is skipped (and says why), so a broken or empty build can never silently delete your accepted entries along with their comments. This is why the build no longer runs under `--keep_going`: a failed render must fail the whole build rather than under-report a document's warnings and get its whitelist entries pruned as "stale".

#### 7. Language Server Warnings
The summary's *Language server* line counts what `rinx lsp --check` showed across CPython's documents, by severity, and `benchmark_result.txt` lists the warnings by code. It is the bar roadmap step #11 set (`docs/dev/lsp-roadmap.md`): CPython's own documentation, read by its own `conf.py`, should not drown an author in warnings. Its extensions lower what they explain (see the editor guide's "Sphinx projects"), so most of what remains are directives CPython's local extensions add (`availability`, `audit-event`, …) and Sphinx directives rinx does not implement yet (`sectionauthor`, `rubric`, …).

More warnings than `MAX_LSP_WARNINGS` fail the run. When a change implements something CPython uses, the count drops: lower the constant with it, so the gain cannot quietly be given back.

Apart from that bar, the benchmark exits 0: it reports and prunes, but never gates the build on new warnings.

#### 8. Search Quality
The summary's *Search* lines say how often the site's search has the right page first, and in the top five, for the queries of `scripts/search_queries.json`: one line for each set of queries, as the file's `about` explains, with names (`api`), a name with further words (`mixed`) and anything else (`prose`) counted apart. `benchmark_result.txt` has the table, and lists each query whose page was not first. The score never fails the run. What it was while the ranking was designed is in `docs/decisions/053-search.md`.

`scripts/search_quality.py` measures it on the site's own `search.html` in headless Chrome, so through the `search.js` and the index the site ships. It takes `google-chrome` or `chromium` from `PATH`, or what `CHROME` names; GitHub's Ubuntu runners have the former. Without one, the summary says that the search was not measured. A site already built can be measured alone, which is the way to compare two versions of `assets/search.js`: copy the file into the site and run

```bash
bazel run //scripts:search_quality -- /path/to/site --json /path/to/score.json
```

## Benchmarking the entity model

`bazel run //scripts:benchmark_entities` builds a real sphinx-needs project — **useblocks' own [sphinx-needs demo](https://github.com/useblocks/sphinx-needs-demo)**, pinned at tag `v0.1.5` — against rinx's entity model, and reports everything the pipeline did not understand.

It is deliberately *not* a throughput measurement. 39 documents will not stress the pipeline the way CPython's 500-odd do. What it produces is a triage list: every line is either a bug in the conversion or a genuine gap in the entity model.

### Why this corpus

The entity feature exists mostly to replace sphinx-needs, and until this benchmark existed it was exercised only by `docs/entities/` — a schema we wrote ourselves against documents we wrote ourselves, which cannot tell us what a real sphinx-needs project writes.

Three public corpora were considered:

| Corpus | Size | Where its vocabulary is declared |
| --- | --- | --- |
| **useblocks/sphinx-needs-demo** | 39 `.rst`, 180 KB; 20 need types, 14 link types, ~30 custom fields | `docs/ubproject.toml` + `docs/schemas.json` |
| eclipse-score/score | 292 `.rst`, 1.6 MB | `metamodel.yaml` in the separate `eclipse-score/docs-as-code` repository — 55 need types, 28 link types |
| eclipse-score/process_description | 304 `.rst`, 1.4 MB | the same metamodel |

The Eclipse S-CORE pair is the larger and more demanding target — Apache-2.0, tagged, already Bazel-native, with real `:derived_from:`/`:satisfied_by:`/`:safety: ASIL_B` traceability — and is the obvious scale-up once the demo builds clean. It is not the starting point because its vocabulary lives in a third repository in a YAML dialect of its own, whereas the demo's is a declarative TOML written by the people who define sphinx-needs' semantics, which converts mechanically.

### The schema conversion

A sphinx-needs project using ubCode keeps its configuration in `ubproject.toml` (announced to Sphinx by `needs_from_toml`). That file is data, so the vocabulary it declares converts into an `entities.toml`. The conversion is `rinx_entity`'s, and the benchmark runs it as part of migrating the corpus with `rinx init --from-sphinx` (see [getting started](../getting_started.rst)), through the binary its warm-up build compiled, between the warm-up and the timed build. The language server runs the same conversion over a project's `conf.py` (see [the VS Code guide](../vscode.rst)), and `rinx needs_schema --ubproject <file> --output <file>` runs it alone:

| sphinx-needs | rinx |
| --- | --- |
| `[[needs.types]]` `directive`/`title`/`prefix` | `[[entity_type]]` `name`/`label`/`id = { prefix }`, with `argument = { fields = ["title"] }` |
| `[needs.fields.<n>]`, plus sphinx-needs' own built-in options | `[[entity_type.attribute]]` on **every** type — sphinx-needs scopes fields to no type |
| `[needs.fields.<n>.schema]` `type`/`enum` | the attribute's `type` (`string`, `int`, `bool`, `enum`, `list<string>`, `list<enum>`) and `values` |
| `[needs.links.<n>]` | `[[entity_type.relation]]`, with sphinx-needs' derived `<n>_back` as the `incoming` option and its `outgoing`/`incoming` strings as the two labels. `to` is left off: a sphinx-needs link accepts any type |
| each `directive` | a `[[role]]` of that name, plus one `need` role over every type |

The generated file lands in the clone (`<workspace>/entities.toml`), never in this repository — it is derived data, rewritten on every run.

What the conversion cannot carry over arrives in `rinx init`'s report as `needs-unconverted` findings.

`schemas.json` — the file `schema_definitions_from_json` names — is read for the rules that select exactly one need type: an option they make required, an id `pattern`, and a `pattern` or `enum` on a text field are narrowed onto that type (`docs/decisions/022-value-patterns.md`). Everything else — `allOf` conditional selects, `network` constraints across linked entities, a keyword with no equivalent — is reported instead. Honouring the `required` half of a conditional rule would be worse than not honouring it at all.

Everything the conversion cannot carry over is collected into a report rather than dropped, and printed under **"Sphinx-Needs Constructs Without An Entity-Model Equivalent"**. That section is as much the point of the benchmark as the diagnostics are: each entry is a question about the entity meta-model.

### What the generated workspace looks like

The script writes only the scaffolding — `MODULE.bazel`, the warm-up package and its stylesheet — and `rinx init --from-sphinx` writes the rest. Three things differ from the CPython benchmark, all forced by the corpus rather than chosen:

- **The corpus is the root package.** rinx names every document, and resolves a source-root-relative path (`/_images/logo.png`), from the Bazel workspace root, so the clone's `docs/` *becomes* the workspace root, as a migration outside any Bazel module makes it (see `docs/decisions/049-init-from-sphinx.md`). The generated library's `srcs` glob therefore excludes `bazel-*/**`: Bazel's convenience symlinks sit in the workspace root, so without it a glob would make the previous run's outputs inputs of this one. The generated `assets` and warm-up packages need no exclusion — a Bazel glob never crosses a package boundary.
- **Sources spliced in from outside the source root are brought into it.** rinx refuses a path that leads above the source root, such as `.. literalinclude:: ../pharaoh.toml` in a root-level document. A dry run of `rinx init` names each such file; the script copies it into the source root and changes the path in every document that names it, which is what the finding tells a migrating author to do. It prints each change, and fails when it finds no document to change. The pinned release has no such file, but the demo's `main` has one. All other text of the corpus is as its authors wrote it.
- **The corpus's sources are Jinja templates.** Its `conf.py` connects the `source-read` event and runs every document through Jinja2; 24 of the 31 open with a `{% set %}` naming the page and an `{% include %}` pulling in a shared header. Reading `conf.py` cannot see that, so the script passes `--jinja`: the library sets `jinja = True`, and the templates the documents include are among the files they read, declared in `parse_data`. Without it the two lines parse as the prose they literally are and the header reaches no page — see `docs/decisions/013-source-templating.md`.

`entity_schema` is declared on the library *and* on the site: it is a parse-time input (it is what makes `.. req::` a directive) and an index/render-time one, and a mismatch between the two is `entity.schema-mismatch`.

### Reading the report

The full listing goes to `benchmark_entities_result.txt` in the workspace root (git-ignored); the terminal shows counts only.

1. **Entities Parsed By Type** — the positive signal. A declared type with zero instances means either the corpus never used it, or its directives sit somewhere the parser never reached (nested inside a directive we do not recognize, for instance).
2. **Unsupported Directives Summary** — what remains of sphinx-needs and its neighbours that the entity model does not attempt — `needservice` is refused by name and so is counted in its own `needservice.unsupported` section below instead, and `needtable`, `needflow`, `needsequence`, `needpie`, `needbar`, `needuml`, `needarch`, `needimport` and `needextend` are supported and no longer appear there. Counting them is how we find out what a migrating project would lose.
3. **Sphinx-Needs Constructs Without An Entity-Model Equivalent** — the converter's report, grouped by category.
4. **One section per diagnostic code** (`entity.unknown-target`, `entity.role-type-mismatch`, `entity.invalid-attribute-value`, …), most frequent first, diffed against `scripts/entity_warnings_whitelist.json`.

The sections are built from the codes actually seen rather than hard-coded, so a diagnostic code added on the Rust side appears without this script being touched.

#### Where the warnings come from

Unlike the CPython benchmark, which reads the machine-readable `*.warnings.json` sidecars, this one parses the diagnostics out of the captured `bazel_build.log`. The sidecar carries domain-object warnings only, and the render-time entity diagnostics — a `:req:` pointing at an id no document declares — exist nowhere else.

Two consequences worth knowing:

- The log is only complete because **every corpus action re-runs on every run**: the workspace is re-cloned and `discard_stale_corpus_outputs` drops the previous outputs, so no warning is lost to a cached action. It keeps `external/` (where the compiled rinx binary lives) and the generated packages, so the toolchain stays warm.
- A warning's identity is `(document, code, message)` — **the line and column are dropped**. A diagnostic found while *indexing* (a derived back-link pointing at an unknown id) belongs to a document but to no line of it, and a position in the key would also make the whitelist churn whenever text above a warning moves.

The whitelist works exactly like `scripts/domain_warnings_whitelist.json`: hand-authored, matched on that triple, with a free-text `comment` explaining why an entry is accepted, and stale entries auto-pruned only when the build succeeded and there was output to read. The benchmark always exits 0.

## Benchmarking Markdown

`bazel run //scripts:benchmark_myst` builds two documentations written in MyST Markdown:

| Corpus | Pinned at | Why |
| --- | --- | --- |
| [MyST-Parser](https://github.com/executablebooks/MyST-Parser/tree/v5.2.1/docs) | tag `v5.2.1` | The dialect rinx reads is this package's, and its documentation shows all of it. So each warning is a gap or a decision. |
| [mystmd](https://github.com/jupyter-book/mystmd/tree/171a7ff3aad0f7ae78b635f64b779edf15639c88/docs) | a commit of 2026-12-08 | The other large tool for MyST, with a dialect of its own. It is only measured: how far does a page written for it get? |

The whole run takes about half a minute once rinx is compiled. Both corpora are cloned side by side into one workspace, so rinx is warmed up once, and then built one after the other, so that neither slows the other's timing.

### What the script changes

rinx reads no `conf.py` for Markdown before step 21 of `myst-roadmap.md`, and no `myst.yml` at all. `scripts/myst_corpora.py` therefore makes a `Project` out of each: settings, pages, inventories. When `rinx init --from-sphinx` reads Markdown projects, it replaces `myst_parser_project` and `write_project`.

- **Settings.** The `myst_…` literals of `conf.py` go into a `rinx_parser.toml`. rinx is asked which of them it refuses; each of those is left out and counts as a warning, `setting: …`.
- **Examples.** `{syntax-example}` and mystmd's `{myst}` show their content as source and as result, as rinx's `{myst-example}` does, so they are written as that. Left alone, they would hide most of the syntax from the measurement.
- **Navigation of mystmd.** The `toc` of `myst.yml` is appended to its pages as hidden toctrees.
- **Errors of the build.** Where rinx refuses to build something that the other tool leaves open, the script writes what rinx can report instead: mystmd's `![](#label)` as `{embed}`, a stand-in for the page that autodoc2 generates, paths from the root of the documentation as relative ones, and videos as empty files.

The report's first section lists every such change with its number of uses, and what was left out: settings and extensions that are not translated, and pages that rinx cannot read. A change without a note there would make the numbers better than they are.

The inventories in `scripts/myst_inventories/` are copies of those that MyST-Parser's `conf.py` names and its pages use, taken on 2026-12-26 from `<site>/objects.inv`, so that no other site can fail the benchmark.

### What the whitelists hold

`scripts/myst_parser_warnings_whitelist.json` and `scripts/mystmd_warnings_whitelist.json` have one entry per *construct*, such as the role `kbd` or the option `figure :label:`, not per use. Each says in `classification` what it is:

| `classification` | Meaning | Needs |
| --- | --- | --- |
| `other-dialect` | mystmd has it, MyST-Parser does not | mystmd's corpus |
| `rst-too` | rinx lacks it in reStructuredText, too | `issue` |
| `filed` | a gap of rinx's Markdown | `issue` |
| `corpus` | a mistake in the documentation | |
| `out-of-scope` | a decision, such as not to run a project's Python code | `comment` with the reason |

`issue` is the number on GitHub, or a text that starts with `TODO` while nobody has filed it; the summary counts those. **A warning without an entry fails the run**, as does an entry without what its class needs. Entries no warning matches any more are removed and reported, as in the other benchmarks.

### Reading the report

The reports are `benchmark_myst_parser_result.txt` and `benchmark_mystmd_result.txt`.

1. **Warnings By Code**, and then every construct by its kind, with its class and issue and the first page that has it.
2. **Directives and roles supported**: the share of uses, not of names. `scripts/myst_uses.py` counts them in the source, as a role becomes the same node as the Markdown it has a twin in. A use inside an unknown directive counts as unsupported, for nobody reads it. `{myst-example}` itself is not counted.
3. **Timings.** *Corpus build* is a build from nothing: a comment that differs in each run keeps Bazel from taking the pages out of the disk cache. *After an edit of one page* is a second one, after a sentence was taken out of a page.

A missing warning does not mean that a page is right. To check one, build MyST-Parser's documentation with Sphinx and compare the texts.
