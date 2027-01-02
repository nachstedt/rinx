#!/bin/bash
# test_intersphinx.sh
# Tests that a site links into another site through the objects.inv that site
# writes, that the `inventories` declaration is load-bearing, that a type which
# is not among the site's `unprefixed_types` needs a prefix, and that a file
# which is not an inventory fails the build rather than silently resolving
# nothing.

set -euo pipefail

# Resolve from PATH rather than hardcoding an install location.
BAZEL=${BAZEL:-$(command -v bazel)}
BAZEL_BIN=$($BAZEL info bazel-bin 2>/dev/null)
SIBLING_PAGE="$BAZEL_BIN/examples/intersphinx/sibling_site_site_out/examples/intersphinx/sibling/index.html"

echo "=== Testing baseline builds succeed and write/read inventories ==="
if ! $BAZEL build //docs:site //examples/intersphinx:sibling_site > /dev/null 2>&1; then
    echo "ERROR: Baseline build failed unexpectedly."
    exit 1
fi
if [ ! -f "$BAZEL_BIN/docs/site_site_out/objects.inv" ]; then
    echo "ERROR: //docs:site wrote no objects.inv."
    exit 1
fi
if ! grep -q 'class="reference external" href="[./]*docs/site_site_out/docs/index.html#home"' "$SIBLING_PAGE"; then
    echo "ERROR: the sibling site does not link into //docs:site through its inventory."
    exit 1
fi
if ! grep -q 'class="reference external" href="[./]*docs/site_site_out/docs/features/domains/python.html#py:class:Basket"[^>]*><code class="xref any' "$SIBLING_PAGE"; then
    echo "ERROR: the sibling site's :any: does not resolve through the inventory."
    exit 1
fi
if ! grep -q 'class="reference external" href="[./]*docs/site_site_out/docs/features/links/references.html"[^>]*>Links to pages and sections</a>' "$SIBLING_PAGE"; then
    echo "ERROR: the sibling site's :external:doc: does not resolve through the inventory."
    exit 1
fi
echo "SUCCESS: objects.inv written, and the sibling site links through it, :any: and :doc: included."

cp examples/intersphinx/BUILD.bazel examples/intersphinx/BUILD.bazel.bak
cp examples/intersphinx/rinx.toml examples/intersphinx/rinx.toml.bak
cp docs/features/links/intersphinx/BUILD.bazel docs/features/links/intersphinx/BUILD.bazel.bak
restore() {
    mv examples/intersphinx/BUILD.bazel.bak examples/intersphinx/BUILD.bazel
    mv examples/intersphinx/rinx.toml.bak examples/intersphinx/rinx.toml
    mv docs/features/links/intersphinx/BUILD.bazel.bak docs/features/links/intersphinx/BUILD.bazel
}
trap restore EXIT

echo "=== Testing a missing inventory declaration breaks the links ==="
# Removing the declaration changes the index action's command line, so Bazel
# re-runs it and every render; the sibling site builds with strict_links.
sed -i.tmp '/inventories = \[":rinx_docs"\],/d' examples/intersphinx/BUILD.bazel
rm -f examples/intersphinx/BUILD.bazel.tmp
if OUTPUT=$($BAZEL build //examples/intersphinx:sibling_site 2>&1); then
    echo "ERROR: Build succeeded but should have FAILED: its references have nowhere to resolve."
    exit 1
fi
if ! grep -q 'link.broken-ref' <<< "$OUTPUT"; then
    echo "ERROR: Build failed, but not with a broken-link warning:"
    echo "$OUTPUT"
    exit 1
fi
echo "SUCCESS: Without the declaration the references are broken links."
cp examples/intersphinx/BUILD.bazel.bak examples/intersphinx/BUILD.bazel

echo "=== Testing a type that is not listed needs a prefix ==="
sed -i.tmp 's/^unprefixed_types = .*/unprefixed_types = ["std:term"]/' examples/intersphinx/rinx.toml
rm -f examples/intersphinx/rinx.toml.tmp
if OUTPUT=$($BAZEL build //examples/intersphinx:sibling_site 2>&1); then
    echo "ERROR: Build succeeded but should have FAILED: a class is not among the listed types."
    exit 1
fi
if ! grep -q "write 'docs:Basket', or add 'py:class' to unprefixed_types in rinx.toml" <<< "$OUTPUT"; then
    echo "ERROR: Build failed, but without naming the prefix and the type:"
    echo "$OUTPUT"
    exit 1
fi
if grep -q "broken term" <<< "$OUTPUT"; then
    echo "ERROR: a term needs a prefix although its type is listed:"
    echo "$OUTPUT"
    exit 1
fi
echo "SUCCESS: The message names the prefix to write and the type to list."

echo "=== Testing a type that there is not fails the build ==="
sed -i.tmp 's/^unprefixed_types = .*/unprefixed_types = ["py:klass"]/' examples/intersphinx/rinx.toml
rm -f examples/intersphinx/rinx.toml.tmp
if OUTPUT=$($BAZEL build //examples/intersphinx:sibling_site 2>&1); then
    echo "ERROR: Build succeeded but should have FAILED on an unknown type."
    exit 1
fi
if ! grep -q "'py:klass' is no type" <<< "$OUTPUT"; then
    echo "ERROR: Build failed, but without naming the unknown type:"
    echo "$OUTPUT"
    exit 1
fi
echo "SUCCESS: An unknown type fails the index action by name."
cp examples/intersphinx/rinx.toml.bak examples/intersphinx/rinx.toml

echo "=== Testing an inventory cannot be called as a namespace ==="
# That of the library is the name of its module, rinx.
sed -i.tmp 's/inventory_name = "docs"/inventory_name = "rinx"/' examples/intersphinx/BUILD.bazel
rm -f examples/intersphinx/BUILD.bazel.tmp
if OUTPUT=$($BAZEL build //examples/intersphinx:sibling_site 2>&1); then
    echo "ERROR: Build succeeded but should have FAILED: 'rinx:' could mean the inventory or the module."
    exit 1
fi
if ! grep -q "'rinx' is the name of an inventory and the namespace of 'examples/intersphinx/sibling/index.rst'" <<< "$OUTPUT"; then
    echo "ERROR: Build failed, but without naming the inventory and the namespace:"
    echo "$OUTPUT"
    exit 1
fi
echo "SUCCESS: The message names both."
cp examples/intersphinx/BUILD.bazel.bak examples/intersphinx/BUILD.bazel

echo "=== Testing a file that is no inventory fails the build ==="
sed -i.tmp 's|src = "python.inv",|src = "README.md",|' docs/features/links/intersphinx/BUILD.bazel
rm -f docs/features/links/intersphinx/BUILD.bazel.tmp
if OUTPUT=$($BAZEL build //docs:site 2>&1); then
    echo "ERROR: Build succeeded but should have FAILED on a malformed inventory."
    exit 1
fi
if ! grep -q 'not a Sphinx inventory' <<< "$OUTPUT"; then
    echo "ERROR: Build failed, but without naming the malformed inventory:"
    echo "$OUTPUT"
    exit 1
fi
echo "SUCCESS: A malformed inventory fails the index action by name."

exit 0
