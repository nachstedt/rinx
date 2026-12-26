#!/bin/bash
# test_image_data.sh
# Tests that a picture shown by `.. image::`/`.. figure::` must be declared in
# the library's `images` attribute — that is, that the declaration is what gets
# the file bundled into the site and embedded into the pages that ask for it,
# rather than the build merely finding it in the source tree.
#
# Unlike `parse_data`, an image is not a parse-action input: parsing a document
# succeeds whether or not the picture exists. The failure comes from the site's
# `validate_assets` action, as a typed `image.undeclared` — also for a
# `:loading: embed` image, whose per-document `embed_assets` action skips what
# was never declared rather than failing first with an untyped error.
#
# An image a rule generates is declared, bundled and embedded alike, although
# it lies below `bazel-out/` rather than at the path the document names.

set -euo pipefail

# Resolved from PATH rather than hardcoded, so the script runs wherever bazel
# is installed; override with BAZEL=... to pin a specific one.
BAZEL=${BAZEL:-bazel}

BUILD_FILE=docs/features/BUILD.bazel
DOC_FILE=docs/features/media/images.rst
# The guide to Markdown declares the same picture, which would put it on the site.
GUIDE_BUILD=docs/features/markdown/BUILD.bazel
# A Markdown page showing a picture, through a file it includes.
MARKDOWN_BUILD=examples/team_b/BUILD.bazel
MARKDOWN_DOC=examples/team_b/maintenance.md

restore() {
    [ -f "$BUILD_FILE.bak" ] && mv "$BUILD_FILE.bak" "$BUILD_FILE"
    [ -f "$DOC_FILE.bak" ] && mv "$DOC_FILE.bak" "$DOC_FILE"
    [ -f "$GUIDE_BUILD.bak" ] && mv "$GUIDE_BUILD.bak" "$GUIDE_BUILD"
    [ -f "$MARKDOWN_BUILD.bak" ] && mv "$MARKDOWN_BUILD.bak" "$MARKDOWN_BUILD"
    [ -f "$MARKDOWN_DOC.bak" ] && mv "$MARKDOWN_DOC.bak" "$MARKDOWN_DOC"
    rm -f "$BUILD_FILE.tmp" "$DOC_FILE.tmp" "$GUIDE_BUILD.tmp" "$MARKDOWN_BUILD.tmp"
}
trap restore EXIT

echo "=== Testing correctly declared images ==="
if $BAZEL build //docs:site > /dev/null 2>&1; then
    echo "SUCCESS: Valid build succeeded."
else
    echo "ERROR: Valid build failed unexpectedly."
    exit 1
fi

echo "=== Testing a generated image is embedded ==="
PAGE=$($BAZEL cquery --output=files //docs:site 2>/dev/null | grep '/docs/features/media/images\.html$')
# The genrule copies `data/apple.svg`, so its bytes are the expected ones.
EXPECTED="data:image/svg+xml;base64,$(base64 < docs/features/data/apple.svg | tr -d '\n')"
img=$(grep -o '<img [^>]*alt="A generated apple, embedded"[^>]*>' "$PAGE" || true)
if ! grep -qF "src=\"$EXPECTED\"" <<< "$img"; then
    echo "ERROR: $PAGE does not embed data/generated_apple.svg:"
    echo "$img"
    exit 1
fi
echo "SUCCESS: The generated image's bytes are in the page."

echo "=== Testing undeclared images ==="
cp "$BUILD_FILE" "$BUILD_FILE.bak"
cp "$DOC_FILE" "$DOC_FILE.bak"
cp "$GUIDE_BUILD" "$GUIDE_BUILD.bak"
cp "$MARKDOWN_BUILD" "$MARKDOWN_BUILD.bak"
cp "$MARKDOWN_DOC" "$MARKDOWN_DOC.bak"

# Drop the declaration. `docs/features/media/images.rst` and `docs/features/media/figures.rst` still
# show the file, so the build must fail with it missing from the sandbox. Only
# the entry inside `images = [...]` goes: `downloads` names the file as well.
sed -i.tmp '/^    images = \[/,/^    \],/{/^        "data\/apple.svg",$/d}' "$BUILD_FILE"

# An edit that silently matches nothing would leave the image declared and the
# build green, so make sure the declaration is really gone.
if sed -n '/^    images = \[/,/^    \],/p' "$BUILD_FILE" | grep -q '"data/apple.svg"' ||
    cmp -s "$BUILD_FILE" "$BUILD_FILE.bak"; then
    echo "ERROR: Could not drop data/apple.svg from images in $BUILD_FILE; update this test."
    exit 1
fi

sed -i.tmp '/^    images = \["\/\/docs\/features:data\/apple.svg"\],$/d' "$GUIDE_BUILD"
if cmp -s "$GUIDE_BUILD" "$GUIDE_BUILD.bak"; then
    echo "ERROR: Could not drop the images of $GUIDE_BUILD; update this test."
    exit 1
fi

sed -i.tmp '/^    images = \["snippets\/machines.svg"\],$/d' "$MARKDOWN_BUILD"
if cmp -s "$MARKDOWN_BUILD" "$MARKDOWN_BUILD.bak"; then
    echo "ERROR: Could not drop the images of $MARKDOWN_BUILD; update this test."
    exit 1
fi

# Bazel does not invalidate an action when an input is merely *removed* — the
# incremental check only verifies that the inputs still present are unchanged.
# Editing the document itself changes a digest Bazel does check, which forces
# the affected actions to re-run so the missing file is actually observed.
echo "" >> "$DOC_FILE"
echo ".. This comment exists only to force a re-parse; see tests/test_image_data.sh" >> "$DOC_FILE"
printf '\n%% As above.\n' >> "$MARKDOWN_DOC"

if output=$($BAZEL build --keep_going //docs:site //examples:site 2>&1); then
    echo "ERROR: Build succeeded but it should have FAILED with the images undeclared."
    exit 1
fi
for expected in "$DOC_FILE:[0-9:]* image.undeclared" \
    "snippets/machines.md:[0-9]*:[0-9]* (included from $MARKDOWN_DOC): image.undeclared"; do
    if ! grep -q "$expected" <<< "$output"; then
        echo "ERROR: Build failed, but does not say: $expected"
        echo "$output" | tail -20
        exit 1
    fi
done
echo "SUCCESS: Build failed with image.undeclared for the undeclared images of both formats."

exit 0
