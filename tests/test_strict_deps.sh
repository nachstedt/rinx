#!/bin/bash
# test_strict_deps.sh
# Tests that the Bazel build correctly enforces strict toctree dependencies.

set -euo pipefail

# Resolve from PATH rather than hardcoding an install location.
BAZEL=${BAZEL:-$(command -v bazel)}

echo "=== Testing correctly configured dependencies ==="
if $BAZEL build //examples:site > /dev/null 2>&1; then
    echo "SUCCESS: Valid build succeeded."
else
    echo "ERROR: Valid build failed unexpectedly."
    exit 1
fi

echo "=== Testing broken dependencies ==="
# We will temporarily tamper with the BUILD file to test the failure
cp examples/BUILD.bazel examples/BUILD.bazel.bak

sed -i.tmp 's/        "\/\/examples\/team_b:docs",//g' examples/BUILD.bazel
rm -f examples/BUILD.bazel.tmp

if OUTPUT=$($BAZEL build //examples:site 2>&1); then
    echo "ERROR: Build succeeded but it should have FAILED due to missing strict dependency on team_b."
    mv examples/BUILD.bazel.bak examples/BUILD.bazel
    exit 1
elif echo "$OUTPUT" | grep -q "toctree.undeclared-dependency"; then
    echo "SUCCESS: Build failed as expected, reporting toctree.undeclared-dependency."
else
    echo "ERROR: Build failed, but not with toctree.undeclared-dependency:"
    echo "$OUTPUT" | tail -20
    mv examples/BUILD.bazel.bak examples/BUILD.bazel
    exit 1
fi

# Restore the correct BUILD file
mv examples/BUILD.bazel.bak examples/BUILD.bazel

echo "=== Testing broken dependencies of a Markdown page ==="
# The toctree of maintenance.md names the page with its suffix.
TEAM_BUILD=examples/team_b/BUILD.bazel
cp "$TEAM_BUILD" "$TEAM_BUILD.bak"
restore_team() { mv "$TEAM_BUILD.bak" "$TEAM_BUILD"; }
sed -i.tmp '/^        "\/\/examples\/team_b\/checks:docs",$/d' "$TEAM_BUILD"
rm -f "$TEAM_BUILD.tmp"

if OUTPUT=$($BAZEL build //examples/team_b:docs 2>&1); then
    echo "ERROR: Build succeeded but it should have FAILED due to missing strict dependency on checks."
    restore_team
    exit 1
elif grep -q "maintenance.md:[0-9]*:[0-9]*: toctree.undeclared-dependency: .*checks/index.md" <<< "$OUTPUT"; then
    echo "SUCCESS: Build failed as expected, reporting the entry of the Markdown page."
else
    echo "ERROR: Build failed, but not with the entry of the Markdown page:"
    echo "$OUTPUT" | tail -20
    restore_team
    exit 1
fi
restore_team

echo "=== Testing a :glob: that matches no declared dependency ==="
# A glob is expanded against the *declared* dependencies here, exactly as it is
# expanded against the whole project later, so a pattern reaching nothing
# declared still fails the build. Editing the source file (rather than removing
# an input) is what forces the parse and validation actions to re-run.
cp docs/features/structure/toctree/index.rst docs/features/structure/toctree/index.rst.bak

sed -i.tmp 's/   variety_\*/   no_such_prefix_*/' docs/features/structure/toctree/index.rst
rm -f docs/features/structure/toctree/index.rst.tmp

if OUTPUT=$($BAZEL build //docs:site 2>&1); then
    echo "ERROR: Build succeeded but it should have FAILED: the glob matches no declared dependency."
    mv docs/features/structure/toctree/index.rst.bak docs/features/structure/toctree/index.rst
    exit 1
elif echo "$OUTPUT" | grep -q "toctree.glob-matches-no-dependency"; then
    echo "SUCCESS: Build failed as expected, reporting toctree.glob-matches-no-dependency."
else
    echo "ERROR: Build failed, but not with toctree.glob-matches-no-dependency:"
    echo "$OUTPUT" | tail -20
    mv docs/features/structure/toctree/index.rst.bak docs/features/structure/toctree/index.rst
    exit 1
fi

mv docs/features/structure/toctree/index.rst.bak docs/features/structure/toctree/index.rst
exit 0
