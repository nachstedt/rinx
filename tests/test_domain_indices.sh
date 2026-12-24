#!/bin/bash
# test_domain_indices.sh
# Tests that `domain_indices` on rinx_site is load-bearing: with
# "py-modindex" the site writes py-modindex.html and every page links it; without
# it the page is not an output at all, no page links it and `:ref:` to it is
# broken; and a name this build does not write fails the build while analyzing
# (ADR-032).

set -euo pipefail

# Resolve from PATH rather than hardcoding an install location.
BAZEL=${BAZEL:-$(command -v bazel)}

# The site's declared outputs. Asked of Bazel rather than read from bazel-bin,
# where a file a previous build wrote outlives the output that declared it.
site_outputs() {
    $BAZEL cquery --output=files //docs:site 2>/dev/null
}

PAGE=bazel-bin/docs/site_site_out/docs/features/domains/python_modules.html

echo "=== Testing an enabled module index is written and linked ==="
$BAZEL build //docs:site > /dev/null 2>&1
# Not a pipe into `grep -q`: it stops reading at the match, and `pipefail` then
# reports Bazel's failure to write the rest.
if ! grep -q '_site_out/py-modindex.html$' <<< "$(site_outputs)"; then
    echo "ERROR: domain_indices = [\"py-modindex\"] but py-modindex.html is not an output."
    exit 1
fi
if ! grep -q 'py-modindex.html">Module Index</a>' "$PAGE"; then
    echo "ERROR: a page of a site writing the module index does not link it."
    exit 1
fi
echo "SUCCESS: py-modindex.html is written and linked."

cp docs/BUILD.bazel docs/BUILD.bazel.bak
restore() {
    mv docs/BUILD.bazel.bak docs/BUILD.bazel
}
trap restore EXIT

echo "=== Testing a site without domain_indices writes and links no module index ==="
# Without the index, the page's `:ref:`modindex`` is a broken link, which
# strict_links would turn into a failed build; drop both to observe the rest.
sed -i.tmp -e '/domain_indices = \["py-modindex"\],/d' -e '/strict_links = True,/d' docs/BUILD.bazel
rm -f docs/BUILD.bazel.tmp
OUTPUT=$($BAZEL build //docs:site 2>&1)
if ! grep -q "broken ref 'modindex'" <<< "$OUTPUT"; then
    echo "ERROR: :ref:\`modindex\` resolved although the site writes no module index."
    exit 1
fi
if grep -q 'py-modindex.html$' <<< "$(site_outputs)"; then
    echo "ERROR: py-modindex.html is an output although domain_indices is unset."
    exit 1
fi
if grep -q 'py-modindex.html">Module Index</a>' "$PAGE"; then
    echo "ERROR: a page links a module index the site does not write."
    exit 1
fi
echo "SUCCESS: no module index is written or linked."

echo "=== Testing an unknown domain index fails the build ==="
cp docs/BUILD.bazel.bak docs/BUILD.bazel
sed -i.tmp 's/domain_indices = \["py-modindex"\],/domain_indices = ["c-modindex"],/' docs/BUILD.bazel
rm -f docs/BUILD.bazel.tmp
if OUTPUT=$($BAZEL build //docs:site 2>&1); then
    echo "ERROR: Build succeeded but should have FAILED on an unknown domain index."
    exit 1
fi
if ! grep -q "names 'c-modindex'; this build writes: py-modindex" <<< "$OUTPUT"; then
    echo "ERROR: the build failed, but not by naming the unknown domain index:"
    echo "$OUTPUT" | tail -5
    exit 1
fi
echo "SUCCESS: the unknown domain index is refused by name."

exit 0
