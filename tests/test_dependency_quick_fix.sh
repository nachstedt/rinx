#!/bin/bash
# test_dependency_quick_fix.sh
# Tests the language server's quick fix for a toctree entry outside `deps`
# (roadmap #21, ADR-041): with a dependency removed from a library,
# `rinx lsp --check` offers adding it back, the edit it carries restores the
# build file exactly, and the site builds again. One is `team_a` of
# `//examples:root_docs`, which a reStructuredText page names, and one `checks`
# of `team_b`, which a Markdown page names. Both are removed at once, so that
# one check of the project offers both fixes; `team_a` and not `team_b`, without
# which the site would not have the Markdown page.

set -euo pipefail

# Resolve from PATH rather than hardcoding an install location.
BAZEL=${BAZEL:-$(command -v bazel)}

ROOT_BUILD=examples/BUILD.bazel
TEAM_BUILD=examples/team_b/BUILD.bazel

SCRATCH=$(mktemp -d)
cp "$ROOT_BUILD" "$SCRATCH/root.orig"
cp "$TEAM_BUILD" "$SCRATCH/team.orig"
restore() {
    cp "$SCRATCH/root.orig" "$ROOT_BUILD"
    cp "$SCRATCH/team.orig" "$TEAM_BUILD"
    rm -rf "$SCRATCH"
}
trap restore EXIT

# Removes the line of the dependency $2 from the build file $1.
remove_dependency() {
    local build_file="$1" dependency="$2"
    if ! grep -q "^        \"$dependency\",\$" "$build_file"; then
        echo "ERROR: the dependency on $dependency was not found to remove."
        exit 1
    fi
    sed -i.tmp "\|^        \"$dependency\",\$|d" "$build_file"
    rm -f "$build_file.tmp"
}

# Applies the fix that adds the dependency $3 to the library $4 again, which
# leaves the build file $1 as $2 was.
expect_fix() {
    local build_file="$1" original="$2" dependency="$3" library="$4"
    python3 - "$SCRATCH/check.json" "$PWD/$build_file" "$dependency" "$library" <<'PY'
import json
import sys
from urllib.parse import unquote, urlparse

check_path, build_file, dependency, library = sys.argv[1:]
with open(check_path) as f:
    check = json.load(f)

wanted = f"Add {dependency} to the deps of {library}"
fixes = [
    fix
    for fixes in check.get("quick_fixes", {}).values()
    for fix in fixes
    if fix["title"] == wanted
]
if not fixes:
    titles = [fix["title"] for fixes in check.get("quick_fixes", {}).values() for fix in fixes]
    print(f"ERROR: no quick fix titled {wanted!r}; offered: {titles}")
    sys.exit(1)

changes = fixes[0]["edit"]["changes"]
paths = {unquote(urlparse(uri).path): edits for uri, edits in changes.items()}
if list(paths) != [build_file]:
    print(f"ERROR: the fix edits {list(paths)}, not {build_file}")
    sys.exit(1)

with open(build_file) as f:
    text = f.read()
lines = text.split("\n")

def offset(position):
    # The build file is ASCII, so a UTF-16 column is a character index.
    return sum(len(line) + 1 for line in lines[: position["line"]]) + position["character"]

for edit in sorted(paths[build_file], key=lambda edit: offset(edit["range"]["start"]), reverse=True):
    start, end = offset(edit["range"]["start"]), offset(edit["range"]["end"])
    text = text[:start] + edit["newText"] + text[end:]
with open(build_file, "w") as f:
    f.write(text)
print("SUCCESS: the quick fix is offered and applied.")
PY

    if cmp -s "$build_file" "$original"; then
        echo "SUCCESS: the fixed build file is the original."
    else
        echo "ERROR: the fixed build file differs from the original:"
        diff "$original" "$build_file" || true
        exit 1
    fi
}

echo "=== Checking the project without two of its dependencies ==="
remove_dependency "$ROOT_BUILD" //examples/team_a:docs
remove_dependency "$TEAM_BUILD" //examples/team_b/checks:docs
# Two builds: `--output_groups` would replace the binary's default output too.
$BAZEL build //:rinx > /dev/null 2>&1
$BAZEL build --output_groups=lsp_manifest //examples:site > /dev/null 2>&1
RINX=$($BAZEL cquery --output=files //:rinx 2>/dev/null | grep -v -- "-exec/" | head -n 1)
MANIFEST=$($BAZEL cquery --output=files --output_groups=lsp_manifest //examples:site 2>/dev/null | grep 'lsp_manifest.json$')
"$RINX" lsp --check "$PWD" --manifest "$PWD/$MANIFEST" > "$SCRATCH/check.json"

echo "=== Applying the quick fix for an entry of the root's toctree ==="
expect_fix "$ROOT_BUILD" "$SCRATCH/root.orig" //examples/team_a:docs //examples:root_docs

echo "=== Applying the quick fix for an entry of a Markdown page ==="
expect_fix "$TEAM_BUILD" "$SCRATCH/team.orig" \
    //examples/team_b/checks:docs //examples/team_b:docs

echo "=== Building the site from the fixed build files ==="
if $BAZEL build //examples:site > /dev/null 2>&1; then
    echo "SUCCESS: the site builds again."
else
    echo "ERROR: the site does not build from the fixed build files."
    exit 1
fi
