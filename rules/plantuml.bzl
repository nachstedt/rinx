"""
plantuml_tool rule.

Runs a PlantUML `java_binary` on a Java runtime this repository chooses,
rather than on whatever `--tool_java_runtime_version` the consuming build
happens to set (Bazel's default is JDK 11), and with fonts it brings along,
rather than whatever fonts the host has.

`rinx_site` lays diagrams out with `-Playout=elk`, and the ELK classes
bundled in the PlantUML jar are compiled for Java 21: on an older runtime every
diagram needing a layout fails with `UnsupportedClassVersionError`. A
`.bazelrc` line would fix only this repository, never a module depending on
it, so the runtime is pinned here by a transition on the one dependency edge
that runs PlantUML — no other target's configuration changes. See ADR-012 §8.

PlantUML measures every label with a font, so the font is an input of each
diagram. Taken from the host, it fails every diagram on a host with no fonts
("Fontconfig head is null", #457) and makes the same `.puml` give different
SVGs on machines with different fonts. On Linux, Java asks fontconfig for its
fonts and, when fontconfig finds none, falls back to a `fontconfig.properties`
file naming font files outright. The launcher takes that fallback on every
host: it points `FONTCONFIG_FILE` at a configuration listing no fonts, which
works whether or not the host has `libfontconfig` at all, and names the
bundled DejaVu faces in the properties file. It also gives Java a fresh
`user.home`, since Java caches what fontconfig told it under `~/.java/fonts`
and trusts that cache over fontconfig.

Java on macOS takes its fonts from CoreText instead and ignores both (#462), so
PlantUML does not ask Java for a font at all: `//rules/plantuml:bundled_fonts`
replaces the one class that did, on every platform, and loads the faces from
the directory the launcher names in the `rinx.plantuml.fonts` property. The
above remains for Java itself, which sets up its own fonts before it loads any.
"""

# The oldest runtime the jar's ELK classes load on (class file version 65).
_PLANTUML_JAVA_RUNTIME = "remotejdk_21"
_PLANTUML_JAVA_LANGUAGE = "21"

# Java's logical fonts, each with the bundled face for its plain, bold, italic
# and bold-italic style. PlantUML draws in `SansSerif` unless a diagram names
# another font; `Monospaced` is what its ""monospaced"" markup asks for.
_LOGICAL_FONTS = {
    "dialog": ["DejaVuSans", "DejaVuSans-Bold", "DejaVuSans-Oblique", "DejaVuSans-BoldOblique"],
    "dialoginput": ["DejaVuSansMono", "DejaVuSansMono-Bold", "DejaVuSansMono-Oblique", "DejaVuSansMono-BoldOblique"],
    "monospaced": ["DejaVuSansMono", "DejaVuSansMono-Bold", "DejaVuSansMono-Oblique", "DejaVuSansMono-BoldOblique"],
    "sansserif": ["DejaVuSans", "DejaVuSans-Bold", "DejaVuSans-Oblique", "DejaVuSans-BoldOblique"],
    "serif": ["DejaVuSerif", "DejaVuSerif-Bold", "DejaVuSerif-Italic", "DejaVuSerif-BoldItalic"],
}

_STYLES = ["plain", "bold", "italic", "bolditalic"]

# The properties name the faces under `$fonts`, a path known only at run time.
_LAUNCHER = """#!/usr/bin/env bash
set -euo pipefail

if [[ -d "$0.runfiles" ]]; then
  runfiles="$0.runfiles"
else
  runfiles="${{RUNFILES_DIR:?no runfiles for $0}}"
fi
fonts="$runfiles/{fonts_dir}"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/home" "$tmp/fontconfig_cache"

cat > "$tmp/fonts.conf" <<EOF
<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><cachedir>$tmp/fontconfig_cache</cachedir></fontconfig>
EOF

cat > "$tmp/fontconfig.properties" <<EOF
{properties}EOF

FONTCONFIG_FILE="$tmp/fonts.conf" JAVA_RUNFILES="$runfiles" "$runfiles/{binary}" \\
  "--jvm_flag=-Duser.home=$tmp/home" \\
  "--jvm_flag=-Dsun.awt.fontconfig=$tmp/fontconfig.properties" \\
  "--jvm_flag=-Drinx.plantuml.fonts=$fonts" \\
  "$@"
"""

