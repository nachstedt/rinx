#!/bin/bash
# test_parse_data.sh
# Tests that every file the *parser* reads must be declared in the library's
# `parse_data` attribute — that the declaration is what puts the file in the
# parse action's sandbox, rather than the build merely finding it in the source
# tree.
#
# Five directives read files at parse time, and each is checked here:
#   - `.. csv-table::` with `:file:`   (docs/features/tables/csv_table.rst)
#   - `.. include::`                   (docs/features/structure/includes.rst)
#   - `.. literalinclude::`            (docs/features/code/literalinclude.rst)
#   - `.. uml::` with a file            (docs/features/media/diagrams.rst)
#   - `.. needimport::`                (docs/entities/importing.rst)
#
# The last one lives in a different package, which is why the BUILD file to
# edit is a parameter rather than a constant: `entities.toml` is a parse-time
# input too, so the entity documents have a library of their own.
#
# From a Markdown page the same files must be declared, which
# examples/team_b/checks/index.md checks for the first three.
#
# A file a rule generates is declared alike and read through each of them,
# although it lies below `bazel-out/` rather than at the path the document
# names. So is a document in `srcs`, whose own paths resolve from its path in
# the workspace (docs/features/structure/generated/catalog.rst).

set -euo pipefail

# Resolved from PATH rather than hardcoded, so the script runs wherever bazel
# is installed; override with BAZEL=... to pin a specific one.
BAZEL=${BAZEL:-bazel}

ROOT_BUILD=docs/features/BUILD.bazel
ENTITY_BUILD=docs/entities/BUILD.bazel
CSV_DOC=docs/features/tables/csv_table.rst
INCLUDE_DOC=docs/features/structure/includes.rst
LITERAL_DOC=docs/features/code/literalinclude.rst
DIAGRAM_DOC=docs/features/media/diagrams.rst
IMPORT_DOC=docs/entities/importing.rst
MARKDOWN_BUILD=examples/team_b/checks/BUILD.bazel
MARKDOWN_DOC=examples/team_b/checks/index.md

# Every file this run has copied aside, so a failure at any point puts the
# working tree back exactly as it found it.
EDITED=("$ROOT_BUILD" "$ENTITY_BUILD" "$CSV_DOC" "$INCLUDE_DOC" "$LITERAL_DOC" "$DIAGRAM_DOC" "$IMPORT_DOC"
    "$MARKDOWN_BUILD" "$MARKDOWN_DOC")

restore() {
    for f in "${EDITED[@]}"; do
        if [ -f "$f.bak" ]; then mv "$f.bak" "$f"; fi
        rm -f "$f.tmp"
    done
}
trap restore EXIT

# Bazel does not invalidate an action when an input is merely *removed* — the
# incremental check only verifies that the inputs still present are unchanged.
# Editing the document itself changes a digest Bazel does check, which forces
# the parse action to re-run so the missing file is actually observed.
force_reparse() {
    printf '\n.. This comment exists only to force a re-parse; see tests/test_parse_data.sh\n' >> "$1"
}

# Drops one `parse_data` entry from `build_file`, forces the document that
# reads it to re-parse, and asserts the build fails.
expect_failure_without() {
    local build_file="$1" entry="$2" doc="$3" label="$4"
    echo "=== Testing undeclared $label ==="
    cp "$build_file" "$build_file.bak"
    cp "$doc" "$doc.bak"

    # Removes the entry from whatever list holds it, whether the list is
    # written one item per line or inline — a single-element `parse_data` is
    # spelled `["needs.json"]`, with no trailing comma to anchor on. Comment
    # lines are skipped: they name these paths too, and leaving them in place
    # is what keeps the diff honest.
    sed -i.tmp -E "/^[[:space:]]*#/! s|\"$entry\",?[[:space:]]*||" "$build_file"
    # Compared against the copy rather than grepped for, since the surrounding
    # comments would match a grep and a test that removed nothing would then
    # prove nothing.
    if cmp -s "$build_file" "$build_file.bak"; then
        echo "ERROR: failed to remove '$entry' from $build_file; the test would not prove anything."
        exit 1
    fi
    force_reparse "$doc"

    if $BAZEL build //docs:site > /dev/null 2>&1; then
        echo "ERROR: Build succeeded but should have FAILED with $entry undeclared."
        exit 1
    fi
    echo "SUCCESS: Build failed as expected for undeclared $label."

    restore
}

echo "=== Testing correctly declared parse_data ==="
if $BAZEL build //docs:site > /dev/null 2>&1; then
    echo "SUCCESS: Valid build succeeded."
