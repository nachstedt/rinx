#!/bin/bash
# test_lsp_manifest.sh
# Tests the `lsp_manifest` output group of rinx_site (ADR-038 §2): that it
# describes every library's parse settings as the build applies them, that
# each file it names exists once the group is built, and that building the
# site alone does not write it.

set -euo pipefail

# Resolve from PATH rather than hardcoding an install location.
BAZEL=${BAZEL:-$(command -v bazel)}

echo "=== Testing the site's default outputs hold no manifest ==="
if $BAZEL cquery --output=files //docs:site 2>/dev/null | grep -q 'lsp_manifest.json$'; then
    echo "ERROR: building //docs:site writes the language server's manifest."
    exit 1
fi
echo "SUCCESS: the manifest is not a default output."

echo "=== Testing the manifest describes each library ==="
$BAZEL build --output_groups=lsp_manifest //docs:site > /dev/null 2>&1
MANIFEST=$($BAZEL cquery --output=files --output_groups=lsp_manifest //docs:site 2>/dev/null | grep 'lsp_manifest.json$')
EXECROOT=$($BAZEL info execution_root 2>/dev/null)
python3 - "$MANIFEST" "$EXECROOT" <<'PY'
import json
import os
import sys

manifest_path, execroot = sys.argv[1], sys.argv[2]
with open(manifest_path) as f:
    manifest = json.load(f)
libraries = {library["label"]: library for library in manifest["libraries"]}

def check(condition, message):
    if not condition:
        print(f"ERROR: {message}")
        sys.exit(1)

check(manifest["version"] == 3, f"version is {manifest['version']}, not 3")
check(manifest["site"]["label"] == "//docs:site", f"site is {manifest['site']['label']}")
check(libraries["//docs/features/text/default_role:configured_docs"]["default_role"] == "any",
      "configured_docs' default_role is not 'any'")
check(libraries["//docs/features/structure/rst_prolog:docs"]["rst_prolog"] == {"source": "docs/features/structure/rst_prolog/prolog.rst"},
      "rst_prolog's prolog is not recorded")
check(libraries["//docs/features/problems/ignored_roles:docs"]["parse_config"] == {"source": "docs/features/problems/ignored_roles/rinx_parser.toml"},
      "ignored_roles' parse_config is not recorded")
check(libraries["//docs/entities:docs"]["entity_schema"] == {"source": "docs/entities/entities.toml", "path": "docs/entities/entities.toml"},
      "the entities library's schema is not recorded")
check(libraries["//docs/features/structure/jinja:docs"]["jinja"], "the jinja library is not recorded as templated")
check("docs/features/shared/picking_rules.rst" in libraries["//docs/features:features"]["parse_data"],
      "the features library's parse_data is not recorded")
relocated = libraries["//docs/features:features"]["relocated"]
check({path for path, file in relocated.items() if "generated" in file} ==
      {"docs/features/data/generated_harvest.csv", "docs/features/structure/generated/generated_note.rst",
       "docs/features/data/generated_apple.svg"},
      "the features library's generated files are not located")
generated_docs = [(src["path"], src["generated"]) for src in libraries["//docs/features/structure/generated:docs"]["srcs"] if "generated" in src]
check(len(generated_docs) == 1 and generated_docs[0][0] == "docs/features/structure/generated/catalog.rst" and
      generated_docs[0][1].endswith("/bin/docs/features/structure/generated/catalog.rst"),
      "the generated document is not located")
check(manifest["site"]["entity_schema"] == {"source": "docs/entities/entities.toml"},
      "the site's schema is not recorded")
check(manifest["site"]["search"] is True, "the site's search is not recorded")
check([inv["name"] for inv in manifest["inventories"]] == ["python"], "the inventories are not recorded")
check(all(name.endswith((".rst", ".md")) for library in manifest["libraries"] for name in library["allowed_docs"]),
      "a declared document is named without its suffix")
check(list(libraries) == sorted(libraries), "the libraries are not sorted by label")

def files(value):
    if isinstance(value, dict) and len({"source", "generated"} & set(value)) == 1:
        yield value
    elif isinstance(value, dict):
        for item in value.values():
            yield from files(item)
    elif isinstance(value, list):
        for item in value:
            yield from files(item)

for file in files(manifest):
    path = file.get("source") or os.path.join(execroot, file["generated"])
    check(os.path.isfile(path), f"the manifest names {file}, which does not exist")
print("SUCCESS: the manifest describes each library, and every file it names exists.")
PY

echo "=== Testing the manifest describes a library's default domain ==="
$BAZEL build --output_groups=lsp_manifest //examples:site > /dev/null 2>&1
EXAMPLES=$($BAZEL cquery --output=files --output_groups=lsp_manifest //examples:site 2>/dev/null | grep 'lsp_manifest.json$')
python3 - "$EXAMPLES" <<'PY'
import json
import sys

libraries = {library["label"]: library for library in json.load(open(sys.argv[1]))["libraries"]}
if libraries["//examples/team_a:docs"]["default_domain"] != "c":
    print("ERROR: team_a's domain is not 'c'")
    sys.exit(1)
if [libraries[label]["namespace"] for label in ("//examples:root_docs", "//examples/team_a:docs")] != ["rinx", "team_a"]:
    print("ERROR: the namespaces are not that of the module and team_a")
    sys.exit(1)
print("SUCCESS: the manifest records a library's default domain and its namespace.")
PY

echo "=== Testing a generated inventory is materialized with the manifest ==="
$BAZEL build --output_groups=lsp_manifest //examples/intersphinx:sibling_site > /dev/null 2>&1
SIBLING=$($BAZEL cquery --output=files --output_groups=lsp_manifest //examples/intersphinx:sibling_site 2>/dev/null | grep 'lsp_manifest.json$')
python3 - "$SIBLING" "$EXECROOT" <<'PY'
import json
import os
import sys

manifest = json.load(open(sys.argv[1]))
generated = [inv["file"]["generated"] for inv in manifest["inventories"] if "generated" in inv["file"]]
if not generated:
    print("ERROR: the sibling site's inventory of //docs:site is not recorded as generated.")
    sys.exit(1)
for path in generated:
    if not os.path.isfile(os.path.join(sys.argv[2], path)):
        print(f"ERROR: the generated inventory {path} was not built with the manifest.")
        sys.exit(1)
print("SUCCESS: a generated inventory is built with the manifest.")
PY

exit 0
