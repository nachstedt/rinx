#!/bin/bash
# test_search.sh
# Tests that `search` on rinx_site is on by default and load-bearing: the site
# writes search_symbols.js, search.html, search.js and Pagefind's bundle in
# _search/, and `:ref:` links the page; with `search = False` none is an output
# and that link is broken; and a document that would be written to the search
# page or into the index fails the build while analyzing, naming the document
# and the way out. A document opening with `:no-search:` is left out of the
# search, and the site's `language` is that of its pages and its index (ADR-053).

set -euo pipefail

# Resolve from PATH rather than hardcoding an install location.
BAZEL=${BAZEL:-$(command -v bazel)}

# The declared outputs of the site $1. Asked of Bazel rather than read from
# bazel-bin, where a file a previous build wrote outlives the output that
# declared it.
site_outputs() {
    $BAZEL cquery --output=files "$1" 2>/dev/null
}

SITE=bazel-bin/docs/site_site_out
DOCUMENT=docs/index.rst
CONFIG=docs/rinx.toml

for file in search.rst _search BUILD.bazel docs/BUILD.bazel "$DOCUMENT" "$CONFIG"; do
    if [ -e "$file.bak" ] || { [[ "$file" = *search* ]] && [ -e "$file" ]; }; then
        echo "ERROR: $file (or its .bak) is in the way of this test."
        exit 1
    fi
done
cp BUILD.bazel BUILD.bazel.bak
cp docs/BUILD.bazel docs/BUILD.bazel.bak
cp "$DOCUMENT" "$DOCUMENT.bak"
cp "$CONFIG" "$CONFIG.bak"
restore() {
    mv BUILD.bazel.bak BUILD.bazel
    mv docs/BUILD.bazel.bak docs/BUILD.bazel
    mv "$DOCUMENT.bak" "$DOCUMENT"
    mv "$CONFIG.bak" "$CONFIG"
    rm -f search.rst _search/page.rst
    [ ! -d _search ] || rmdir _search
}
trap restore EXIT

