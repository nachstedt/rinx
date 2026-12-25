#!/bin/bash
# test_markdown.sh
# Tests a site of both formats: `rinx_library` takes `.md` documents beside
# `.rst` ones, a toctree leads into either, within a library and across two,
# and the navigation, the links and the search have them all alike. An image a
# Markdown page shows must be declared, a toctree entry reaching a Markdown page
# of another library needs that library in `deps`, and `a.rst` beside `a.md` is
# refused by name while analyzing (ADR-054 §8). A Markdown link leads to a page or
# heading of any library, declared in `deps` or not, and to a file only when it is
# in `downloads` (ADR-054 §9); a declared file nothing links to indexes the site
# again but renders no page.

set -euo pipefail

# Resolve from PATH rather than hardcoding an install location.
BAZEL=${BAZEL:-$(command -v bazel)}

# Written by this test, so that no other build has these packages.
PROJECT=tests/markdown_site
SITE=bazel-bin/$PROJECT/site_site_out/$PROJECT

if [ -e "$PROJECT" ]; then
    echo "ERROR: $PROJECT is in the way of this test."
    exit 1
fi
restore() {
    rm -f "$PROJECT"/{BUILD.bazel,index.rst,guide.md,guide.rst,prices.csv,unused.csv,parser.toml} \
        "$PROJECT"/team/{BUILD.bazel,notes.md,pear.svg}
    rmdir "$PROJECT/team" "$PROJECT"
}
trap restore EXIT

fail() {
    echo "ERROR: $1"
    [ -z "${OUTPUT:-}" ] || tail -20 <<< "$OUTPUT"
    exit 1
}

# Builds the site, which must succeed.
build_site() {
    OUTPUT=$($BAZEL build "//$PROJECT:site" 2>&1) || fail "$1"
}

# Builds the site, which must fail saying what the pattern $1 matches.
expect_failure() {
    if OUTPUT=$($BAZEL build "//$PROJECT:site" 2>&1); then
        OUTPUT=""
        fail "the site builds, but should fail with: $1"
    fi
    grep -q "$1" <<< "$OUTPUT" || fail "the build does not fail with: $1"
}

# The page $1 has what the pattern $2 matches.
expect_on_page() {
    OUTPUT=""
    grep -q "$2" "$SITE/$1" || fail "$1 does not have: $2"
}

mkdir -p "$PROJECT/team"
cat > "$PROJECT/BUILD.bazel" <<'BUILD'
load("//:defs.bzl", "rinx_library", "rinx_site")

rinx_library(
    name = "docs",
    srcs = glob([
        "*.md",
        "*.rst",
    ]),
    downloads = ["prices.csv"],
    parse_config = "parser.toml",
    deps = ["//tests/markdown_site/team:docs"],
)

rinx_site(
    name = "site",
    strict_links = True,
    deps = [":docs"],
)

exports_files(["parser.toml"])
BUILD
printf '[myst]\nheading_anchors = 2\n' > "$PROJECT/parser.toml"
echo 'pear,2' > "$PROJECT/prices.csv"
cat > "$PROJECT/team/BUILD.bazel" <<'BUILD'
load("//:defs.bzl", "rinx_library")

rinx_library(
    name = "docs",
    srcs = ["notes.md"],
    images = ["pear.svg"],
    parse_config = "//tests/markdown_site:parser.toml",
    visibility = ["//visibility:public"],
)
BUILD
cat > "$PROJECT/index.rst" <<'RST'
Orchard
=======

Start with :doc:`guide`, then read :doc:`the notes <team/notes.md>`.

.. toctree::

   guide
   team/notes
RST
cat > "$PROJECT/guide.md" <<'MD'
# How to *prune*

Cut in winter.

## Old trees