def _pin_java_runtime_impl(_settings, _attr):
    # Reached from `rinx_site`'s `cfg = "exec"` attribute, so this already is
    # the exec configuration, whose Java runtime is `java_runtime_version`.
    # The language version is pinned with it: a build set to a newer one would
    # compile `//rules/plantuml` to classes this runtime cannot load.
    return {
        "//command_line_option:java_language_version": _PLANTUML_JAVA_LANGUAGE,
        "//command_line_option:java_runtime_version": _PLANTUML_JAVA_RUNTIME,
    }

_pin_java_runtime = transition(
    implementation = _pin_java_runtime_impl,
    inputs = [],
    outputs = [
        "//command_line_option:java_language_version",
        "//command_line_option:java_runtime_version",
    ],
)

def _runfiles_path(workspace_name, short_path):
    """The path of a file below a runfiles directory, given its `short_path`.

    Args:
      workspace_name: the main repository's name, `ctx.workspace_name`.
      short_path: the file's `short_path`, `../<repo>/...` for an external one.

    Returns:
      `<repo>/<path>`, the file's place below `<binary>.runfiles`.
    """
    if short_path.startswith("../"):
        return short_path[len("../"):]
    return workspace_name + "/" + short_path

def _fontconfig_properties(font_dir, faces):
    """A Java `fontconfig.properties` mapping the logical fonts to font files.

    Args:
      font_dir: the directory holding the faces, as the launcher will see it.
      faces: the names of the bundled `.ttf` files, without the extension.

    Returns:
      The file's text, one line per entry.
    """
    for logical, styles in _LOGICAL_FONTS.items():
        for face in styles:
            if face not in faces:
                fail("logical font %s needs %s.ttf, which the fonts do not include" % (logical, face))
    lines = ["version=1", "sequence.allfonts=latin-1"]
    for logical, styles in _LOGICAL_FONTS.items():
        for style, face in zip(_STYLES, styles):
            lines.append("%s.%s.latin-1=%s" % (logical, style, face))
    for face in sorted(faces):
        lines.append("filename.%s=%s/%s.ttf" % (face, font_dir, face))
    return "".join([line + "\n" for line in lines])

def _plantuml_tool_impl(ctx):
    binary = ctx.attr.binary[0][DefaultInfo]
    fonts = [f for f in ctx.files.fonts if f.extension == "ttf"]
    font_dirs = {_runfiles_path(ctx.workspace_name, f.short_path).rpartition("/")[0]: None for f in fonts}
    if len(font_dirs) != 1:
        fail("the fonts must lie in one directory, not %s" % sorted(font_dirs))
    font_dir = font_dirs.keys()[0]

    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.write(
        output = executable,
        content = _LAUNCHER.format(
            fonts_dir = font_dir,
            binary = _runfiles_path(ctx.workspace_name, binary.files_to_run.executable.short_path),
            properties = _fontconfig_properties("$fonts", [f.basename[:-len(".ttf")] for f in fonts]),
        ),
        is_executable = True,
    )
    return [DefaultInfo(
        executable = executable,
        runfiles = ctx.runfiles(files = fonts).merge(binary.default_runfiles),
    )]

plantuml_tool = rule(
    implementation = _plantuml_tool_impl,
    doc = "A PlantUML `java_binary`, always run on the Java runtime its jar needs and with the fonts given here.",
    executable = True,
    attrs = {
        "binary": attr.label(
            mandatory = True,
            executable = True,
            cfg = _pin_java_runtime,
            doc = "The PlantUML `java_binary`.",
        ),
        "fonts": attr.label_list(
            mandatory = True,
            allow_files = True,
            doc = "The DejaVu faces Java's logical fonts map to, all in one directory; files other than `.ttf` are ignored.",
        ),
    },
)
