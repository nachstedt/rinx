#!/bin/bash
# test_warnings_report.sh
# Tests the `warnings` output group of rinx_site (ADR-056): Bazel prints a
# warning only when the action that found it runs, so the report must have the
# warnings of every phase when nothing ran as well. It must say what the build
# printed, once per document however many libraries bring it in, and without
# what a `.. noqa:` silences.
#
# The other half is the cache firewall: the files the report is made of hold
# line numbers, so an edit that only moves a warning must run nothing but that
# document's parse and the merge.

set -euo pipefail

# Resolve from PATH rather than hardcoding an install location.
BAZEL=${BAZEL:-$(command -v bazel)}

# A name of its own for each run: a warning is printed only by an action no
# earlier run has left up to date.
PROJECT=$(mktemp -d tests/warnings_site_XXXXXX)
REPORT=bazel-bin/$PROJECT/site.warnings.txt
restore() {
    rm -rf "$PROJECT"
}
trap restore EXIT

fail() {
    echo "ERROR: $1"
    [ -z "${OUTPUT:-}" ] || tail -40 <<< "$OUTPUT"
    exit 1
}

# Builds with the given arguments, leaving in $OUTPUT what Bazel said.
build() {
    OUTPUT=$($BAZEL build "$@" 2>&1) || fail "'bazel build $*' failed."
}

# The warnings rinx printed in the last build, sorted.
printed() {
    grep '^warning: ' <<< "$OUTPUT" | LC_ALL=C sort || true
}

cat > "$PROJECT/BUILD.bazel" <<'BUILD'
load("//:defs.bzl", "rinx_library", "rinx_site")

rinx_library(
    name = "shared",
    srcs = ["shared.md"],
)

rinx_library(
    name = "left",
    srcs = ["left.rst"],
    deps = [":shared"],
)

rinx_library(
    name = "right",
    srcs = ["right.rst"],
    deps = [":shared"],
)

rinx_library(
    name = "docs",
    srcs = [
        "index.rst",
        "stray.rst",
    ],
    parse_data = ["part.txt"],
    deps = [
        ":left",
        ":right",
    ],
)

rinx_library(
    name = "clean_docs",
    srcs = ["clean.rst"],
)

rinx_site(
    name = "site",
    config = "rinx.toml",
    domain_indices = ["py-modindex"],
    search = False,
    deps = [":docs"],
)

rinx_site(
    name = "clean",
    search = False,
    deps = [":clean_docs"],
)
BUILD
cat > "$PROJECT/rinx.toml" <<TOML
project = "Warnings"
root_doc = "$PROJECT/index"
TOML
cat > "$PROJECT/index.rst" <<'RST'
Index
=====

.. toctree::

   left
   right

.. noqa: directive.unknown
.. silenced-directive::

.. noqa: link.broken-ref

See :ref:`silenced-label`.
RST
cat > "$PROJECT/left.rst" <<'RST'
Left
====

.. toctree::

   shared

.. unknown-in-left::



.. also-unknown-in-left::
RST
cat > "$PROJECT/right.rst" <<'RST'
Right
=====

.. toctree::

   shared

See :ref:`missing-in-right`.
RST
cat > "$PROJECT/shared.md" <<'MD'
# Shared

```{unknown-in-shared}
```

See {ref}`missing-in-shared`.

% noqa: directive.unknown

```{silenced-directive}
```
MD
printf 'Stray\n=====\n\n.. include:: part.txt\n' > "$PROJECT/stray.rst"
printf 'Text.\n\n.. unknown-in-part::\n' > "$PROJECT/part.txt"
printf 'Clean\n=====\n\nNothing is wrong here.\n' > "$PROJECT/clean.rst"

echo "=== Testing that a normal build prints the warnings and writes no report ==="
build "//$PROJECT:site"
PRINTED=$(printed)
for expected in \
    "left.rst:8:1: directive.unknown: .*unknown-in-left" \
    "left.rst:12:1: directive.unknown: .*also-unknown-in-left" \
    "shared.md:3:[0-9]*: directive.unknown: .*unknown-in-shared" \
    "part.txt:3:1 (included from $PROJECT/stray.rst): directive.unknown: .*unknown-in-part" \
    "stray.rst[0-9:]* toctree.orphan-document: " \
    "right.rst:8:[0-9]*: link.broken-ref: .*missing-in-right" \
    "shared.md:6:[0-9]*: link.broken-ref: .*missing-in-shared" \
    "py-modindex.html: domain_indices enables 'py-modindex'"; do
    grep -q "$expected" <<< "$PRINTED" || fail "the build does not print: $expected"
done
if grep -q "silenced" <<< "$PRINTED"; then fail "a suppressed warning is printed."; fi
if [ -e "$REPORT" ]; then fail "the report is written although nobody asked for it."; fi
echo "SUCCESS: every phase prints its warnings."

echo "=== Testing that the report of an unchanged site is complete ==="
build "//$PROJECT:site"
if [ -n "$(printed)" ]; then
    fail "an unchanged site prints its warnings again, so this test proves nothing."
fi
build "//$PROJECT:site" --output_groups=+warnings
if [ -n "$(printed)" ]; then fail "asking for the report ran a phase again."; fi
# Equal line by line, so the document that both `left` and `right` bring in is
# there once.
diff <(echo "$PRINTED") <(LC_ALL=C sort "$REPORT") ||
    fail "the report (right) is not what the build printed (left)."
# By the number of the line, not its text, which has 12 before 8.
if [ "$(grep -o 'left.rst:[0-9]*' "$REPORT")" != "$(printf 'left.rst:%s\n' 8 12)" ]; then
    OUTPUT=$(cat "$REPORT")
    fail "the report does not have the warnings of left.rst in the order of their lines."
fi
echo "SUCCESS: the report has what the build printed."

echo "=== Testing that an edit moving a warning runs only its parse and the merge ==="
sed -i.tmp 's/^\.\. also-unknown-in-left::$/\n&/' "$PROJECT/left.rst"
rm -f "$PROJECT/left.rst.tmp"
# `-s` prints every action whose key changed, see test_diagram_cache_firewall.sh.
build -s "//$PROJECT:site" --output_groups=+warnings
RAN=$(grep '^SUBCOMMAND' <<< "$OUTPUT" | grep -o 'mnemonic: [A-Za-z]*' | sort -u || true)
if [ "$RAN" != "$(printf 'mnemonic: %s\n' RinxMergeWarnings RinxParse)" ]; then
    OUTPUT=$RAN
    fail "these actions ran, not RinxParse and RinxMergeWarnings alone. A line number has
       reached the .ast, or a warnings sidecar is an input of another action:"
fi
grep -q 'left.rst:13:1: directive.unknown' "$REPORT" || fail "the report has the old line."
echo "SUCCESS: the site was neither indexed nor rendered again."

echo "=== Testing that a site without warnings has an empty report ==="
build "//$PROJECT:clean" --output_groups=+warnings
CLEAN_REPORT=bazel-bin/$PROJECT/clean.warnings.txt
if [ ! -e "$CLEAN_REPORT" ] || [ -s "$CLEAN_REPORT" ]; then
    fail "the report of a site without warnings is missing or not empty."
fi
echo "SUCCESS: the report is there and empty."

exit 0