echo "=== Testing a site has a search by default ==="
printf '\n:ref:`search`\n' >> "$DOCUMENT"
if ! OUTPUT=$($BAZEL build //docs:site 2>&1); then
    echo "ERROR: a site linking its search page does not build:"
    echo "$OUTPUT" | tail -20
    exit 1
fi
OUTPUTS=$(site_outputs //docs:site)
for file in search_symbols.js search.html search.js _search; do
    if ! grep -q "_site_out/$file\$" <<< "$OUTPUTS"; then
        echo "ERROR: $file is not an output of a site with search."
        exit 1
    fi
done
if ! grep -q '^rinxSearchSymbols({"version":1,.*});$' "$SITE/search_symbols.js"; then
    echo "ERROR: search_symbols.js is not the one call the script expects."
    exit 1
fi
# The one file naming the pages of the index: a bundle finding nothing has one.
PAGES=$(grep -o '"page_count":[0-9]*' "$SITE/_search/pagefind-entry.json" | grep -o '[0-9]*$')
if [ "${PAGES:-0}" -lt 50 ] || [ ! -f "$SITE/_search/pagefind.js" ]; then
    echo "ERROR: _search/ does not hold the full text of the site, but ${PAGES:-no} pages."
    exit 1
fi
if ! grep -q 'data-search-page' "$SITE/search.html"; then
    echo "ERROR: search.html has no element for the results."
    exit 1
fi
if ! grep -q 'search.html">Search Page</a>' "$SITE/${DOCUMENT%.rst}.html"; then
    echo "ERROR: :ref:\`search\` does not link the search page."
    exit 1
fi
echo "SUCCESS: the site has a search and links it."

echo "=== Testing a page left out of the search, in a German site ==="
{ printf ':no-search:\n\n'; cat "$DOCUMENT.bak"; } > "$DOCUMENT"
{ echo 'language = "de_DE"'; cat "$CONFIG.bak"; } > "$CONFIG"
if ! OUTPUT=$($BAZEL build //docs:site 2>&1); then
    echo "ERROR: a site with a language and a page with :no-search: does not build:"
    echo "$OUTPUT" | tail -20
    exit 1
fi
PAGE="${DOCUMENT%.rst}.html"
for page in "$PAGE" genindex.html py-modindex.html search.html; do
    if ! grep -q '^<html lang="de-DE">$' "$SITE/$page"; then
        echo "ERROR: $page does not have the site's language."
        exit 1
    fi
done
if grep -q 'no-search' "$SITE/$PAGE"; then
    echo "ERROR: the field :no-search: is shown on the page."
    exit 1
fi
if grep -q "\"$PAGE\"" "$SITE/search_symbols.js"; then
    echo "ERROR: a page with :no-search: and no objects is in search_symbols.js."
    exit 1
fi
# One index, in German, of every page but the one left out. Not the page
# Pagefind reads, docs/site.search/$PAGE: Bazel leaves an intermediate file out
# of bazel-bin when the actions reading it come from the disk cache.
if ! grep -q '"languages":{"de-de":{[^}]*"page_count":'"$((PAGES - 1))}}" \
    "$SITE/_search/pagefind-entry.json"; then
    echo "ERROR: the index is not a German one of $((PAGES - 1)) pages:"
    cat "$SITE/_search/pagefind-entry.json"
    exit 1
fi
cp "$DOCUMENT.bak" "$DOCUMENT"
cp "$CONFIG.bak" "$CONFIG"
printf '\n:ref:`search`\n' >> "$DOCUMENT"
echo "SUCCESS: the page is left out of the search, and the index is German."

echo "=== Testing a site with search = False has none ==="
# The `:ref:` is a broken link now, which strict_links would turn into a
# failed build; drop it to observe the rest.
sed -i.tmp 's/    strict_links = True,/    search = False,/' docs/BUILD.bazel
rm -f docs/BUILD.bazel.tmp
OUTPUT=$($BAZEL build //docs:site 2>&1)
if ! grep -q "broken ref 'search'" <<< "$OUTPUT"; then
    echo "ERROR: :ref:\`search\` resolved although the site has no search page."
    exit 1
fi
if site_outputs //docs:site | grep -E '_site_out/(_search|search(_symbols\.js|\.html|\.js))$'; then
    echo "ERROR: a site with search = False writes the files above."
    exit 1
fi
# Not even the tool, or Bazel would download a binary the site never runs.
if $BAZEL cquery 'deps(//docs:site)' 2>/dev/null | grep pagefind; then
    echo "ERROR: a site with search = False depends on Pagefind above."
    exit 1
fi
# In a tag: the text of a decision record names the attributes.
if grep -qE '<[^>]* data-pagefind' -r bazel-bin/docs/site_site_out --include='*.html'; then
    echo "ERROR: a page of a site with search = False has attributes for Pagefind."
    exit 1
fi
echo "SUCCESS: search = False writes and links nothing."

echo "=== Testing a document taking a place of the search fails the build ==="
printf 'Search\n======\n' > search.rst
mkdir _search
printf 'Page\n====\n' > _search/page.rst
cat >> BUILD.bazel <<'BUILD'

load("//:defs.bzl", "rinx_library", "rinx_site")

rinx_library(
    name = "search_clash_docs",
    srcs = ["search.rst"],
)

rinx_site(
    name = "search_clash",
    deps = [":search_clash_docs"],
)

rinx_library(
    name = "index_clash_docs",
    srcs = ["_search/page.rst"],
)

rinx_site(
    name = "index_clash",
    deps = [":index_clash_docs"],
)

rinx_site(
    name = "search_clash_off",
    search = False,
    deps = [
        ":index_clash_docs",
        ":search_clash_docs",
    ],
)
BUILD
if OUTPUT=$($BAZEL build //:search_clash 2>&1); then
    echo "ERROR: Build succeeded but should have FAILED on a document named search."
    exit 1
fi
if ! grep -q "the document 'search' .*set \`search = False\`" <<< "$OUTPUT"; then
    echo "ERROR: the build failed, but not by naming the document and the setting:"
    echo "$OUTPUT" | tail -5
    exit 1
fi
if OUTPUT=$($BAZEL build //:index_clash 2>&1); then
    echo "ERROR: Build succeeded but should have FAILED on a document in _search/."
    exit 1
fi
if ! grep -q "the document '_search/page' .*set \`search = False\`" <<< "$OUTPUT"; then
    echo "ERROR: the build failed, but not by naming the document and the setting:"
    echo "$OUTPUT" | tail -5
    exit 1
fi
if ! OUTPUT=$($BAZEL build //:search_clash_off 2>&1); then
    echo "ERROR: the same documents do not build with search = False:"
    echo "$OUTPUT" | tail -20
    exit 1
fi
echo "SUCCESS: the clash is refused by name, and search = False resolves it."

exit 0
