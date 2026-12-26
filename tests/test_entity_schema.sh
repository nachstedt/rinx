#!/bin/bash
# test_entity_schema.sh
# Tests that the `entity_schema` attribute is load-bearing on both rules.
#
# Two directions, because the schema reaches two different phases:
#
#   1. Removing it from `rinx_library` must make `.. req::` an unknown
#      directive again — the parser recognises an entity only through the
#      schema. The example site sets `strict_links`, so the references to those
#      entities then fail the build outright rather than degrading quietly.
#   2. Removing it from `rinx_site` while the library still declares it
#      must be *reported*, not silently accepted: the documents were parsed
#      against a vocabulary the index is not using, which is what
#      `entity.schema-mismatch` exists to catch.

set -euo pipefail

# Resolved from PATH rather than hardcoded, so the script runs wherever bazel
# is installed; override with BAZEL=... to pin a specific one.
BAZEL=${BAZEL:-bazel}

SITE_BUILD=docs/BUILD.bazel
LIB_BUILD=docs/entities/BUILD.bazel
DOC=docs/entities/writing.rst

# The same for entities in Markdown, on the example site.
MARKDOWN_SITE_BUILD=examples/BUILD.bazel
MARKDOWN_LIB_BUILD=examples/team_b/checks/BUILD.bazel
MARKDOWN_DOC=examples/team_b/checks/index.md

restore() {
    for f in "$SITE_BUILD" "$LIB_BUILD" "$DOC" "$MARKDOWN_SITE_BUILD" "$MARKDOWN_LIB_BUILD" "$MARKDOWN_DOC"; do
        if [ -f "$f.bak" ]; then mv "$f.bak" "$f"; fi
        rm -f "$f.tmp"
    done
}
trap restore EXIT

# Bazel does not invalidate an action when an input is merely *removed* — the
# incremental check only verifies that the inputs still present are unchanged.
# Editing the document itself changes a digest Bazel does check, which forces
# the parse action to re-run so the missing schema is actually observed.
force_reparse() {
    printf '\n.. This comment exists only to force a re-parse; see tests/test_entity_schema.sh\n' >> "$1"
}

echo "=== Baseline: the site builds and renders the entities ==="
"$BAZEL" build //docs:site //examples:site > /dev/null 2>&1
BIN=$("$BAZEL" info bazel-bin)
if ! grep -q 'class="entity entity-req"' "$BIN/docs/site_site_out/docs/entities/writing.html" ||
    ! grep -q 'class="entity entity-check"' "$BIN/examples/site_site_out/examples/team_b/checks/index.html"; then
    echo "FAIL: baseline site does not render an entity"
    exit 1
fi
echo "PASS: entities render when the schema is declared"

echo
echo "=== 1. Dropping entity_schema from the library ==="
cp "$LIB_BUILD" "$LIB_BUILD.bak"
cp "$DOC" "$DOC.bak"
grep -v 'entity_schema = "entities.toml",' "$LIB_BUILD" > "$LIB_BUILD.tmp"
mv "$LIB_BUILD.tmp" "$LIB_BUILD"
force_reparse "$DOC"
cp "$MARKDOWN_LIB_BUILD" "$MARKDOWN_LIB_BUILD.bak"
cp "$MARKDOWN_DOC" "$MARKDOWN_DOC.bak"
sed -i.tmp '/^    entity_schema = "entities.toml",$/d' "$MARKDOWN_LIB_BUILD"
printf '\n%% As above.\n' >> "$MARKDOWN_DOC"

# Without the vocabulary the entities are never defined, so every reference to
# one dangles — and the example site's `strict_links` turns that into a build
# failure rather than a quiet gap in the page.
#
# `--keep_going` because this asserts on a diagnostic from *one* render action
# while several fail: without it Bazel stops at whichever failed first, and
# which one that is depends on the cache and on scheduling.
#
# The page in Markdown refers to its own entities only, by a role of the schema.
OUTPUT=$("$BAZEL" build --keep_going //docs:site //examples:site 2>&1 || true)
if ! echo "$OUTPUT" | grep -q "entity.unknown-target" ||
    ! echo "$OUTPUT" | grep -q "checks/index.md:[0-9:]* directive.unknown: .*'check'"; then
    echo "FAIL: dropping a library's entity_schema did not break its entities"
    echo "$OUTPUT" | tail -20
    exit 1
fi
echo "PASS: without the library's entity_schema, the entities are not recognised"

restore

echo
echo "=== 2. Dropping entity_schema from the site ==="
cp "$SITE_BUILD" "$SITE_BUILD.bak"
grep -v 'entity_schema = "//docs/entities:entities.toml",' "$SITE_BUILD" > "$SITE_BUILD.tmp"
mv "$SITE_BUILD.tmp" "$SITE_BUILD"
cp "$MARKDOWN_SITE_BUILD" "$MARKDOWN_SITE_BUILD.bak"
sed -i.tmp '/^    entity_schema = "/d' "$MARKDOWN_SITE_BUILD"

# The index action re-runs because its own arguments changed, so no forced
# edit is needed here.
OUTPUT=$("$BAZEL" build --keep_going //docs:site //examples:site 2>&1 || true)
if ! echo "$OUTPUT" | grep -q "entities/writing.rst: entity.schema-mismatch" ||
    ! echo "$OUTPUT" | grep -q "checks/index.md: entity.schema-mismatch"; then
    echo "FAIL: a site indexed documents parsed against another schema without saying so"
    echo "$OUTPUT" | tail -20
    exit 1
fi
echo "PASS: a schema the site does not share is reported as entity.schema-mismatch"

restore

echo
echo "=== Restoring and rebuilding ==="
"$BAZEL" build //docs:site //examples:site > /dev/null 2>&1
echo "PASS: the sites build again"
echo
echo "All entity_schema tests passed."