Cut less, see [](team/notes.md#pears) and [the prices](prices.csv).
MD
cat > "$PROJECT/team/notes.md" <<'MD'
# Notes of the team

![A pear](pear.svg)

<div data-pagefind-body>Not the only page.</div>

## Pears

They are [cut in winter](../guide.md), and [](/tests/markdown_site/guide.md#old-trees)
less. The [price](<path:../prices.csv>) is low.
MD
echo '<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"/>' > "$PROJECT/team/pear.svg"

echo "=== Testing a site of both formats ==="
build_site "a site of .rst and .md documents does not build:"
expect_on_page index.html 'href="guide.html"><span class="doc">How to prune</span></a>'
expect_on_page index.html 'href="team/notes.html"><span class="doc">the notes</span></a>'
expect_on_page guide.html '<h2 id="old-trees">Old trees'
for page in index.html guide.html; do
    expect_on_page "$page" 'href="team/notes.html"[^>]*>Notes of the team</a>'
done
expect_on_page team/notes.html 'href="../guide.html"[^>]*>How to '
expect_on_page team/notes.html 'pear.svg"'
if [ ! -f "bazel-bin/$PROJECT/site_site_out/_images/$PROJECT/team/pear.svg" ]; then
    fail "the image of a Markdown page is not in the site."
fi
if grep -rq '\.md"' "$SITE" --include='*.html'; then
    fail "a page links a document by its file name."
fi
echo "SUCCESS: both formats are in the navigation and linked."

echo "=== Testing the links of Markdown ==="
# The guide's library is no dependency of the notes', and declares the file.
expect_on_page guide.html 'href="team/notes.html#pears">Pears</a>'
expect_on_page team/notes.html 'href="../guide.html">cut in winter</a>'
expect_on_page team/notes.html 'href="../guide.html#old-trees">Old trees</a>'
expect_on_page guide.html "href=\"[./]*_downloads/$PROJECT/prices.csv\">the prices</a>"
expect_on_page team/notes.html "href=\"[./]*_downloads/$PROJECT/prices.csv\">price</a>"
if [ ! -f "bazel-bin/$PROJECT/site_site_out/_downloads/$PROJECT/prices.csv" ]; then
    fail "the linked file is not in the site."
fi
echo "SUCCESS: they lead to pages, headings and a file."

echo "=== Testing a declared file that nothing links to renders no page ==="
echo 'unused' > "$PROJECT/unused.csv"
sed -i.tmp 's/downloads = \["prices.csv"\]/downloads = ["prices.csv", "unused.csv"]/' "$PROJECT/BUILD.bazel"
rm -f "$PROJECT/BUILD.bazel.tmp"
OUTPUT=$($BAZEL build "//$PROJECT:site" --subcommands 2>&1) || fail "the site does not build with another file:"
grep -q 'mnemonic: RinxIndex[^A-Za-z]' <<< "$OUTPUT" || fail "the index action did not run, so this shows nothing:"
if grep -q 'mnemonic: RinxRender[^A-Za-z]' <<< "$OUTPUT"; then
    fail "a page is rendered again:"
fi
echo "SUCCESS: only the index is built."

echo "=== Testing links to undeclared files fail the build ==="
# One after the other, as either may fail first.
sed -i.tmp '/downloads = /d' "$PROJECT/BUILD.bazel"
sed -i.tmp 's/(prices.csv)/(guide.md)/' "$PROJECT/guide.md"
rm -f "$PROJECT"/{BUILD.bazel,guide.md}.tmp
expect_failure 'team/notes.md:10:.*download.undeclared'
sed -i.tmp 's/^less. The .*/less./' "$PROJECT/team/notes.md"
sed -i.tmp 's/\[the prices\](guide.md)/[the prices](prices.csv)/' "$PROJECT/guide.md"
rm -f "$PROJECT"/{team/notes.md,guide.md}.tmp
expect_failure "guide.md:7:.*link.broken-markdown: broken link 'prices.csv'"
sed -i.tmp 's/ and \[the prices\](prices.csv)//' "$PROJECT/guide.md"
rm -f "$PROJECT/guide.md.tmp"
echo "SUCCESS: both are reported at their places."

echo "=== Testing the search has the pages of both formats ==="
# The builds above failed, some before they wrote the files of the search.
build_site "the site without the broken links does not build:"
SEARCH=bazel-bin/$PROJECT/site_site_out
grep -q '"Old trees"' "$SEARCH/search_symbols.js" || fail "a section of a .md page is not found."
# All three, though one of them has an attribute that would leave out the others.
PAGES=$(grep -o '"page_count":[0-9]*' "$SEARCH/_search/pagefind-entry.json" | grep -o '[0-9]*$')
[ "$PAGES" = 3 ] || fail "the full text has $PAGES pages, not 3."
echo "SUCCESS: the search has them all."

echo "=== Testing an undeclared image of a Markdown page fails the build ==="
sed -i.tmp '/images = /d' "$PROJECT/team/BUILD.bazel"
rm -f "$PROJECT/team/BUILD.bazel.tmp"
expect_failure 'team/notes.md:3:1: image.undeclared'
echo "SUCCESS: the image is reported at its place."

echo "=== Testing a toctree entry to an undeclared Markdown page fails the build ==="
sed -i.tmp '/deps = \["\/\/tests/d' "$PROJECT/BUILD.bazel"
rm -f "$PROJECT/BUILD.bazel.tmp"
expect_failure 'index.rst:9:4: toctree.undeclared-dependency'
echo "SUCCESS: the entry is reported."

echo "=== Testing one name in both formats fails the build ==="
printf 'Guide\n=====\n' > "$PROJECT/guide.rst"
expect_failure "'$PROJECT/guide.md' and '$PROJECT/guide.rst' would both become the page '$PROJECT/guide.html'"
echo "SUCCESS: the build names both files."

echo "=== Testing one name in both formats from two libraries fails the build ==="
cat > "$PROJECT/BUILD.bazel" <<'BUILD'
load("//:defs.bzl", "rinx_library", "rinx_site")

rinx_library(
    name = "markdown",
    srcs = ["guide.md"],
)

rinx_library(
    name = "rst",
    srcs = ["guide.rst"],
)

rinx_site(
    name = "site",
    deps = [
        ":markdown",
        ":rst",
    ],
)
BUILD
expect_failure "$PROJECT:markdown and .*$PROJECT:rst both have a document '$PROJECT/guide'"
echo "SUCCESS: the build names both libraries."

exit 0
