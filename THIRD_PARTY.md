# Third-Party Notices

rinx links a small number of third-party crates. Most carry permissive
licences requiring nothing beyond the usual attribution; the entries below have
obligations worth stating explicitly.

## Syntax highlighting grammars and themes (`two-face`)

Syntax highlighting is performed by [`syntect`](https://crates.io/crates/syntect)
(MIT) over the grammar and theme set bundled by
[`two-face`](https://crates.io/crates/two-face) (MIT OR Apache-2.0). See
`docs/decisions/006-syntax-highlighting.md` for why this backend was chosen.

`two-face` re-distributes assets collected by
[`bat`](https://github.com/sharkdp/bat): **66 syntax definitions** and
**12 themes**, contributed by many authors under a mix of licences (MIT,
Apache-2.0, and others). Those licences require their notices to be reproduced
by anything that redistributes the assets.

The full, authoritative listing — every syntax and theme with its licence text —
is published by `two-face` and is reproduced here by reference:

<https://codeberg.org/CosmicHarper/two-face/src/tag/v0.5.2+bat-0.26.1/generated/acknowledgements_full.md>

The same listing is available at run time, without network access, from the
version actually compiled in:

```rust
let listing = two_face::acknowledgement::listing();
for license in listing.for_syntaxes() { /* … */ }
for license in listing.for_themes() { /* … */ }
```

Pin the URL above to the `two-face` version in `Cargo.toml` when that dependency
is upgraded, since the asset set changes with it.

## GitHub octicons (`octicons-pack`)

`.. dropdown::`'s `:icon:` option, and the chevron marking a dropdown's
open/closed state, are drawn with icons from
[`octicons-pack`](https://crates.io/crates/octicons-pack) (MIT) — a generated
redistribution of the [`@primer/octicons`](https://github.com/primer/octicons)
npm package (MIT), whose SVG data it embeds as string constants.

Two consequences worth knowing. The icon *set* is GitHub's, so its own MIT
notice travels with any page this build renders an icon into; and the set is
versioned by the crate rather than by us, so upgrading the dependency can change
which `:icon:` names a document may use — see `docs/compatibility.rst` for the names this
differs on from sphinx-design's own pinned copy.

## PlantUML (`plantuml.jar`)

Diagrams are compiled by [PlantUML](https://plantuml.com/), which
`MODULE.bazel` fetches as the `plantuml_jar` repository: the
`net.sourceforge.plantuml:plantuml` artifact from Maven Central, pinned by
version and `sha256`. That artifact is licensed under the **GPL**.

rinx neither links nor redistributes it. The jar is downloaded by the consuming
Bazel build and run as a separate program, one compile action per document,
which turns `.puml` text into SVG. Its licence therefore does not extend to
rinx's source code, which stays under `MIT OR Apache-2.0`. Every
`rinx_site` depends on the jar (its `_plantuml` attribute), so Bazel downloads
it for any site build, but it only runs for a library set to
`diagrams = True`.

For your own compliance review: PlantUML is also published under permissive
licences (the `plantuml-mit`, `plantuml-asl`, `plantuml-bsd`, `plantuml-epl` and
`plantuml-lgpl` artifacts on Maven Central), should a project prefer one of
those.

## DejaVu fonts

PlantUML measures and draws diagram text with the [DejaVu](https://dejavu-fonts.github.io/)
fonts, which `MODULE.bazel` fetches as the `dejavu_fonts` repository, pinned by
version and `sha256`, so that diagrams need no fonts on the host and do not
change with the ones it has. They are under the Bitstream Vera and Arev font
licences (permissive; the `LICENSE` file in the archive). Like the PlantUML
jar, they are downloaded by the consuming Bazel build rather than vendored.
The generated SVGs name a font family only; they do not embed the fonts.

## Pagefind

A site's full-text search index is built by [Pagefind](https://pagefind.app),
which `MODULE.bazel` fetches as the `pagefind_*` repositories: the prebuilt
binaries of its GitHub release 1.6.0, pinned by `sha256`. Pagefind is licensed
under the **MIT** licence (`LICENSE` in
[its repository](https://github.com/Pagefind/pagefind/blob/v1.6.0/LICENSE);
the release archives hold the binary alone, without a licence file).

rinx neither links nor redistributes it. The consuming Bazel build downloads
the binary for its own platform and runs it as a separate program.

Parts of what it writes are program code, though, and are **published with
every site that has a search**, in its `_search/` directory: `pagefind.js`,
`pagefind-worker.js` and the WebAssembly modules (`wasm.*.pagefind`). These are
Pagefind's (MIT) and contain code of others:

- [`fflate`](https://github.com/101arrowz/fflate) (MIT), in both scripts;
- in the WebAssembly modules, the [Snowball](https://snowballstem.org/)
  stemmers and `rust-stemmers`, as `pagefind_stem` (BSD-3-Clause and MIT),
  [`minicbor`](https://crates.io/crates/minicbor) (Blue Oak Model License
  1.0.0), nine small crates and the Rust standard library (all usable under
  MIT), and tables of Unicode data (Unicode-3.0).

Those licences ask for their notices to accompany copies, and Pagefind writes
none. rinx therefore puts them beside the code, as `_search/LICENSES.txt`, a
copy of [`rules/pagefind/LICENSES.txt`](rules/pagefind/LICENSES.txt). Whoever
publishes the site has nothing to do but to keep that file.

It was made from Pagefind's source at its tag, and an upgrade needs it checked
again: the crates are those of `cargo tree --locked --target
wasm32-unknown-unknown -e normal,no-proc-macro` in `pagefind_web/`, and what the
scripts bundle is imported in `pagefind_web_js/lib/`. For the projects inside
the Rust standard library it only names the list Rust publishes, since the
module does not say which of them the compiler kept.

The remaining files (`index/`, `fragment/`, `*.pf_meta`, `pagefind-entry.json`)
are data derived from the site's own pages.

## markdown-it and markdown-it-py

`crates/markdown` is a Rust port of the rules, helpers and character tables of
[markdown-it-py](https://github.com/executablebooks/markdown-it-py)
4.4 (MIT, Copyright (c) 2020 ExecutableBookProject), itself a port of
[markdown-it](https://github.com/markdown-it/markdown-it) (MIT, Copyright (c)
2014 Vitaly Puzrin, Alex Kocharin), of the rules MyST-Parser takes from
[mdit-py-plugins](https://github.com/executablebooks/mdit-py-plugins) 0.8 (MIT,
Copyright (c) 2020 ExecutableBookProject, (c) 2016-2020 ParkSB, and (c)
2014-2015 Vitaly Puzrin, Alex Kocharin), of
[linkify-it-py](https://github.com/tsutsu3/linkify-it-py) 2.2 (MIT, Copyright (c)
2020 tsutsu3), itself a port of
[linkify-it](https://github.com/markdown-it/linkify-it) (MIT, Copyright (c) 2015
Vitaly Puzrin), and of the part of
[mdurl](https://github.com/executablebooks/mdurl) that takes a URL apart (MIT,
Copyright (c) 2015 Vitaly Puzrin, Alex Kocharin, (c) 2021 Taneli Hukkinen, and
Joyent, Inc. and other Node contributors). The notices are in
`crates/markdown/LICENSE-markdown-it`, which the published crate contains.

## MyST-Parser and PyYAML

The reader of the options of a directive in Markdown
(`crates/parser/src/directives/fence_block/`) is a Rust port of the one in
[MyST-Parser](https://github.com/executablebooks/MyST-Parser) 5.2.1 (MIT,
Copyright (c) 2020 ExecutableBookProject), itself adapted from
[PyYAML](https://github.com/yaml/pyyaml) (MIT, Copyright (c) 2017-2021 Ingy döt
Net, (c) 2006-2016 Kirill Simonov). So are the types a value of front matter has,
in `crates/parser/src/front_matter/`, from PyYAML's `resolver.py` and
`constructor.py`, and what becomes of them, from MyST-Parser, and the slugs of
headings in `crates/parser/src/myst/slugs.rs`, from its `slugs.py`. The notices are in
`crates/parser/LICENSE-myst-parser`, which the published crate contains.

## CommonMark specification examples

`crates/markdown/tests/spec/` holds the examples of the
[CommonMark specification](https://spec.commonmark.org/0.31.2/) 0.31.2 by
John MacFarlane, licensed under
[CC-BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
`commonmark-0.31.2.json` is unchanged. `blocks.txt` is a modified version, the
examples' text taken apart into the blocks markdown-it-py reads, and is under
CC-BY-SA 4.0 as well. Both are test data only: no binary contains them, and the
published crate leaves them out.

## Test data of markdown-it-py and mdit-py-plugins

The files in `crates/markdown/tests/myst/`, but for `README.md`, `cases.md` and
`options.md`, are test fixtures of the two projects above, under the same
licences. They are unchanged, but for some titles, to which the settings of the
case are added. Some texts in `cases.md` are from those of the second.

`links.txt` and `not_links.txt` in `crates/markdown/tests/linkify/` are the test
fixtures of linkify-it-py 2.2.3, unchanged and under the same licence.

The cases of `tables.md` titled "GFM 4.10 Tables (extension)" are examples of the
[GitHub Flavored Markdown specification](https://github.github.com/gfm/)
0.29-gfm. It is based on the CommonMark specification by John MacFarlane and
licensed under [CC-BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)
too, so these cases are under that licence.

All of these are test data only: no binary contains them, and the published
crate leaves them out.

## Test data of MyST-Parser

The files in `crates/parser/tests/myst/`, but for its `README.md`, are test
fixtures, unchanged but for the cases left out of `syntax_extensions.md`, of
[MyST-Parser](https://github.com/executablebooks/MyST-Parser) 5.2.1 (MIT,
Copyright (c) 2020 ExecutableBookProject). They are test data only: no binary
contains them, and the published crate leaves them out.

## Everything else

The remaining dependencies are listed in each crate's `Cargo.toml` and resolved
in `Cargo.lock`. All are MIT, Apache-2.0, or dual-licensed under both.
