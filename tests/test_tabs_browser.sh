#!/bin/bash
# test_tabs_browser.sh
# Switches the tabs of `.. markup-example::` in headless Chrome, as a reader does:
# by click and by arrow key, on one page and the next, and with scripts turned off
# (ADR-055). A page without tabs does not load the script. The tests are in
# tests/js/tabs_browser.mjs; Bazel brings Node.js, but not the browser.

set -euo pipefail

# Resolve from PATH rather than hardcoding an install location.
BAZEL=${BAZEL:-$(command -v bazel)}
CHROME=${CHROME:-$(command -v google-chrome || command -v google-chrome-stable ||
    command -v chromium || command -v chromium-browser || true)}

if [ -z "$CHROME" ]; then
    echo "ERROR: this test needs Google Chrome or Chromium: neither google-chrome"
    echo "nor chromium is on PATH, and CHROME names no other."
    exit 1
fi

# Written by this test, so that no other build has this package.
PROJECT=tests/tabs_site
SITE=bazel-bin/$PROJECT/site_site_out

if [ -e "$PROJECT" ]; then
    echo "ERROR: $PROJECT is in the way of this test."
    exit 1
fi
restore() {
    rm -f "${PROJECT:?}"/{BUILD.bazel,index.rst,pears.rst,apples.rst}
    rmdir "${PROJECT:?}"
}
trap restore EXIT

# Writes the page $2, titled $1, with three sets of tabs and the label $3 below
# them. The two sources differ in height by a comment, which no result shows.
write_page() {
    {
        printf '%s\n======\n' "$1"
        for set in 1 2 3; do
            printf '\n.. markup-example::\n\n   .. rst-example::\n\n      Pick *%s*.\n\n' "$set"
            printf '      .. A long comment.\n'
            for line in $(seq 20); do printf '         Line %s.\n' "$line"; done
            printf '\n   .. myst-example::\n\n      Pick *%s*.\n' "$set"
        done
        printf '\n.. _%s:\n\nWhat follows\n------------\n' "$3"
        for line in $(seq 60); do printf '\nParagraph %s.\n' "$line"; done
    } > "$PROJECT/$2.rst"
}

mkdir "$PROJECT"
cat > "$PROJECT/BUILD.bazel" <<'BUILD'
load("//:defs.bzl", "rinx_library", "rinx_site")

rinx_library(
    name = "docs",
    srcs = glob(["*.rst"]),
)

rinx_site(
    name = "site",
    search = False,
    deps = [":docs"],
)
BUILD
printf 'Orchard\n=======\n\n.. toctree::\n\n   pears\n   apples\n' > "$PROJECT/index.rst"
write_page Pears pears below-pears
write_page Apples apples below

$BAZEL build "//$PROJECT:site"

if ! grep -q '<script [^>]*src="../../tabs.js"' "$SITE/$PROJECT/pears.html"; then
    echo "ERROR: a page with tabs does not load the script."
    exit 1
fi
if grep -q 'tabs\.js' "$SITE/$PROJECT/index.html"; then
    echo "ERROR: a page without tabs loads the script."
    exit 1
fi

$BAZEL run //tests/js:tabs_browser -- "$CHROME" "$PWD/$SITE" "$PROJECT/"
echo "SUCCESS: the tabs work in $("$CHROME" --version)."
