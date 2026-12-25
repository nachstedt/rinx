#!/bin/bash
# test_search_cache_firewall.sh
# Pagefind indexes the whole site in one action, by far the longest a small
# edit could cause. So it reads a file of its own per document, holding the
# body and nothing the template or the navigation adds (ADR-053): an edit of
# the stylesheet, the template or a toctree rewrites every page, and must leave
# those files identical and Pagefind's action cached.
#
# This asserts both halves: none of these edits runs Pagefind, and an edit of
# what a document says does.

set -euo pipefail

BAZEL=${BAZEL:-bazel}
# The second has pages in Markdown.
TARGETS=(//docs:site //examples:site)
CSS=assets/default.css
TEMPLATE=templates/default.html
DOCUMENT=docs/index.rst
MARKDOWN_DOCUMENT=examples/team_b/maintenance.md

for file in "$CSS" "$TEMPLATE" "$DOCUMENT" "$MARKDOWN_DOCUMENT"; do
    if [ -e "$file.bak" ]; then
        echo "ERROR: $file.bak is in the way of this test."
        exit 1
    fi
done
restore() {
    for file in "$CSS" "$TEMPLATE" "$DOCUMENT" "$MARKDOWN_DOCUMENT"; do
        if [ -e "$file.bak" ]; then mv "$file.bak" "$file"; fi
    done
}
trap restore EXIT

# Builds, leaving in $ran the mnemonic of every action whose key changed, and in
# $pagefind_runs how often Pagefind's did. `-s`
# prints those, and one whose result a disk or remote cache supplies too:
# whether the key changed is the question, not what an earlier run left in a
# cache. See test_diagram_cache_firewall.sh.
build() {
    local output
    if ! output=$($BAZEL build -s "${TARGETS[@]}" 2>&1); then
        echo "ERROR: 'bazel build ${TARGETS[*]}' failed. That says nothing about the"
        echo "       cache firewall — fix the failure below first."
        echo "$output" | tail -20
        exit 1
    fi
    ran=$(grep '^SUBCOMMAND' <<< "$output" | grep -o 'mnemonic: [A-Za-z]*' | sort -u || true)
    pagefind_runs=$(grep '^SUBCOMMAND' <<< "$output" | grep -c 'mnemonic: RinxPagefind[^A-Za-z]' || true)
}

# Builds after an edit that must rerun action $2 (or the edit reached nothing,
# and proves nothing) and not Pagefind.
expect_no_pagefind() {
    build
    if ! grep -q "mnemonic: $2\$" <<< "$ran"; then
        echo "ERROR: after an edit of $1, $2 did not run. Actions that did:"
        echo "$ran"
        exit 1
    fi
    if grep -q 'mnemonic: RinxPagefind$' <<< "$ran"; then
        echo "ERROR: Pagefind re-ran after an edit of $1. Something that is no text of"
        echo "       a document has leaked into what 'rinx render --search-output' writes."
        exit 1
    fi
    echo "SUCCESS: Pagefind did not run."
    restore
}

# Warm the cache so the baseline is a known-built state.
build

echo "=== Testing that an edit of the stylesheet does NOT run Pagefind ==="
cp "$CSS" "$CSS.bak"
echo '.search-firewall-test { color: red; }' >> "$CSS"
expect_no_pagefind "the stylesheet" RinxCopyCSS

echo "=== Testing that an edit of the template does NOT run Pagefind ==="
cp "$TEMPLATE" "$TEMPLATE.bak"
sed -i.tmp 's|<main class="document">|<main class="document"><p>From the template.</p>|' "$TEMPLATE"
rm -f "$TEMPLATE.tmp"
expect_no_pagefind "the template" RinxRender

echo "=== Testing that an edit of the navigation does NOT run Pagefind ==="
# The first toctree becomes one the page shows, with numbers and another order,
# which changes the sidebar of every page and headings too.
cp "$DOCUMENT" "$DOCUMENT.bak"
awk '
    /^   :hidden:$/ && !shown { shown = 1; print "   :numbered:"; next }
    /^   getting_started$/ { print "   showcase"; next }
    /^   showcase$/ { print "   getting_started"; next }
    { print }
' "$DOCUMENT.bak" > "$DOCUMENT"
if ! grep -q ':numbered:' "$DOCUMENT"; then
    echo "ERROR: $DOCUMENT has no hidden toctree to edit any more."
    exit 1
fi
cp "$MARKDOWN_DOCUMENT" "$MARKDOWN_DOCUMENT.bak"
sed -i.tmp 's/^:maxdepth: 1$/:hidden:/' "$MARKDOWN_DOCUMENT"
rm -f "$MARKDOWN_DOCUMENT.tmp"
if cmp -s "$MARKDOWN_DOCUMENT" "$MARKDOWN_DOCUMENT.bak"; then
    echo "ERROR: $MARKDOWN_DOCUMENT has no toctree to edit any more."
    exit 1
fi
expect_no_pagefind "the navigation" RinxRender

echo "=== Testing that an edit of what a document says DOES run Pagefind ==="
cp "$DOCUMENT" "$DOCUMENT.bak"
printf '\nA paragraph for the search to find.\n' >> "$DOCUMENT"
cp "$MARKDOWN_DOCUMENT" "$MARKDOWN_DOCUMENT.bak"
printf '\nA *paragraph* for the search to find.\n' >> "$MARKDOWN_DOCUMENT"
build
if [ "$pagefind_runs" != 2 ]; then
    echo "ERROR: Pagefind ran for $pagefind_runs of the two sites although a document of each says something else."
    echo "       The search would not find it. Actions that ran:"
    echo "$ran"
    exit 1
fi
echo "SUCCESS: Pagefind indexed the edited documents."

exit 0