else
    echo "ERROR: Valid build failed unexpectedly."
    exit 1
fi

expect_on_page() {
    local page="$1" text="$2"
    if ! grep -qF "$text" "$SITE_OUT/$page"; then
        echo "ERROR: $page does not show '$text'."
        exit 1
    fi
}

echo "=== Testing generated parse_data is read ==="
SITE_OUT=$(dirname "$($BAZEL cquery --output=files //docs:site 2>/dev/null | grep '/docs/features/index\.html$')")
expect_on_page tables/csv_table.html "Quince"
expect_on_page structure/includes.html "This note was <em>generated</em> in another package."
expect_on_page code/literalinclude.html "Quince, Golden"
if grep -l "bazel-out" "$SITE_OUT/tables/csv_table.html" "$SITE_OUT/structure/includes.html" \
    "$SITE_OUT/code/literalinclude.html"; then
    echo "ERROR: the pages above name the output directory."
    exit 1
fi
echo "SUCCESS: The generated files' text is in the pages."

echo "=== Testing a diagram file whose diagram has a name is drawn ==="
if ! grep -q "^@startuml ." docs/features/shared/pressing.puml; then
    echo "ERROR: the diagram of docs/features/shared/pressing.puml has no name; the test would not prove anything."
    exit 1
fi
if ! grep -lq "Press them" "$SITE_OUT"/../../_images/*.svg; then
    echo "ERROR: no picture of the site shows the diagram of docs/features/shared/pressing.puml."
    exit 1
fi
echo "SUCCESS: The picture is in the site."

echo "=== Testing a generated document is named by its path in the workspace ==="
expect_on_page structure/generated/catalog.html "This catalog lists 3 fruits."
expect_on_page structure/generated/catalog.html "<p>Plum</p>"
expect_on_page structure/generated/catalog.html "The catalog is <em>updated</em> every season."
expect_on_page structure/generated/catalog.html 'src="../../../../_images/docs/features/structure/generated/fruit.svg"'
expect_on_page structure/generated/catalog.html '<a href="tasting.html">Tasting notes</a>'
expect_on_page structure/generated/index.html '<a href="catalog.html">Fruit catalog</a>'
expect_on_page structure/generated/index.html 'href="catalog.html"><span class="doc">Fruit catalog</span>'
if grep -l "bazel-out" "$SITE_OUT"/structure/generated/*.html bazel-bin/docs/features/structure/generated/catalog.ast \
    bazel-bin/docs/site.project.index; then
    echo "ERROR: the files above name the output directory."
    exit 1
fi
echo "SUCCESS: The generated document links and is linked like any other."

expect_failure_without "$ROOT_BUILD"   "data/fruits.csv"       "$CSV_DOC"     "csv-table :file:"
expect_failure_without "$ROOT_BUILD"   "shared/picking_rules.rst" "$INCLUDE_DOC" "include source"
expect_failure_without "$ROOT_BUILD"   "shared/press.py"       "$LITERAL_DOC" "literalinclude source"
expect_failure_without "$ROOT_BUILD"   "shared/pressing.puml"  "$DIAGRAM_DOC" "uml file"
expect_failure_without "$ROOT_BUILD"   "//docs/features/structure/generated:generated_note.rst" "$INCLUDE_DOC" "generated include source"
expect_failure_without "$ENTITY_BUILD" "needs.json"            "$IMPORT_DOC"  "needimport source"

echo "=== Testing undeclared files a Markdown page reads ==="
# All at once: one parse names every file it could not read.
cp "$MARKDOWN_BUILD" "$MARKDOWN_BUILD.bak"
cp "$MARKDOWN_DOC" "$MARKDOWN_DOC.bak"
sed -i.tmp -E '/^        "(limits\.csv|load\.py|on_call\.md)",$/d' "$MARKDOWN_BUILD"
printf '\n%% This comment exists only to force a re-parse; see tests/test_parse_data.sh\n' >> "$MARKDOWN_DOC"
if OUTPUT=$($BAZEL build //examples/team_b/checks:docs 2>&1); then
    echo "ERROR: Build succeeded but should have FAILED with the files of $MARKDOWN_DOC undeclared."
    exit 1
fi
for file in limits.csv load.py on_call.md; do
    if ! grep -q "index.md: cannot read 'examples/team_b/checks/$file'" <<< "$OUTPUT"; then
        echo "ERROR: the build does not name $file:"
        echo "$OUTPUT" | tail -20
        exit 1
    fi
done
echo "SUCCESS: Build failed as expected, naming each file."
restore

echo "=== All parse_data cases behaved correctly ==="
exit 0
