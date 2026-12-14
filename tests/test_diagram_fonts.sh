#!/bin/bash
# test_diagram_fonts.sh
# PlantUML measures every label with a font, so the font is an input of the
# diagram compile, and an undeclared one. Two failures follow from taking it
# from the host (#457):
#
# - On a host with no fonts (a minimal image, a remote-execution worker) Java
#   cannot set up its fonts and every diagram fails with "Fontconfig head is
#   null".
# - Elsewhere the same .puml yields different SVG bytes on machines with
#   different fonts, so a remote-cache hit from one would differ from a local
#   build on another.
#
# The PlantUML tool therefore brings its own font. This compiles one diagram
# on a fresh host without fonts, on a fresh host with the machine's fonts, and
# on a host whose Java font cache those fonts already filled, and asserts all
# three succeed with identical bytes. The last case exists because Java keeps
# what fontconfig told it in ~/.java/fonts and trusts that cache over
# fontconfig itself. Linux only: Java on macOS takes its fonts from CoreText,
# which the tool cannot redirect.

set -euo pipefail

if [ "$(uname -s)" != "Linux" ]; then
    echo "SKIPPED: the bundled font applies to Linux hosts only."
    exit 0
fi

BAZEL=${BAZEL:-bazel}
$BAZEL build //:plantuml_tool > /dev/null 2>&1
TOOL="$($BAZEL info bazel-bin 2>/dev/null)/plantuml_tool"

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

# Plain, bold, italic and monospaced text, so every face the tool maps is used.
cat > "$WORK/fonts.puml" <<'EOF'
@startuml
participant "Plain participant" as A
participant "**Bold** participant" as B
A -> B: //italic// and ""monospaced"" text
note right of B: A note with some longer text in it
@enduml
EOF

# A fontconfig that finds no fonts at all: what a host without fonts looks like
# to Java.
mkdir "$WORK/no_fonts" "$WORK/fc_cache"
cat > "$WORK/no_fonts/fonts.conf" <<EOF
<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><cachedir>$WORK/fc_cache</cachedir></fontconfig>
EOF

# Compiles the diagram into the directory $1, with Java's home directory (and so
# its font cache) at $2 and the environment that follows, and fails the test
# with PlantUML's output if it does not succeed. Java takes `user.home` from
# the password database, not from $HOME, hence JAVA_TOOL_OPTIONS.
compile() {
    local out=$1 java_home=$2
    shift 2
    mkdir -p "$WORK/$out" "$WORK/$java_home"
    if ! output=$(env JAVA_TOOL_OPTIONS="-Duser.home=$WORK/$java_home" "$@" "$TOOL" -tsvg -nometadata -Playout=elk -o "$WORK/$out" "$WORK/fonts.puml" 2>&1); then
        echo "ERROR: PlantUML failed ($out):"
        echo "$output" | head -20
        exit 1
    fi
}

echo "=== Testing that a diagram compiles on a host without fonts ==="
compile without_host_fonts fresh_home FONTCONFIG_FILE="$WORK/no_fonts/fonts.conf"
echo "SUCCESS: The diagram compiled although the host has no fonts."

# Fails the test unless the SVG compiled into $1 is the one compiled without
# the host's fonts.
assert_same_as_without_host_fonts() {
    if cmp -s "$WORK/$1/fonts.svg" "$WORK/without_host_fonts/fonts.svg"; then
        echo "SUCCESS: The SVG is identical to the one compiled without host fonts."
    else
        echo "ERROR: The SVG differs from the one compiled without host fonts."
        echo "       PlantUML measured text with a font the action does not"
        echo "       declare, so the same input gives different bytes on"
        echo "       different machines."
        diff <(grep -o 'textLength="[^"]*"' "$WORK/$1/fonts.svg") \
            <(grep -o 'textLength="[^"]*"' "$WORK/without_host_fonts/fonts.svg") || true
        exit 1
    fi
}

echo "=== Testing that the host's fonts do not change the diagram ==="
compile with_host_fonts cached_home PATH="$PATH"
assert_same_as_without_host_fonts with_host_fonts

echo "=== Testing that Java's cache of the host's fonts does not change it ==="
compile with_cached_host_fonts cached_home FONTCONFIG_FILE="$WORK/no_fonts/fonts.conf"
assert_same_as_without_host_fonts with_cached_host_fonts

exit 0
