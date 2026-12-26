#!/bin/bash
# test_jinja.sh
# Tests the two halves of the opt-in Jinja pass on a `rinx_library`:
#
#   1. A template an `{% include %}` names must be declared in `parse_data`,
#      exactly like every other file the parser reads. Undeclared, it is absent
#      from the sandbox and the build fails rather than shipping a page with
#      its shared header silently missing.
#   2. Without `jinja = True`, the same sources are parsed exactly as written —
#      the markup renders as the text it literally is, and nothing is read.
#      This is what keeps the feature from changing any other library.

set -euo pipefail

# Resolved from PATH rather than hardcoded, so the script runs wherever bazel
# is installed; override with BAZEL=... to pin a specific one.
BAZEL=${BAZEL:-bazel}

BUILD_FILE=docs/features/structure/jinja/BUILD.bazel
DOC=docs/features/structure/jinja/index.rst
PAGE=bazel-bin/docs/site_site_out/docs/features/structure/jinja/index.html

# The same of a Markdown page.
MARKDOWN_BUILD=examples/team_b/checks/BUILD.bazel
MARKDOWN_DOC=examples/team_b/checks/index.md
# A page of another team that links to what the template writes.
LINKING_DOC=examples/team_c/metrics.md
MARKDOWN_PAGE=bazel-bin/examples/site_site_out/examples/team_b/checks/index.html

restore() {
    for f in "$BUILD_FILE" "$DOC" "$MARKDOWN_BUILD" "$MARKDOWN_DOC" "$LINKING_DOC"; do
        if [ -f "$f.bak" ]; then mv "$f.bak" "$f"; fi
    done
    rm -f "$BUILD_FILE.tmp" "$DOC.tmp" "$MARKDOWN_BUILD.tmp"
}
trap restore EXIT

# Bazel does not invalidate an action when an input is merely *removed* — the
# incremental check only verifies that the inputs still present are unchanged.
# Editing the document itself changes a digest Bazel does check, which forces
# the parse action to re-run so the missing file is actually observed.
force_reparse() {
    printf '\n.. This comment exists only to force a re-parse; see tests/test_jinja.sh\n' >> "$1"
}
force_reparse_markdown() {
    printf '\n%% As above.\n' >> "$1"
}

# Puts copies of the files a case edits aside, for `restore`.
set_aside() {
    for f in "$BUILD_FILE" "$DOC" "$MARKDOWN_BUILD" "$MARKDOWN_DOC" "$LINKING_DOC"; do cp "$f" "$f.bak"; done
}

echo "=== Testing a correctly declared template ==="
if $BAZEL build //docs:site //examples:site > /dev/null 2>&1; then
    echo "SUCCESS: Valid build succeeded."
else
    echo "ERROR: Valid build failed unexpectedly."
    exit 1
fi

if ! grep -q "harvest of 2031" "$PAGE"; then
    echo "ERROR: the shared header was not rendered into $PAGE."
    exit 1
fi
if ! grep -q "The machines are in room <em>B 12</em>" "$MARKDOWN_PAGE"; then
    echo "ERROR: the shared header was not rendered into $MARKDOWN_PAGE."
    exit 1
fi
echo "SUCCESS: the shared headers reached the pages."

echo "=== Testing an undeclared template ==="
set_aside
sed -i.tmp '\|parse_data = \["_templates/box.rst"\],|d' "$BUILD_FILE"
sed -i.tmp '/"_templates\/head.md",/d' "$MARKDOWN_BUILD"
if grep -q "parse_data = " "$BUILD_FILE" || grep -q "_templates" "$MARKDOWN_BUILD"; then
    echo "ERROR: failed to remove the templates from parse_data; the test would not prove anything."
    exit 1
fi
force_reparse "$DOC"
force_reparse_markdown "$MARKDOWN_DOC"

if OUTPUT=$($BAZEL build --keep_going //docs:site //examples:site 2>&1); then
    echo "ERROR: Build succeeded but should have FAILED with the template undeclared."
    exit 1
fi
for name in structure/jinja/index.rst team_b/checks/index.md; do
    if ! grep -q "$name:[0-9:]* jinja.template-not-found" <<< "$OUTPUT"; then
        echo "ERROR: the build does not report the undeclared template of $name:"
        echo "$OUTPUT" | tail -20
        exit 1
    fi
done
echo "SUCCESS: Build failed as expected for an undeclared template."
restore

echo "=== Testing a library that did not opt in ==="
set_aside
sed -i.tmp '/jinja = True,/d' "$BUILD_FILE"
sed -i.tmp '/jinja = True,/d' "$MARKDOWN_BUILD"
# The links to what the template would have written.
sed -i.tmp -e 's/{check}`check-mail`/one/' -e '/^:watches: check-mail$/d' "$MARKDOWN_DOC" "$LINKING_DOC"
rm -f "$MARKDOWN_DOC.tmp" "$LINKING_DOC.tmp"
force_reparse "$DOC"

if ! $BAZEL build //docs:site //examples:site > /dev/null 2>&1; then
    echo "ERROR: Build failed; without the opt-in the markup is ordinary text and must still build."
    exit 1
fi
if ! grep -q "{% for month, fruit in" "$PAGE" || ! grep -q "{% for machine, what in" "$MARKDOWN_PAGE"; then
    echo "ERROR: without 'jinja = True' the markup should have rendered as the text it is."
    exit 1
fi
echo "SUCCESS: without the opt-in the sources are parsed exactly as written."
restore

# Leave the tree building again, so a later `bazel build` is not surprised.
$BAZEL build //docs:site //examples:site > /dev/null 2>&1

echo "=== All Jinja cases behaved correctly ==="
exit 0
