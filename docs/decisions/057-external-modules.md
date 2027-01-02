# 57. Libraries of other modules

## Status

Accepted. This record covers the whole design of issue #631. Implemented so far are the
addresses of pages (#1042), the paths within a module and into another (#1042, #1043),
the list of types that need no prefix, for inventories (#1044), and the namespaces of
labels (#1057) and of all other names but entities (#1058). Each point below that is still to
come names its issue.

## Context

A `rinx_site` could name a library of another repository in `deps`, but no phase agreed
with another on what its documents are called. The parser said `external/extdocs+/a.rst`,
where the file is in the sandbox, and the rules `../extdocs+/a.rst`, its `short_path`. A
toctree in such a library failed, and its pages were written beside the site.

Whatever name they agree on is the address of the page. Bazel's own, `extdocs+`, is not an
API, and becomes `extdocs+1.2` when a second version enters the build.

## Decision

**A library of another module goes into `deps` like a local one, and its documents are pages
of the site.** Two kinds of prefix say where something belongs, and both are the name of the
module by default:

| | Identified by | Example |
|---|---|---|
| Pages and files | module name and path | `extdocs:/other` |
| Labels, terms, domain objects, entities | namespace and name | `extdocs:installation` |

### Addresses

- **A page of another module is at `_external/<module>/<path>.html`.** The directory is
  reserved, as `_images/` is, so a module cannot clash with a directory of the site's own
  repository. A file of a library in a top-level directory of that name is an error, in
  every repository, as each may have a site. Pages of the module whose site is built have no
  prefix, also when it is not the main repository.
- **`<module>` is the name in `module(name = ...)`.** A rule cannot ask for it, so
  `rinx_library` is a small macro that passes `native.module_name()` on.
- **A repository that is no module is an error**, which points to `bazel_dep`. Bazel
  8.7 and 9.2 report an empty name for one added with `use_repo_rule`. For one that a module
  extension creates, they report the module that has the extension. It is told apart by its
  canonical name: that of a module is `<module>+` or `<module>+<version>`, and that of a
  generated repository has more parts. Should Bazel change this format,
  the libraries of other modules fail with the error, rather than get other addresses.
- **Two versions of one module in a site are an error.** Their pages would have the same
  addresses.

### Paths

| Written | Starts at |
|---|---|
| `other` | the document's directory |
| `/other` | the root of the document's own repository |
| `extdocs:/other` | the root of the module `extdocs` |

- This holds for pages, images, downloads and everything the parser reads. A library
  therefore builds the same in its own repository and in a site that includes it, and
  nothing is looked up in two places. A path that climbs above its own repository is refused,
  as one above the main repository is.
- **The root is read from the document's name.** `rinx_ast::repository_root` takes
  `_external/<module>/` from it, and all paths are resolved in that file, so no phase has
  to be told of a root.
- **`ModulePath::parse` alone reads `extdocs:/other`**, in every construct that takes a path.
  It takes a name that Bazel allows for a module, `:` and one `/`. `https://...` has two, a
  drive one letter, and the schemes that are written with one slash (`file:/`, `mailto:`)
  are never a module. What follows the prefix is never passed on as a link: an unknown module
  is reported by its name.
- **It works in both directions**, and a module may name itself. `maindocs:/x` in `extdocs` is
  at the root in a site of `maindocs`, and at `_external/maindocs/x` in one of a third module.
  The path stays in the `.ast` as written. What resolves it is the document's name together
  with `Document::site_module`, the module that has the root (`WrittenIn`).
- **`/_external/extdocs/x` and `/external/extdocs+/x` are refused**, with the path to write.
  The first is an address and the second Bazel's name, and a path that works beside the
  right one would be written.
- **A file of a repository that is no module**, such as an `http_file`, has no name for a path.
  It stays `/external/<Bazel's name>/...`, in the document of any module. What should replace
  this is open.
- **A toctree glob stays in the repository it starts in.** `/**` would otherwise match
  `_external/extdocs/a` in one site and not in another. `extdocs:/**` starts in `extdocs`.

### One name for a library that several sites share

A library is parsed once, whichever sites it is in, so its `.ast` cannot know which module's
site will read it. No single name fits both a site of the main repository, where the page is
`_external/extdocs/a`, and one of `extdocs` itself, where it is `a`.

- **The `.ast` has the name for a site of the main repository.** Nearly every site is one,
  and it needs no further action. The parser is told the main module's name with
  `--site-module`, as the files it reads may be in that module.
- **The repository rule `rules/main_module.bzl` reads that name** from the main
  `MODULE.bazel`, for the libraries of other modules. `native.module_name()` is that of the library's own module, and a module
  extension sees only the modules that use it. Renaming the main module parses all
  libraries again.
- **A site of another repository renames its documents** with a cheap action for each,
  `RinxRenameDocument`, before it indexes them. It changes the module that has the root, the
  document's name, those of the files it includes and the keys of its embedded images. What the author wrote is stored as
  written and resolved later, so nothing else changes, and no later phase knows of two names.
- `rules/project_path.bzl` gives every file its name, for the parser, the site and the
  manifest of the language server alike. Libraries hand on each file with its path and
  the repository it is in, which may be another one than the library's, and the site puts
  them together.

### Messages

- **A message names a file by Bazel's path, `external/extdocs+/a.rst:3:1`.** The project path
  exists nowhere, and this one can be opened from the execution root, or from a checkout
  with a link to the output base's `external`.
- That path is no stable name, so it must not reach the `.ast`, the index or a page. The
  rules pass where each repository is with `--repository`, and the worker puts it in as it
  words a message (`shown_paths.rs`). They pass nothing for a repository whose files are at
  their project paths, so a site without other modules has the same actions as before.
- **What an author wrote stays as written**, such as a toctree entry. As it can look like a
  project path, a finding says which files its message names (`Diagnostic::files`). Only the
  parser's messages are searched for them, as an author in a module does not write its root.
- A generated file is named as if it lay beside its source, as in the main repository.

### Names

Labels, terms, domain objects, options, modules and equations have namespaces (#1057, #1058).
Until #1046 is done, entities are shared by the whole site, as before.

- **Every `rinx_library` has a `namespace`, by default the name of its module.**
  Within it, a name is written as it is, and from outside with the
  namespace in front: `` :ref:`extdocs:installation` ``, or
  `` :external+extdocs:ref:`installation` ``, as for an inventory. The rule is the same for
  local and external libraries. By default a module has one namespace, so nothing changes
  within a project. A library can have its own, such as one per team, and those that set the
  same one share it, also across modules. A namespace and an inventory of one name are an error.
- **Paths do not use the namespace.** `` :external+extdocs:doc:`other` `` means
  `extdocs:/other`, and so takes the name of the module.
- **`unprefixed_types` in `rinx.toml` lists the types that need no prefix from another
  namespace.** An entry is a domain (`py`) or a
  type (`py:class`, `std:label`, `entity:req`); `entity` alone is refused. The list is empty
  by default and applies to namespaces and inventories alike (ADR 023, section 6). An
  entity type in the list has no effect until #1046. Equations are in no inventory and have no
  type, so they always need the prefix.
- A reference searches its own namespace first, then the listed types of the others, then
  those of the inventories. A bare `:any:` finds only the listed types outside its
  namespace. `:numref:` and `:eq:` take the prefix too. `:numref:` works without it if
  `std:label` is listed.
- **No name may be defined twice within what a reference without a prefix can search.** Two
  namespaces may both have a label `installation` unless labels are listed. ADR 039 has every
  case.
- Entity tables, diagrams and `entity-update` see what such a reference sees. As a relation
  states no type, all entity types share one search (#1046).

The index keeps the names by namespace (#1056). `ProjectIndex::names` holds one `DefinedNames`
per namespace, and a merge contests a name within its namespace only. Entities stay in the
unnamed one until #1046. A
reference asks a `NamesView`, the names as seen from one namespace. What lists the names of the
whole site, such as the search, reads each `DefinedNames`.

### How a name is found

- **The library says it, and the `.ast` has it** (`Document::namespace`). A document
  without one, as in a module without a name, a Sphinx project or a plain `rinx parse`, belongs to
  the unnamed namespace, and its `.ast` is as it was. The namespace is the same in every site
  that has the library.
- **One search serves all roles and links** (`resolution::search` in the renderer, over the
  steps of `NamesView::steps`). A family only says how it looks a name up in one step:

  1. The own namespace completely: all tiers of the lookup below, and all types.
  2. All other namespaces together, for the listed types.
  3. The inventories, for the listed types.
  4. What follows the prefix, in the namespace or inventory of that name.

  The prefix is read last, so a name that contains a colon keeps working. An own name comes
  first, and everything of the site before what others publish. The pages the build writes
  (`genindex`) count as own names, behind an own label.
- **The type of what is found decides whether it is listed**, as for an inventory, not the
  role. `:py:class:` finds an exception of another namespace if `py:exception` is listed.
- **`:any:` and Markdown links ask all families in one step** before the next. So an own
  definition of any family wins over a foreign one, and two families in one step are ambiguous.
- **A domain object has tiers**: the name in the scopes around the reference, from the
  inside out, then as the end of a longer name (`.run`). A term has two: as written, then in
  any case. In the own namespace, all tiers come before any other namespace is asked. Otherwise
  an exact match elsewhere would win over a suffix match of its own.
- **The other namespaces are one pool.** Each tier asks all of them before the next. So an
  exact match in any of them wins over a suffix match in any other, and no order between
  namespaces exists. Two matches in one tier are ambiguous, also in two namespaces.
- **The current module or class and the search for a suffix count where no prefix is needed**:
  in the own namespace, and for listed types of the others. So `.run` finds a listed function of another namespace, and
  never one of a type that is not listed. Behind a prefix, or with `:external:`, a name is
  the full name, as for an inventory (#1044). A module cannot know which scope or which
  other names the included one has, and `extdocs:.run` would change its meaning there.
- **`:option:` takes the prefix in front of the program**, `extdocs:git log --all`. The
  current program counts without a prefix only.
- **An equation is found in the own namespace, or behind a prefix.** That holds for `:eq:`,
  `:any:` and Markdown links. `\eqref` finds only a label of its own formula.
- **A prefix may be that of the own namespace.** A module can write its references so that they
  could be moved to another one.
- **`:external:` searches all namespaces but the own one, then the inventories**, and a prefix in
  it does not lead back into the own one. `:external+extdocs:` and `inv:extdocs#x` search that
  alone, which may be the own one.
- **The unnamed namespace has no prefix.** It occurs beside a named one only if the main module
  has no name. From another namespace, `:external:` finds its names, and the message
  says to write that. An equation has no such way, so the message says to give the library a
  namespace.
- **A link with a path, `[](extdocs:/guide.md#setup)`, asks the namespace of the page it
  names**, so it needs no prefix.
- **Content shown on another page**, such as the text of an `entity-update`, finds the names of
  the namespace it is written in.
- **A namespace and an inventory of one name are an error** when the index is built, and
  the language server reports it alike.
- **A message about a missing prefix names what resolves when it is pasted**: the full name
  behind the prefix, or a role where a name alone could mean several things.
- **The module index has every module of the site.** Where two namespaces have a module of one
  name, it and its submodules are shown with the namespace, as in `pkg (extdocs)`. The general index and
  the search name the page of each entry already.
- **`objects.inv` has no namespaces.** A name is listed as it is. If several
  namespaces define it with one type, that is the site's, and the others are listed as
  `extdocs:installation`. Another project writes `site:extdocs:installation`, and Sphinx
  finds that as well. One in the unnamed namespace is left out if the site's own namespace
  has it too, as there is no name for it.
- **The site's namespace is that of its own documents**, those at the root, if they all have the
  same. Otherwise it is the name of its module. So a project with one namespace lists
  bare names, whatever that is called.
- **`inv:` links find labels of a namespace, not its pages.** `inv:extdocs:std:doc#guide`
  finds nothing. A path names a page.
- **Completion offers the names of all namespaces**, the own ones first. What it writes is
  resolved before it is offered, by the search above, and is the shortest spelling that leads
  there: without the prefix only if the type is listed and no other namespace has the name. An own
  name that is contested in this way is offered with the prefix of its own namespace. A name that
  no prefix leads to, of the namespace without a name, is offered only where it resolves.
  A name can be typed with its prefix or without, so the server is asked again with each
  character.
- **A rename changes a label or an equation in its own namespace**, and every use of it in any,
  with a prefix, which stays as it is written, or without. An equal name of another namespace
  stays. The new name has to be free in its namespace, and for a listed type in all. As every
  rename, it is refused if a link would then lead elsewhere, or if a file to change is outside of the
  workspace, as those of another repository are.

## Considered

- *`external/extdocs+/a.html`, Bazel's name.* Least work, but an address that Bazel may
  change.
- *`extdocs/a.html`.* Adding a module could clash with a directory that is there.
- *An attribute for the module's name in paths.* Each library of a module would have to
  repeat it, and two modules could choose the same one. It can be added if repositories
  without a module name need support.
- *The namespace for pages and files, too.* Libraries can share one, so it has no single
  directory to start from, included files and images belong to none, and published addresses
  would change with it.
- *The module's name as the only prefix for names.* Local libraries would be treated
  differently from external ones, and renaming a module would break references to its labels.
- *A namespace's own name hiding a listed one of another.* Deleting it would silently move
  references to the other.
- *The list of types on `rinx_library`.* Uniqueness is a property of the whole site, and one
  clash would be an error for one library and none for another.
- *`/other` from the root of the site.* A library using it would build in one place only.
- *A flag telling the index, the renders and the checks which module's site they are for.*
  Each would have to rename what it reads. One that forgets would fail only in a site of
  another repository, which is rarely built.
- *Replacing `maindocs:/x` by its project path when parsing.* The `.ast` would still have to
  say which module has the root, and messages could not show what the author wrote.
- *Project paths in messages.* They say which module and which path in it, but no editor or
  terminal can open them.
- *Names unique across the whole site, without prefixes.* A label defined both here and in an
  included module would break references in files the site's author does not own.
- *Requiring `deps` for links.* Documentation links in both directions, which Bazel
  rejects as a cycle.

## Consequences

- The command line of a parse names each file the library of another module reads, as none lies
  at its project path. Adding one parses the library again, which a new input does anyway.
- A path such as `img:/a.png` from a directory `img:` is now read as one of a module. So is
  an autolink in Markdown whose scheme is followed by one slash, such as `<tel:/12>`, which
  was an address. `url_schemes` under `[myst]` keeps it one.
- Only a Bazel build has modules. In a project the language server knows no build of, such as
  a Sphinx project, `_external/` and `external/` are directories like any other, and a path
  that names a module is refused (`SiteModule::NoBuild`).
- The manifest for the language server has version 3: paths are project paths, and it locates
  each file that lies elsewhere. The server reads other repositories in the output base, as
  a build removes those it does not need from the execution root.
