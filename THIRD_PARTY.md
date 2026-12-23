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
every site that has a search index**, in its `_search/` directory:
`pagefind.js`, `pagefind-worker.js` and the WebAssembly modules
(`wasm.*.pagefind`). These are Pagefind's (MIT, "Copyright 2022 Pagefind") and
contain code of others, chiefly:

- [`fflate`](https://github.com/101arrowz/fflate) (MIT, "Copyright (c) 2020
  Arjun Barrett"), in both scripts;
- the [Snowball](https://snowballstem.org/) stemmers, as `pagefind_stem`
  (MIT and BSD-3-Clause), and [`minicbor`](https://crates.io/crates/minicbor)
  (Blue Oak Model License 1.0.0), in the WebAssembly modules.

Those licences ask for their notices to accompany copies, and the files
Pagefind writes contain none. Whoever publishes a site with a search index may
want to reproduce them.

The remaining files (`index/`, `fragment/`, `*.pf_meta`, `pagefind-entry.json`)
are data derived from the site's own pages.

## Everything else

The remaining dependencies are listed in each crate's `Cargo.toml` and resolved
in `Cargo.lock`. All are MIT, Apache-2.0, or dual-licensed under both.
