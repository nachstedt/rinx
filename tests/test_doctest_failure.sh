#!/bin/bash
# test_doctest_failure.sh
# Tests that a wrong expected output fails `bazel test`, in a document of either
# format, and that the very same documents still render to HTML. That pairing is the whole point of keeping
# rendering and execution on opposite sides of Bazel's build/test line: a broken
# example must not stop the documentation from being published.

set -euo pipefail

BAZEL=${BAZEL:-bazel}

echo "=== Testing that a failing doctest fails the test target ==="
if OUTPUT=$($BAZEL test --test_output=errors //tests/doctest_failure:doctests 2>&1); then
    echo "ERROR: The test target passed, but its expected output is wrong on purpose."
    exit 1
fi
for wrong in "a completely different value" "another completely different value"; do
    if ! grep -q "^ *$wrong" <<< "$OUTPUT"; then
        echo "ERROR: The test target failed, but does not show the wrong output '$wrong':"
        echo "$OUTPUT" | tail -40
        exit 1
    fi
done
echo "SUCCESS: Test target failed as expected, for the document of either format."

echo "=== Testing that the same document still builds as HTML ==="
if $BAZEL build //tests/doctest_failure:site > /dev/null 2>&1; then
    echo "SUCCESS: Site built despite the failing doctest."
else
    echo "ERROR: Site build failed. A broken example must not block publishing."
    exit 1
fi

exit 0
