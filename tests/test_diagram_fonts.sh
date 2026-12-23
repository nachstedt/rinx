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
# and compares it with the SVG checked in beside it, which every platform must
# reproduce, so Linux and macOS are compared with each other. After a PlantUML
# or font upgrade, look at the difference and copy the new SVG over the old.
#
# On Linux it goes on to compile the diagram on a fresh host without fonts, on
# a fresh host with the machine's fonts, on a host whose Java font cache those
# fonts already filled (Java keeps what fontconfig told it in ~/.java/fonts and
# trusts that cache over fontconfig itself), and with Java's own fonts set to
# others, which is what the tool meets on macOS, where nothing redirects them
# (#462). All must give identical bytes.

set -euo pipefail

BAZEL=${BAZEL:-bazel}
$BAZEL build //:plantuml_tool > /dev/null 2>&1
TOOL="$($BAZEL info bazel-bin 2>/dev/null)/plantuml_tool"
SOURCES="$(cd "$(dirname "$0")" && pwd)/diagram_fonts"

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

# A fontconfig that finds no fonts at all: what a host without fonts looks like
# to Java.
mkdir "$WORK/no_fonts" "$WORK/fc_cache"
cat > "$WORK/no_fonts/fonts.conf" <<CONF
<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><cachedir>$WORK/fc_cache</cachedir></fontconfig>
CONF

# Compiles the diagram into the directory $1, with Java's home directory (and so
# its font cache) at $2, by the command that follows, and fails the test with
# PlantUML's output if it does not succeed. Java takes `user.home` from the
# password database, not from $HOME, hence JAVA_TOOL_OPTIONS.
compile() {
    local out=$1 java_home=$2
    shift 2
    mkdir -p "$WORK/$out" "$WORK/$java_home"
    if ! output=$(env JAVA_TOOL_OPTIONS="-Duser.home=$WORK/$java_home" "$@" -tsvg -nometadata -Playout=elk -o "$WORK/$out" "$SOURCES/fonts.puml" 2>&1); then
        echo "ERROR: PlantUML failed ($out):"
        echo "$output" | head -20
        exit 1
    fi
}

# Fails the test unless the SVG compiled into $1 is the one checked in.
assert_same_as_checked_in() {
    if cmp -s "$WORK/$1/fonts.svg" "$SOURCES/fonts.svg"; then
        echo "SUCCESS: The SVG is the one every platform gives."
    else
        echo "ERROR: The SVG differs from tests/diagram_fonts/fonts.svg."
        echo "       PlantUML measured text with a font the action does not"
        echo "       declare, so the same input gives different bytes on"
        echo "       different machines."
        diff <(grep -o 'textLength="[^"]*"' "$WORK/$1/fonts.svg") \
            <(grep -o 'textLength="[^"]*"' "$SOURCES/fonts.svg") || true
        exit 1
    fi
}

echo "=== Testing that this machine gives the diagram every platform gives ==="
compile with_host_fonts cached_home "$TOOL"
assert_same_as_checked_in with_host_fonts

if [ "$(uname -s)" != "Linux" ]; then
    echo "SKIPPED: the remaining cases replace the fonts of a Linux host."
    exit 0
fi

echo "=== Testing that a diagram compiles on a host without fonts ==="
compile without_host_fonts fresh_home FONTCONFIG_FILE="$WORK/no_fonts/fonts.conf" "$TOOL"
assert_same_as_checked_in without_host_fonts

echo "=== Testing that Java's cache of the host's fonts does not change it ==="
compile with_cached_host_fonts cached_home FONTCONFIG_FILE="$WORK/no_fonts/fonts.conf" "$TOOL"
assert_same_as_checked_in with_cached_host_fonts

echo "=== Testing that Java's own fonts do not change it ==="
# Runs the tool's PlantUML without the launcher that redirects Java's fonts on
# Linux, and has Java draw every logical font in one serif face instead.
RUNFILES="$TOOL.runfiles"
PLANTUML=$(find "$RUNFILES" -name plantuml_binary | head -1)
FONTS=$(dirname "$(find "$RUNFILES" -name DejaVuSans.ttf | head -1)")
{
    echo "version=1"
    echo "sequence.allfonts=latin-1"
    for font in dialog dialoginput monospaced sansserif serif; do
        for style in plain bold italic bolditalic; do
            echo "$font.$style.latin-1=Other"
        done
    done
    echo "filename.Other=$FONTS/DejaVuSerif-Bold.ttf"
} > "$WORK/other_fonts.properties"
compile with_other_java_fonts other_home FONTCONFIG_FILE="$WORK/no_fonts/fonts.conf" JAVA_RUNFILES="$RUNFILES" \
    "$PLANTUML" "--jvm_flag=-Dsun.awt.fontconfig=$WORK/other_fonts.properties" "--jvm_flag=-Drinx.plantuml.fonts=$FONTS"
assert_same_as_checked_in with_other_java_fonts

exit 0
