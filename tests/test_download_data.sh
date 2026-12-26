#!/bin/bash
# test_download_data.sh
# Tests that a file linked with `:download:` must be declared in the library's
# `downloads` attribute — that is, that the declaration is what gets the file
# copied into the site's `_downloads/` directory, rather than the build merely
# finding it in the source tree.
#
# Like an image, a download is not a parse-action input, and unlike one it is
# not a render input either: nothing reads it but the copy. The failure comes
# from the site's `validate_assets` action, reported as `download.undeclared`.

set -euo pipefail

# Resolved from PATH rather than hardcoded, so the script runs wherever bazel
# is installed; override with BAZEL=... to pin a specific one.
BAZEL=${BAZEL:-bazel}

BUILD_FILE=docs/features/BUILD.bazel
# The library of a Markdown page that links to a file.
MARKDOWN_BUILD=examples/team_b/BUILD.bazel

restore() {
    [ -f "$BUILD_FILE.bak" ] && mv "$BUILD_FILE.bak" "$BUILD_FILE"
    [ -f "$MARKDOWN_BUILD.bak" ] && mv "$MARKDOWN_BUILD.bak" "$MARKDOWN_BUILD"
    rm -f "$BUILD_FILE.tmp" "$MARKDOWN_BUILD.tmp"
}
trap restore EXIT

echo "=== Testing correctly declared downloads ==="
if $BAZEL build //docs:site > /dev/null 2>&1; then
    echo "SUCCESS: Valid build succeeded."
else
    echo "ERROR: Valid build failed unexpectedly."
    exit 1
fi

BUNDLED="$($BAZEL info bazel-bin 2>/dev/null)/docs/site_site_out/_downloads/docs/features/data/fruits.csv"
if [ -f "$BUNDLED" ]; then
    echo "SUCCESS: The file landed at its source-root-relative path under _downloads/."
else
    echo "ERROR: Expected $BUNDLED to exist."
    exit 1
fi

echo "=== Testing undeclared downloads ==="
cp "$BUILD_FILE" "$BUILD_FILE.bak"
cp "$MARKDOWN_BUILD" "$MARKDOWN_BUILD.bak"

# Drop the whole declaration. `docs/features/media/downloads.rst` still links the files,
# so the build must fail with them missing from the bundle. No document edit
# is needed to force a re-run, unlike tests/test_image_data.sh: the
# validation action loses its `_downloads/` input, which changes its key.
sed -i.tmp '/^    downloads = \[/,/^    \],/d' "$BUILD_FILE"
sed -i.tmp '/^    downloads = \["machines.csv"\],$/d' "$MARKDOWN_BUILD"
if grep -q "downloads = \[" "$BUILD_FILE" "$MARKDOWN_BUILD"; then
    echo "ERROR: Failed to remove the downloads attribute from $BUILD_FILE and $MARKDOWN_BUILD."
    exit 1
fi

if OUTPUT=$($BAZEL build --keep_going //docs:site //examples:site 2>&1); then
    echo "ERROR: Build succeeded but it should have FAILED with the downloads undeclared."
    exit 1
fi
# A link of Markdown may name a page as well, so it is reported as broken; one
# with `path:` can only mean a file.
for expected in "media/downloads.rst:[0-9:]* download.undeclared" \
    "team_b/maintenance.md:[0-9:]* download.undeclared"; do
    if ! grep -q "$expected" <<< "$OUTPUT"; then
        echo "ERROR: Build failed, but does not say: $expected"
        echo "$OUTPUT" | tail -20
        exit 1
    fi
done
echo "SUCCESS: Build failed as expected, reporting download.undeclared for both formats."

exit 0
