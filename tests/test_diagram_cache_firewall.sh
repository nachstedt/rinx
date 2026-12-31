#!/bin/bash
# test_diagram_cache_firewall.sh
# The most important test of the diagram pipeline's move behind the index.
#
# Diagrams are expanded and compiled at the *site* level, because a templated
# one asks questions only the project index can answer. That puts the index in
# every expansion's inputs, so any edit anywhere in the project re-runs every
# expansion. What must NOT happen is a JVM starting for each of them: the
# expander is deterministic, so a document whose diagrams did not change
# produces byte-identical .puml files, leaving the PlantUMLCompile action key
# unchanged and its result cached.
#
# This asserts both halves: an edit elsewhere must NOT recompile a diagram, and
# an edit to the diagram's own source MUST. A *generated* picture adds a third
# case with no equivalent for a written one: a `.. entity-flow::` has no source
# of its own, so what must recompile it is an edit to the entity graph it draws
# — in a document it never mentions.

set -euo pipefail

BAZEL=${BAZEL:-bazel}
# The document holding the diagrams, and one in a *different* library, so the
# "edit elsewhere" half is a genuine cross-document edit rather than a
# same-document one the .ast would absorb anyway.
DIAGRAM_DOC=examples/team_a/index.rst
OTHER_DOC=examples/team_b/index.rst
# The same in Markdown.
MARKDOWN_DIAGRAM_DOC=examples/team_b/checks/index.md
MARKDOWN_OTHER_DOC=examples/team_b/maintenance.md
# A document declaring entities a flowchart draws, in yet another library.
ENTITY_DOC=docs/entities/writing.rst
# A diagram in a file, which docs/features/media/diagrams.rst names.
DIAGRAM_FILE=docs/features/shared/pressing.puml
TARGET=//examples:site

DOCS=("$DIAGRAM_DOC" "$OTHER_DOC" "$MARKDOWN_DIAGRAM_DOC" "$MARKDOWN_OTHER_DOC" "$ENTITY_DOC"
    "$DIAGRAM_FILE")
set_aside() {
    for doc in "${DOCS[@]}"; do cp "$doc" "$doc.bak"; done
}
restore() {
    for doc in "${DOCS[@]}"; do mv "$doc.bak" "$doc"; done
}
set_aside
trap restore EXIT

# Warm the cache so the baseline is a known-built state.
$BAZEL build "$TARGET" > /dev/null 2>&1

# Builds and reports whether PlantUML ran, leaving in $build_output for what, keeping a build failure
# distinguishable from a cache miss: under `pipefail` a failed build and a
# genuine miss would both make a piped `grep` non-zero, so the caller would
# blame the firewall for either.
#
# `-s` prints every action whose key changed. An unchanged one is skipped by the
# local action cache and is not printed; one whose result a disk or remote cache
# supplies still is. That is the question a firewall asks — did the key change —
# independent of what an earlier run left in a cache (CI restores a disk cache).
plantuml_ran() {
    if ! build_output=$($BAZEL build -s "$TARGET" 2>&1); then
        echo "ERROR: 'bazel build $TARGET' failed. That says nothing about the"
        echo "       cache firewall — fix the failure below first."
        echo "$build_output" | tail -20
        exit 1
    fi
    grep -q "SUBCOMMAND.*PlantUMLCompile\|action 'Generating diagrams" <<<"$build_output"
}

echo "=== Testing that an edit in another document does NOT recompile diagrams ==="
printf '\nAn added paragraph, in a document with no diagrams.\n' >> "$OTHER_DOC"
printf '\nAn added *paragraph*, in a document with no diagrams.\n' >> "$MARKDOWN_OTHER_DOC"
# And one beside a diagram, which its picture has nothing to do with.
printf '\nAn added *paragraph*, below the diagram.\n' >> "$MARKDOWN_DIAGRAM_DOC"

if plantuml_ran; then
    echo "ERROR: PlantUML re-ran after an edit to an unrelated document."
    echo "       Every expansion re-runs by design — the index is an input —"
    echo "       but the .puml bytes must be identical, so nothing downstream"
    echo "       should have re-run. Something non-deterministic or"
    echo "       document-dependent has leaked into crates/uml's expander."
    exit 1
else
    echo "SUCCESS: The compiled diagrams were reused; no JVM started."
fi

echo "=== Testing that editing a diagram DOES recompile it ==="
restore
set_aside
# `Alice -> Bob` appears in the first diagram; changing it changes the text
# that gets compiled, and so the hash the SVG is named by.
sed -i 's/Alice -> Bob: Auth Request/Alice -> Bob: Authentication Request/' "$DIAGRAM_DOC"
sed -i 's/^Team -> Mail: test mail$/Team -> Mail: another test mail/' "$MARKDOWN_DIAGRAM_DOC"

if ! plantuml_ran; then
    echo "ERROR: The diagrams were not recompiled even though their sources changed."
    echo "       Their pages now point at SVGs nothing produced."
    exit 1
fi
for page in team_a/index team_b/checks/index; do
    if ! grep -q "^SUBCOMMAND.*Generating diagrams for examples/$page" <<<"$build_output"; then
        echo "ERROR: The diagram of $page was not recompiled even though its source changed."
        exit 1
    fi
done
echo "SUCCESS: PlantUML re-ran after the sources of the diagrams changed."

echo "=== Testing that editing an entity a flowchart draws, or a diagram's file, DOES recompile it ==="
restore
TARGET=//docs:site
$BAZEL build "$TARGET" > /dev/null 2>&1
set_aside
# The flowchart in docs/entities/flowcharts.rst draws this requirement's
# title, and that document does not mention this one at all — the picture is
# derived from the project index, which is exactly what has to be caught here.
sed -i 's/^\( *\.\. req::\) The press stops when its lid is opened$/\1 The press halts when its lid is opened/' "$ENTITY_DOC"
sed -i 's/^:Press them;$/:Press them twice;/' "$DIAGRAM_FILE"

if ! plantuml_ran; then
    echo "ERROR: No diagram was recompiled even though what two of them draw changed."
    exit 1
fi
for page in entities/flowcharts features/media/diagrams; do
    if ! grep -q "^SUBCOMMAND.*Generating diagrams for docs/$page" <<<"$build_output"; then
        echo "ERROR: The diagram of $page was not recompiled even though what it draws changed."
        echo "       Its page now points at an SVG showing the old one."
        exit 1
    fi
done
echo "SUCCESS: PlantUML re-ran after the entity graph and the file changed."

exit 0
