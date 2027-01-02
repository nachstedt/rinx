# 39. A definition claimed twice defines nothing

## Status

Accepted.

## Context

Several documents can define the same name: a label, a glossary term, an
equation label, a domain object, an entity id. Sphinx warns ("duplicate
label %s, other instance in %s", "duplicate object description of %s, other
instance in %s, use :no-index: for one of them") and keeps whichever
definition it read **last**. Until now rinx did the same without the
warning for most of these: `ProjectIndex::merge` extended its maps, so the
last document merged won, and only entity ids and glossary terms were
reported — as "the latter definition wins".

"Last" is the order of the index action's `--inputs`, or of the documents an
editor happens to have analysed. The language server (ADR-038, roadmap #4)
folds a per-document map in whatever order edits arrive, so the same project
would resolve a reference to one definition in the build and to the other in
the editor. A result must not depend on the order its inputs arrive in.

Measured before the change, CPython's docs held 33 domain objects described in
two documents and one external hyperlink name with different URLs per page.
All of them were artefacts of other bugs — `:noindex:` ignored (#259), wrapped
signatures split into junk names, external targets indexed project-wide
(#261) — and are gone; neither benchmark corpus defines anything twice now.

## Decision

1. **A name claimed by two or more documents defines nothing.** The merge
   removes it from its family's map and records every claimant in
   `DefinedNames::ambiguous_definitions` (`rinx_index::AmbiguousDefinitions`),
   one map per family, since each family is its own namespace. The merge rule
   is a union of claimants per key — commutative and associative — so any
   order of documents gives a byte-identical index. A definition from the
   document already holding the key *replaces* it: that is a fresh analysis
   of the same document (the live preview), not a second claimant. A domain
   object is keyed by name and object type, so a function and a class of one
   name do not contest each other, and neither do two glossary terms that
   differ in case (ADR 051).
2. **Every claimant is warned, each naming the others**, under a code naming
   the construct: `target.duplicate-name`, `glossary.duplicate-term`,
   `object.duplicate-description` (advising `:no-index:`, as Sphinx does),
   `math.duplicate-label` and `entity.duplicate-id`. A contested entity id
   also contests its `:ref:` target and is reported once, as the entity.
   The warnings have no position: what is wrong is the existence of another
   definition, in another file.
3. **A reference to a contested name is `link.ambiguous-target`**, naming the
   claimants, from every role that resolves through these families (`:ref:`,
   `:term:`, `:eq:`, `:numref:`, domain roles, `:option:`, entity roles,
   `:any:`). It is never looked up in another site's inventory instead: this
   site does define the name, twice, and linking elsewhere would hide that.
4. **A named reference (`name_`) still reaches its own document's label**
   when another document defines the label too. It resolves within its
   document only, as in docutils (#261), so the clash is not its
   concern.
5. **A name is defined twice within what a reference without a prefix can search**
   (#1057, #1058). Names belong to the namespace of their document (ADR 057). So the rule of
   point 1 holds within a namespace, where the merge applies it. If `unprefixed_types` lists
   the type of the name, it holds for the whole site as well, and a name that two namespaces
   define is contested too. The index decides that as it is asked (`SearchStep`), so the
   merge still depends on no order and on no setting.

   Names are contested as follows. `a` and `b` define the name `x`, and `c` does not:

   | Its type | Defined in | From `a`, `x` | From `b`, `x` | From `c`, `x` | `a:x` | `b:x` | Warned |
   |---|---|---|---|---|---|---|---|
   | not listed | `a` and `b` once | `a`'s | `b`'s | needs a prefix; the message names both | `a`'s | `b`'s | none |
   | not listed | `a` twice, `b` once | ambiguous | `b`'s | needs a prefix; the message names `b:x` | ambiguous | `b`'s | both of `a` |
   | listed | `a` and `b` once | ambiguous | ambiguous | ambiguous | `a`'s | `b`'s | all |
   | listed | `a` twice, `b` once | ambiguous | ambiguous | ambiguous | ambiguous | `b`'s | all |
   | listed | `a` once | `a`'s | `a`'s | `a`'s | `a`'s | broken | none |

   - **This is one rule for all families**: labels, terms, domain objects, options and
     equations. Each name counts with its type, such as `std:term` or `py:function`. So a
     function of `a` and a class of `b` do not contest each other. A role that accepts both
     takes the type it prefers, as within one namespace, and `:any:` is ambiguous. An equation has no type to list, so
     two namespaces never contest one.
   - **An own name does not hide a listed one of another namespace.** Otherwise, deleting it
     would silently move references to the other.
   - **The warning names all other definitions.** Where only the list makes them clash, it
     names the list, and says what to do about the definitions (rename one, or `:no-index:` for
     an object) or to write the prefix and not list the type.
   - **`:external:` finds several as ambiguous**, too, whatever is listed. It never chooses
     between namespaces. Only inventories have an order, which the author wrote.
   - Entities are still one family for the whole site, until #1046. The label of an entity belongs to its document's namespace already. So two
     namespaces can have the label `REQ_1`, but if it is that of an entity in both, the id is
     contested. Roles of the entity then find none, while `:ref:` still finds the
     own one by its label, which then shows the id, as there is no record with a title.
6. **The accumulated lists are put in document order** after the fold:
   general-index entries by document (each document's own in written order),
   redirects sorted. They were the remaining input-order dependence in the
   index.

## Consequences

- The build and the language server agree on every resolution, whatever
  order documents arrive in; the server's per-document fold can be checked
  against `build_project_index` byte for byte.
- A project that relied on "last wins" now gets warnings and broken links
  where Sphinx linked silently to one definition. That is deliberate: the
  author is told which documents to settle between.
- The serialized index gains a field only when something is contested.
- Within one document, an explicit target name defined twice defines
  nothing either (#260). `rinx_ast::duplicate_explicit_targets` decides which
  names that is for every phase — a label, an inline target, a `:name:`, an
  entity id, an external target and an embedded `` `text <url>`_ `` share docutils' one
  namespace, and one URL repeated under one name is no clash. The parse
  reports `target.duplicate-name` at each later definition, where the
  editor shows it; the analysis records the name as contested with its
  document the one claimant, so `:ref:` reports `link.ambiguous-target` as for
  a cross-document clash, and the index phase does not warn a second time.
  The renderer writes the name's anchor `id` once.
  A label chained to the target below it (`.. _a:` above `.. _b: url`) is
  compared as the label it is written as, before it takes that destination, as
  in docutils: giving `a` the same URL elsewhere is a clash. An alias of one of
  the document's own places is a `:ref:` target, as in Sphinx, so two documents
  defining one contest it like any label.
- So do a glossary term, an equation label, a domain object and an entity id
  defined twice in one document (#479). The indexing walk records every
  definition under the key the index names it by (`DefinitionSpans`), after
  scope qualification and `:no-index:`, and a key recorded twice is
  contested by its document alone. Several signatures of one name in one
  directive are one definition, as in Sphinx's `ObjectDescription.run`. A
  domain object's key needs `rinx_scope`, which the parser may not depend on.
  So the warnings, at each later definition under the family's code, come
  from `rinx_analyzer::report_duplicate_definitions`, which `rinx parse` and
  the language server both call with the parse's source map. The index
  phase warns only about a name several documents claim. A later definition
  renders without the anchor `id`, except that an entity type's template gets
  a numbered one (`entity-REQ_001-1`, as docutils numbers a taken id): it may
  write `id="{{ anchor }}"` and links to it unconditionally, so an empty value
  would leave the page invalid.

## Alternatives considered

- **Keep Sphinx's last-wins.** Rejected: "last" is an accident of input
  order, and the editor and the build would disagree.
- **First-wins in path order.** Deterministic, but arbitrary: a rename of an
  unrelated file could move a link, and the author is not told.
- **Resolve to the definition nearest the referencing document.** No rule
  for "nearest" survives a large project, and it still hides the clash.
