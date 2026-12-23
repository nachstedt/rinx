# 51. Domain object names keep their case

## Status

Accepted.

## Context

Domain objects (`py`, `c` and `.. option::`) were keyed in `ProjectIndex` by
`TargetName`, the type of a reST label, which folds case and whitespace. That
is right for a label or a glossary term, which docutils and Sphinx match
case-insensitively. It is wrong for a domain object: Sphinx keys
`PythonDomain.objects`, the C symbol tree and `StandardDomain.progoptions`
case-sensitively.

On the CPython docs, folding merged distinct objects. `.. c:macro::
PyObject_MALLOC` and `.. c:function:: PyObject_Malloc` (and their `FREE` and
`REALLOC` siblings) shared one key, and so did the options `python -X` and
`python -x`. ADR 023 had kept each key's spelling in a side map,
`domain_object_spellings`, so the written `objects.inv` could publish
`pkg.Greeter` and not `pkg.greeter`. But that map holds one spelling per key,
so one of two folded objects was published under the other's name, chosen by
the order the index merge saw them in. Folding caused three further problems:

- Two objects of one type differing only in case (`-X` and `-x`) became one
  definition, or a duplicate description when two documents wrote them.
- Anchors were built from the folded key, so both options rendered
  `id="std:cmdoption:-x"`.
- References resolved case-insensitively, where Sphinx's would not.

## Decision

1. **A domain object's name is an `ObjectName`**, a type of its own that keeps
   the name exactly as written. `domain_objects`, `modules`,
   `ambiguous_definitions.domain_objects` and `DefinitionKey::Object` are keyed
   by it. Because the spelling is now the key, `domain_object_spellings` is
   removed. Labels and equations stay `TargetName`s.
2. **Anchors keep the name's case.** `domain_object_anchor` replaces
   `build_domain_object_key` and returns `py:class:pkg.Greeter`, not
   `py:class:pkg.greeter`. The definition, every link, the general index, the
   module index and the inventory share it.
3. **References match case exactly**, as in Sphinx, and so does the
   dot-prefixed suffix search.
4. **A reference that misses only by case is told the spelling.**
   `link.broken-object` and `link.broken-option` end with "did you mean
   'PyObject_Malloc'?" when an object of a type the role accepts is spelled
   like the target except for case. The search tries the exact tiers in
   resolution order (not the suffix search). Only the renderer derives the
   case-folded view, after a miss, like the suffix index. It never resolves
   the reference.
5. **The module index sorts by the case-folded name**, which is the order of
   Sphinx's `sorted(..., key=str.lower)`. Two names that differ only in case
   keep their exact order between them.

6. **A glossary term keeps its case too, and is still found without it.** Its
   name is a `TermName`. Sphinx lists it in `objects.inv` as written, at an
   `id` that keeps the case (`GIL`, `#term-GIL`), and resolves a `:term:` by
   the exact spelling first, then case-insensitively.
   `ProjectIndex::find_term` is that search, for every caller. Where several
   terms match only without case, it picks none (ADR 039); Sphinx takes the
   last one read. The `id` is recorded in the index, since Sphinx numbers one
   another term of the page has (`C` and `C++`) and one without any usable
   character (`>>>`). An inventory's labels and terms are searched the same
   way, but there the first listed wins, as in intersphinx: the author cannot
   mend another site.

## Consequences

- Names that differ only in case are distinct objects, each with its own
  anchor and inventory entry. The index no longer depends on merge order for
  a spelling.
- A hand-written link to an old lowercase fragment
  (`api.html#py:class:pkg.greeter`) no longer reaches its object. Links built
  from an inventory get the new fragment.
- A reference that relied on case folding becomes a broken link. Its
  diagnostic names the fix.

## Alternatives considered

- **Keep folding, and keep one spelling per object type.** This fixes the
  inventory for the CPython pair, whose two names have different types. It
  still merges `-X` and `-x`, still gives them one anchor, and still resolves
  references Sphinx would not.
- **Resolve exactly, then fall back to a case-insensitive match.** This links
  something Sphinx refuses, and with two candidates it would have to choose
  one. The hint gives the author the same information without guessing.
