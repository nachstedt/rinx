#!/bin/bash
# test_search_browser.sh
# Searches //docs:site in headless Chrome, as a reader does: with Ctrl+K, over
# HTTP and from disk, following each result to its anchor (ADR-053). The tests
# are in tests/js/search_browser.mjs; Bazel brings Node.js, but not the browser.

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

$BAZEL build //docs:site
$BAZEL run //tests/js:search_browser -- "$CHROME" "$PWD/bazel-bin/docs/site_site_out"
echo "SUCCESS: the search works in $("$CHROME" --version)."
