#!/bin/bash
# test_external_modules.sh
# Tests a site that includes the library of another module (ADR-057): its pages
# lie below _external/<module>/, a path in its documents starts in its own
# repository, two sites can share it, and it builds the same in its own
# repository and, as a site of its own, from elsewhere. Tests that the documents
# of both modules name files of the other one (`extdocs:/guide`), and the errors
# about what has no such address, too. In names/ of the main module, libraries with
# a namespace each define the same label, term, object, option, module and equation.
#
# tests/external_modules/ holds the modules, which are copied before they are
# built. They need this repository's rules in a module that is not the root, and
# there Bazel would compile rinx again. Their `rinx` therefore has the real rules
# and the binary built here, and stand-ins for PlantUML and Pagefind.

set -euo pipefail

# Resolve from PATH rather than hardcoding an install location.
BAZEL=${BAZEL:-$(command -v bazel)}

$BAZEL build //:rinx > /dev/null 2>&1
RINX=$PWD/$($BAZEL cquery --output=files //:rinx 2>/dev/null | grep -v -- "-exec/" | head -n 1)

WORK=$(mktemp -d)
MODULES=$WORK/modules
cleanup() {
    for module in main extdocs; do
        (cd "$MODULES/$module" && $BAZEL clean --expunge > /dev/null 2>&1) || true
    done
    chmod -R u+w "$WORK"
    rm -rf "$WORK"
}
trap cleanup EXIT

cp -r tests/external_modules "$MODULES"
mkdir "$MODULES/rinx/rules"
# What is in both modules: documents in cross/ that name the other one's shared/.
for names in "main maindocs extdocs renamed" "extdocs extdocs maindocs maindocs"; do
    read -r module own other repository <<< "$names"
    cp -r "$MODULES/both/." "$MODULES/$module/"
    find "$MODULES/$module"/{cross,shared} -type f -exec \
        sed -i.tmp "s/OWN/$own/g; s/OTHER/$other/g; s/REPOSITORY/$repository/g" {} +
    find "$MODULES/$module" -name '*.tmp' -delete
done
cp -r assets templates defs.bzl providers.bzl "$MODULES/rinx/"
cp rules/*.bzl "$MODULES/rinx/rules/"
touch "$MODULES/rinx/rules/BUILD.bazel"
mkdir "$MODULES/rinx/scripts"
touch "$MODULES/rinx/scripts/BUILD.bazel"
mv "$MODULES/rinx_pagefind" "$MODULES/rinx/rules/pagefind"
cp "$RINX" "$MODULES/rinx/rinx_binary"
for module in main extdocs; do
    cp .bazelversion "$MODULES/$module/"
done

fail() {
    echo "ERROR: $1"
    [ $# -lt 2 ] || tail -40 <<< "$2"
    exit 1
}

# build <what it shows> <bazel arguments...>, in the current directory.
build() {
    local what=$1 output
    shift
    output=$($BAZEL build "$@" 2>&1) || fail "$what does not build:" "$output"
}

# expect_failure <text> <target>: the build fails, saying <text>.
expect_failure() {
    local output
    if output=$($BAZEL build --nobuild "$2" 2>&1); then
        fail "$2 builds, but should fail with: $1"
    fi
    grep -qF -- "$1" <<< "$output" || fail "$2 fails, but does not say: $1" "$output"
}

expect_file() {
    [ -f "$1" ] || fail "there is no $1"
}

expect_text() {
    grep -qF -- "$2" "$1" || fail "$1 does not have: $2, but:" "$(tail -c 2000 "$1")"
}

# check_pages <directory>: the pages of extdocs, below <directory> of a site,
# have everything their paths name.
check_pages() {
    local root=$1 page text
    for page in index guide/paths guide/written guide/made guide/drawn; do
        expect_file "$root/$page.html"
    done
    for text in FROM-THE-ROOT FROM-A-NEIGHBOUR FROM-BESIDE FROM-A-TEMPLATE FROM-THE-PROLOG \
        cella cellb 'href="../index.html"' 'href="written.html"' 'src="data:image/svg+xml;base64,'; do
        expect_text "$root/guide/paths.html" "$text"
    done
    for text in FROM-THE-ROOT 'href="../index.html"' 'href="paths.html"'; do
        expect_text "$root/guide/written.html" "$text"
    done
}

# check_assets <site> <directory>: the files of extdocs are bundled below it.
check_assets() {
    local file
    for file in _images/$2img/{a,b,made}.svg _downloads/$2data/{a,b}.csv; do
        expect_file "$1/$file"
    done
}

# check_cross <site> <directory> <other directory> <module> <other module>: the
# documents of cross/ below <directory> reach the files of the other module.
check_cross() {
    local site=$1 there=$3 own=$4 other=$5 up=../ index markdown text
    [ -z "$2" ] || up=../../../
    index=$site/$2cross/index.html
    markdown=$site/$2cross/markdown.html
    for text in "href=\"${up}${there}shared/page.html\"" "href=\"${up}${there}shared/titled.html\"" \
        "href=\"${up}${there}shared/many/one.html\"" "src=\"${up}_images/${there}shared/a.svg\"" \
        "href=\"${up}_downloads/${there}shared/rows.csv\"" "PART-OF-$other" "BESIDE-IN-$other" \
        "LISTING-OF-$other"; do
        expect_text "$index" "$text"
        expect_text "$markdown" "$text"
    done
    for text in 'href="markdown.html"' "ROW-OF-$other" "TEMPLATE-OF-$other" "NESTED-IN-$other" "FILE-OF-$own" \
        'src="data:image/svg+xml;base64,' '>Renamed<'; do
        expect_text "$index" "$text"
    done
    expect_text "$markdown" 'href="index.html"'
    expect_text "$markdown" "<em>MD-OF-$other</em>"
    expect_file "$site/_images/${there}shared/a.svg"
    expect_file "$site/_downloads/${there}shared/rows.csv"
    expect_file "$site/${there}shared/many/one.html"
}

cd "$MODULES/main"
CANONICAL=$($BAZEL mod dump_repo_mapping "" 2>/dev/null | python3 -c 'import json, sys; print(json.load(sys.stdin)["assets"])')
THEIRS=$($BAZEL mod dump_repo_mapping "extdocs+" 2>/dev/null | python3 -c 'import json, sys; print(json.load(sys.stdin)["assets"])')
sed -i.tmp "s|CANONICAL|$CANONICAL|" index.rst
sed -i.tmp "s|CANONICAL|$THEIRS|" ../extdocs/foreign/index.rst
rm index.rst.tmp ../extdocs/foreign/index.rst.tmp

echo "=== Testing a site with the library of another module ==="
build "the site" //:site --output_groups=+warnings,+lsp_manifest
SITE=bazel-bin/site_site_out
check_pages "$SITE/_external/extdocs"
check_assets "$SITE" _external/extdocs/
expect_file "$SITE/guide/index.html"
expect_text "$SITE/index.html" 'href="_external/extdocs/guide/paths.html#ext-paths"'
expect_text "$SITE/index.html" FROMELSEWHERE
expect_text "$SITE/guide/index.html" 'src="../_images/guide/a.svg"'
expect_text "$SITE/_external/extdocs/guide/paths.html" 'src="../../../_images/_external/extdocs/img/a.svg"'
expect_text "$SITE/_external/extdocs/guide/paths.html" 'href="../../../_downloads/_external/extdocs/data/a.csv"'
expect_text "$SITE/_external/extdocs/foreign/index.html" FROMELSEWHERE
expect_file "$SITE/_downloads/_external/extdocs/external/$THEIRS/rows.csv"
expect_text "$SITE/_search/pages.txt" _external/extdocs/guide/paths.html
[ -n "$(find "$SITE/_images" -maxdepth 1 -name '*.svg')" ] || fail "the diagram is not bundled"
[ ! -s bazel-bin/site.warnings.txt ] || fail "the site has warnings:" "$(cat bazel-bin/site.warnings.txt)"
if [ -n "$(find "$SITE/" -name '*renamed*' -o -name 'extdocs+')" ] ||
    grep -rlE '(href|src)="[^"]*(renamed|extdocs\+/)' "$SITE" --include=*.html --include=*.js; then
    fail "an address has a name other than the one the module gives itself"
fi
echo "SUCCESS: its pages are below _external/extdocs/, with all that they name."

echo "=== Testing the documents of both modules name files of the other ==="
check_cross "$SITE" "" _external/extdocs/ maindocs extdocs
check_cross "$SITE" _external/extdocs/ "" extdocs maindocs
build "the site with entities of extdocs" //imports:site
for text in PATH_R_1 KEY_R_1 IMPORTED-FROM-extdocs; do
    expect_text bazel-bin/imports/site_site_out/imports/index.html "$text"
done
# The `.ast` is the one of the site above, where maindocs has the root.
build "a site of extdocs that names files of this module" @renamed//cross:site --output_groups=+warnings
CROSS=bazel-bin/external/extdocs+/cross/site
check_cross "${CROSS}_site_out" "" _external/maindocs/ extdocs maindocs
[ ! -s "$CROSS.warnings.txt" ] || fail "the site has warnings:" "$(cat "$CROSS.warnings.txt")"
echo "SUCCESS: each construct follows a path into the other module, in every site."

echo "=== Testing the language server reads that site as it is built ==="
# The server finds other repositories under the execution root, which is the
# workspace for --check.
VIEW=$WORK/view
mkdir "$VIEW"
cp -r MODULE.bazel BUILD.bazel index.rst guide cross shared "$VIEW/"
ln -s "$($BAZEL info output_base 2>/dev/null)/external" "$VIEW/external"
ln -s "$PWD/bazel-out" "$VIEW/bazel-out"
REPORT=$("$RINX" lsp --check "$VIEW" --manifest bazel-bin/site.lsp_manifest.json)
python3 - "$REPORT" <<'PY' || fail "the language server reports:" "$REPORT"
import json
import sys

report = json.loads(sys.argv[1])
# Every document of the site: seven here, eleven there.
sys.exit(report["documents"] != 19 or any(report["published"].values()))
PY
echo "SUCCESS: the server finds no problem either."

echo "=== Testing a second site with the same library ==="
build "the second site" //:site //other:site --output_groups=+warnings
check_pages bazel-bin/other/site_site_out/_external/extdocs
# A glob in it that matched pages of extdocs would list those a second time.
[ ! -s bazel-bin/other/site.warnings.txt ] ||
    fail "the second site has warnings:" "$(cat bazel-bin/other/site.warnings.txt)"
echo "SUCCESS: both sites build, and a glob stays in its own repository."

echo "=== Testing the other module's own site, built from here ==="
build "the site of extdocs" @renamed//:site --output_groups=+lsp_manifest
OWN=bazel-bin/external/extdocs+/site_site_out
check_pages "$OWN"
check_assets "$OWN" ""
[ ! -e "$OWN/_external" ] || fail "the pages of the site's own module are not at its root"
python3 - bazel-bin/external/extdocs+/site.lsp_manifest.json <<'PY' || fail "the manifest names documents otherwise"
import json
import sys

(library,) = json.load(open(sys.argv[1]))["libraries"]
names = [src["path"] for src in library["srcs"]] + library["images"] + library["allowed_docs"]
sys.exit(any(name.startswith("_external") for name in names) or "guide/paths.rst" not in names)
PY
echo "SUCCESS: its pages keep their addresses."

echo "=== Testing labels of several namespaces ==="
# expect_links <number> <page> <address>: the page has so many links there.
expect_links() {
    local number
    number=$({ grep -oF "href=\"$3\"" "$2" || true; } | wc -l)
    [ "$number" = "$1" ] || fail "$2 has $number links to $3, not $1:" "$(grep -F 'installation' "$2")"
}
build "the site with three namespaces" //names:site --output_groups=+warnings,+inventory
NAMES=bazel-bin/names/site_site_out
[ ! -s bazel-bin/names/site.warnings.txt ] ||
    fail "the site has warnings:" "$(cat bazel-bin/names/site.warnings.txt)"
expect_links 4 "$NAMES/names/index.html" "index.html#installation"
expect_links 7 "$NAMES/names/index.html" "../_external/extdocs/index.html#installation"
expect_links 2 "$NAMES/names/index.html" "handbook/index.html#installation"
expect_links 1 "$NAMES/names/index.html" "../_external/extdocs/index.html#ext-home"
expect_links 3 "$NAMES/names/markdown.html" "index.html#installation"
expect_links 6 "$NAMES/names/markdown.html" "../_external/extdocs/index.html#installation"
expect_links 2 "$NAMES/names/markdown.html" "handbook/index.html#installation"
expect_links 1 "$NAMES/names/handbook/index.html" "index.html#installation"
expect_links 1 "$NAMES/names/handbook/index.html" "../index.html#installation"
expect_links 1 "$NAMES/names/shared/index.html" "../../_external/extdocs/index.html#installation"
expect_links 1 "$NAMES/names/shared/index.html" "../../_external/extdocs/guide/paths.html#ext-paths"
expect_links 1 "$NAMES/_external/extdocs/index.html" "index.html#installation"
build "a project that links into the site" //names:reader_site
READER=bazel-bin/names/reader_site_site_out/names/reader.html
expect_links 1 "$READER" "https://manual/names/index.html#installation"
expect_links 1 "$READER" "https://manual/_external/extdocs/index.html#installation"
expect_links 1 "$READER" "https://manual/names/handbook/index.html#installation"
expect_links 1 "$READER" "https://manual/_external/extdocs/guide/paths.html#ext-paths"
echo "SUCCESS: each prefix leads to one, and without a prefix the own one is found."

echo "=== Testing labels that need no prefix ==="
build "the site that lists labels" //names:listed_site --output_groups=+warnings
LISTED=bazel-bin/names/listed_site.warnings.txt
for text in "names/index.rst: target.duplicate-name: Target 'installation' is also defined in" \
    "names/handbook/index.rst: target.duplicate-name: Target 'installation' is also defined in" \
    "external/extdocs+/index.rst: target.duplicate-name: Target 'installation' is also defined in" \
    "unprefixed_types lists 'std:label'" "broken ambiguous target 'installation'"; do
    expect_text "$LISTED" "$text"
done
if grep -F "broken ref 'extdocs:installation'" "$LISTED"; then
    fail "a prefix does not tell listed labels apart"
fi
expect_links 7 bazel-bin/names/listed_site_site_out/names/index.html "../_external/extdocs/index.html#installation"
# Only these documents, as the server reports on all it finds.
NAMES_VIEW=$WORK/names_view
mkdir "$NAMES_VIEW"
cp -rP MODULE.bazel BUILD.bazel names "$VIEW/external" "$VIEW/bazel-out" "$NAMES_VIEW/"
rm "$NAMES_VIEW/names/reader.rst"
for site in site listed_site listed_families_site; do
    build "its manifest" "//names:$site" --output_groups=+lsp_manifest,+warnings
    REPORT=$("$RINX" lsp --check "$NAMES_VIEW" --manifest "bazel-bin/names/$site.lsp_manifest.json")
    python3 - "$REPORT" "bazel-bin/names/$site.warnings.txt" <<'PY' || fail "the language server reports otherwise for $site:" "$REPORT"
import collections
import json
import sys

published = json.loads(sys.argv[1])["published"]
editor = collections.Counter(finding["code"] for findings in published.values() for finding in findings)
build = collections.Counter(line.split(": ")[2] for line in open(sys.argv[2]))
sys.exit(editor != build)
PY
done
cp names/index.rst names/BUILD.bazel names/rinx.toml "$WORK/"
printf '\n:ref:`ext-paths`\n' >> names/index.rst
expect_failure_of() {
    local output
    if output=$($BAZEL build "$2" 2>&1); then
        fail "$2 builds, but should fail with: $1"
    fi
    grep -qF -- "$1" <<< "$output" || fail "$2 fails, but does not say: $1" "$output"
}
expect_failure_of "broken ref 'ext-paths' (the namespace 'extdocs' has it as std:label: write 'extdocs:ext-paths', or add 'std:label' to unprefixed_types in rinx.toml)" //names:site
cp names/listed.toml names/rinx.toml
build "the same with labels listed" //names:listed_site
expect_links 1 bazel-bin/names/listed_site_site_out/names/index.html "../_external/extdocs/guide/paths.html#ext-paths"
cp "$WORK/index.rst" "$WORK/rinx.toml" names/
echo "SUCCESS: they are found everywhere, and one defined twice is reported."

echo "=== Testing the other names of several namespaces ==="
OF_EXT=../_external/extdocs/families.html
# expect_families <page> <anchor> <links to the own one> <links to that of extdocs>
expect_families() {
    expect_links "$3" "$1" "families.html#$2"
    expect_links "$4" "$1" "$OF_EXT#$2"
}
build "the site with three namespaces" //names:site
PAGE=$NAMES/names/families.html
expect_families "$PAGE" term-installer 3 3
expect_families "$PAGE" py:module:pkg 1 1
expect_families "$PAGE" py:function:pkg.run 3 3
expect_families "$PAGE" py:method:pkg.Runner.start 1 1
expect_families "$PAGE" std:cmdoption:tool.--all 2 2
expect_families "$PAGE" equation-euler 2 2
expect_families "$PAGE" term-ext-word 0 1
expect_families "$PAGE" py:module:extpkg 0 1
expect_families "$PAGE" py:function:extpkg.walk 0 1
expect_families "$PAGE" std:cmdoption:exttool.--deep 0 1
expect_families "$PAGE" equation-ext-euler 0 1
expect_families "$NAMES/names/markdown.html" term-installer 0 1
expect_families "$NAMES/names/markdown.html" py:function:pkg.run 1 2
expect_families "$NAMES/names/markdown.html" std:cmdoption:tool.--all 0 1
expect_families "$NAMES/names/markdown.html" equation-euler 0 1
if grep 'extdocs:[a-z]' <(sed 's/<[^>]*>//g' "$PAGE"); then
    fail "a link shows the prefix"
fi
for text in '<code class="xref">pkg</code></a> (extdocs)' '<code class="xref">pkg</code></a> (maindocs)'; do
    expect_text "$NAMES/py-modindex.html" "$text"
done
for name in term-installer py:function:pkg.run std:cmdoption:tool.--all; do
    expect_links 1 "$READER" "https://manual/names/families.html#$name"
    expect_links 1 "$READER" "https://manual/_external/extdocs/families.html#$name"
done
for name in term-ext-word py:module:extpkg; do
    expect_links 1 "$READER" "https://manual/_external/extdocs/families.html#$name"
done
echo "SUCCESS: terms, modules, objects, options and equations follow the same rules."

echo "=== Testing other names that need no prefix ==="
FAMILIES=bazel-bin/names/listed_families_site.warnings.txt
build "the site that lists all but labels" //names:listed_families_site --output_groups=+warnings
for document in names/families.rst external/extdocs+/families.rst; do
    for text in "glossary.duplicate-term: Glossary term 'installer'" \
        "object.duplicate-description: py:module 'pkg'" \
        "object.duplicate-description: py:function 'pkg.run'" \
        "object.duplicate-description: std:cmdoption 'tool.--all'"; do
        expect_text "$FAMILIES" "$document: $text is also"
    done
    for target in installer pkg pkg.run "tool --all"; do
        grep -F "$document:" "$FAMILIES" | grep -qF "ambiguous target '$target'" ||
            fail "'$target' is not ambiguous in $document:" "$(cat "$FAMILIES")"
    done
done
if grep -E "broken [a-z ]*'extdocs:|euler|installation" "$FAMILIES"; then
    fail "a prefix, or a name of a type that is not listed, is reported"
fi
cp names/families.rst "$WORK/"
printf '\n:term:`ext word` :py:mod:`extpkg` :py:func:`extpkg.walk` :option:`exttool --deep` :eq:`ext-euler`\n' >> names/families.rst
build "names of the other module, without a prefix" //names:listed_site --output_groups=+warnings
for text in "broken term 'ext word' (the namespace 'extdocs' has it as std:term: write 'extdocs:ext word', or add 'std:term' to unprefixed_types" \
    "broken domain object 'extpkg' (referenced as py:module; the namespace 'extdocs' has it as py:module: write 'extdocs:extpkg', or add 'py:module'" \
    "broken domain object 'extpkg.walk' (referenced as py:function; the namespace 'extdocs' has it as py:function: write 'extdocs:extpkg.walk', or add 'py:function'" \
    "broken option 'exttool --deep' (the namespace 'extdocs' has it as std:cmdoption: write 'extdocs:exttool --deep', or add 'std:cmdoption'" \
    "broken equation 'ext-euler' (the namespace 'extdocs' has it as an equation: write 'extdocs:ext-euler')"; do
    expect_text "$LISTED" "$text"
done
build "the same with their types listed" //names:listed_families_site --output_groups=+warnings
PAGE=bazel-bin/names/listed_families_site_site_out/names/families.html
for name in term-ext-word py:module:extpkg py:function:extpkg.walk std:cmdoption:exttool.--deep; do
    expect_families "$PAGE" "$name" 0 2
done
expect_families "$PAGE" equation-ext-euler 0 1
expect_text "$FAMILIES" "broken equation 'ext-euler'"
cp "$WORK/families.rst" names/
echo "SUCCESS: listed types are found everywhere, and an equation never without its prefix."

echo "=== Testing what cannot be a namespace ==="
sed -i.tmp 's|namespace = "handbook"|namespace = "hand:book"|' names/BUILD.bazel
expect_failure "the namespace 'hand:book' has a character it cannot have" //names:site
cp "$WORK/BUILD.bazel" names/
sed -i.tmp 's|namespace = "handbook"|namespace = ""|' names/BUILD.bazel
expect_failure '`namespace` cannot be empty' //names:site
cp "$WORK/BUILD.bazel" names/
sed -i.tmp 's|namespace = "handbook"|namespace = select({"//conditions:default": ""})|' names/BUILD.bazel
expect_failure '`namespace` cannot be empty' //names:site
cp "$WORK/BUILD.bazel" names/
sed -i.tmp 's|namespace = "handbook"|namespace = select({"//conditions:default": None})|' names/BUILD.bazel
expect_failure '`namespace` cannot be empty, nor None in a select()' //names:site
cp "$WORK/BUILD.bazel" names/
sed -i.tmp 's|inventory_name = "manual"|inventory_name = "reader"|' names/BUILD.bazel
expect_failure_of "'reader' is the name of an inventory and the namespace of 'names/reader.rst'" //names:reader_site
cp "$WORK/BUILD.bazel" names/
rm names/BUILD.bazel.tmp
echo "SUCCESS: a character with a meaning, an empty one and the name of an inventory are refused."

echo "=== Testing what has no address ==="
expect_failure "is no module of its own" //:no_module_site
expect_failure "bazel_dep" //:extension_site
mkdir _external
echo '<svg/>' > _external/a.svg
sed -i.tmp 's|"guide/a.svg"|"guide/a.svg", "_external/a.svg"|' BUILD.bazel
expect_failure "'_external/a.svg' is in the top-level directory '_external'" //:site
mv BUILD.bazel.tmp BUILD.bazel
echo "SUCCESS: a repository that is no module and a directory _external are refused."

echo "=== Testing what messages call a file of the other module ==="
cp -r ../extdocs ../extdocs_unchanged
sed -i.tmp 's|strict_links = True|strict_links = False|' BUILD.bazel ../extdocs/BUILD.bazel
printf '\n.. nonsense::\n' >> ../extdocs/guide/paths.rst
printf '\n:ref:`nowhere`\n' >> ../extdocs/from_root.txt
printf '\n.. _ext-home:\n\nAgain\n-----\n' >> ../extdocs/guide/drawn.rst
# expect_report <site> <report>: both the build and its report name the files so.
expect_report() {
    local output text
    output=$($BAZEL build "$1" --output_groups=+warnings 2>&1) || fail "$1 does not build:" "$output"
    for text in \
        "warning: external/extdocs+/guide/paths.rst:28:1: directive.unknown" \
        "warning: external/extdocs+/from_root.txt:5:1 (included from external/extdocs+/guide/paths.rst): link.broken-ref" \
        "warning: external/extdocs+/index.rst: target.duplicate-name: Target 'ext-home' is also defined in 'external/extdocs+/guide/drawn.rst'"; do
        expect_text "$2" "$text"
    done
    if grep -F _external/ "$2"; then
        fail "a warning names a file that is nowhere"
    fi
    # The parse is shared by the sites, so only the first one prints its warning.
    grep -qF "warning: external/extdocs+/index.rst: target.duplicate-name" <<< "$output" ||
        fail "the index of $1 prints another path:" "$output"
}
expect_report //:site bazel-bin/site.warnings.txt
# Its own files are in another repository for the site of extdocs, too.
expect_report @renamed//:site bazel-bin/external/extdocs+/site.warnings.txt
if grep -rlF 'extdocs+/' bazel-bin/site.project.index bazel-bin/site_site_out \
    bazel-bin/external/extdocs+/{index.ast,guide/paths.ast}; then
    fail "a path of Bazel's reached an output"
fi
# expect_error <text>: the site fails, saying <text>.
expect_error() {
    local output
    if output=$($BAZEL build //:site 2>&1); then
        fail "the site builds, but should fail with: $1"
    fi
    grep -qF -- "$1" <<< "$output" || fail "the site fails, but does not say: $1" "$output"
}
printf '\n.. image:: none.svg\n' >> ../extdocs/guide/drawn.rst
expect_error "error: external/extdocs+/guide/drawn.rst:13:1: image.undeclared: image external/extdocs+/guide/none.svg"
printf '\n.. toctree::\n\n   extdocs:/none\n' >> ../extdocs/guide/drawn.rst
expect_error "error: external/extdocs+/guide/drawn.rst:17:4: toctree.undeclared-dependency: toctree entry 'extdocs:/none'"
rm -r ../extdocs
mv ../extdocs_unchanged ../extdocs
mv BUILD.bazel.tmp BUILD.bazel
echo "SUCCESS: they have Bazel's path, and an author's own paths stay as written."

echo "=== Testing a path above the repository of the other module ==="
echo '.. image:: ../../extdocs/img/a.svg' >> ../extdocs/guide/paths.rst
if OUTPUT=$($BAZEL build //:site 2>&1); then
    fail "a path above the other repository builds"
fi
grep -q 'error: external/extdocs+/guide/paths.rst:[0-9:]* image.above-source-root' <<< "$OUTPUT" ||
    fail "the build fails, but not with image.above-source-root:" "$OUTPUT"
sed -i.tmp '$d' ../extdocs/guide/paths.rst
rm ../extdocs/guide/paths.rst.tmp
echo "SUCCESS: it is refused, as one above the main repository is."

echo "=== Testing what is said of a path into another module that leads nowhere ==="
# expect_refused <text> <construct>: a page here with it fails the site, saying <text>.
expect_refused() {
    cp guide/index.rst "$WORK/index.rst"
    printf '\n%b\n' "$2" >> guide/index.rst
    expect_error "$1"
    cp "$WORK/index.rst" guide/index.rst
}
INSTEAD="a path into another module starts with the module's name — write"
expect_refused "guide/index.rst:8:1: image.undeclared: image extdocs:/img/none.svg was not" \
    ".. image:: extdocs:/img/none.svg"
expect_refused "no images of a module 'typo'" ".. image:: typo:/img/a.svg"
expect_refused "no page of a module 'renamed'" ":doc:\`renamed:/index\`"
expect_refused "no parse_data of a module 'typo'" ".. include:: typo:/a.txt"
expect_refused "guide/index.rst:8:1: include.file-unreadable: include: cannot read 'extdocs:/shared/part.txt'" \
    ".. include:: extdocs:/shared/part.txt"
for old in /external/extdocs+/ /_external/extdocs/; do
    expect_refused "$INSTEAD 'extdocs:/img/a.svg'" ".. image:: ${old}img/a.svg"
    expect_refused "$INSTEAD 'extdocs:/data/a.csv'" ":download:\`${old}data/a.csv\`"
    expect_refused "$INSTEAD 'extdocs:/from_root.txt'" ".. include:: ${old}from_root.txt"
    expect_refused "$INSTEAD 'extdocs:/guide/paths'" ":doc:\`${old}guide/paths\`"
    expect_refused "$INSTEAD 'extdocs:/guide/paths'" ".. toctree::\n\n   ${old}guide/paths"
done
expect_refused "'../_external/extdocs/from_root.txt': $INSTEAD 'extdocs:/from_root.txt'" \
    ".. include:: ../_external/extdocs/from_root.txt"
echo "SUCCESS: the messages name the module, and what to write in place of its directory."

echo "=== Testing two versions of one module ==="
cp MODULE.bazel BUILD.bazel "$WORK/"
REGISTRY=$WORK/registry
for version in 1.0 2.0; do
    entry=$REGISTRY/modules/extdocs/$version
    mkdir -p "$entry"
    cp -r ../extdocs "../extdocs_$version"
    sed "s|^module(.*|module(name = \"extdocs\", version = \"$version\")|" ../extdocs/MODULE.bazel |
        grep -v 'extension\|use_repo(' > "$entry/MODULE.bazel"
    cp "$entry/MODULE.bazel" "../extdocs_$version/MODULE.bazel"
    echo "{\"type\": \"local_path\", \"path\": \"$MODULES/extdocs_$version\"}" > "$entry/source.json"
done
echo '{}' > "$REGISTRY/bazel_registry.json"
python3 - <<'PY'
import re

with open("MODULE.bazel") as file:
    module = file.read()
module = re.sub(r'local_path_override\(\s*module_name = "extdocs",[^)]*\)', """
multiple_version_override(
    module_name = "extdocs",
    versions = ["1.0", "2.0"],
)
bazel_dep(name = "extdocs", version = "2.0", repo_name = "newer")
""", module)
module = re.sub(r"generated = use_extension.*", "", module, flags=re.S)
with open("MODULE.bazel", "w") as file:
    file.write(module)
with open("BUILD.bazel") as file:
    build = file.read()
build = build.replace('"@renamed//:docs"', '"@renamed//:docs", "@newer//:docs"')
build = build[: build.index("# Each fails")]
with open("BUILD.bazel", "w") as file:
    file.write(build)
PY
echo "common --registry=file://$REGISTRY --registry=https://bcr.bazel.build" > .bazelrc
expect_failure "two versions of the module 'extdocs'" //:site
cp "$WORK/MODULE.bazel" "$WORK/BUILD.bazel" .
rm .bazelrc
echo "SUCCESS: two versions are refused."

echo "=== Testing the module in its own repository ==="
cd "$MODULES/extdocs"
cat >> MODULE.bazel <<'MODULE'

local_path_override(
    module_name = "rinx",
    path = "../rinx",
)

local_path_override(
    module_name = "maindocs",
    path = "../main",
)
MODULE
build "the module's own site" //:site
check_pages bazel-bin/site_site_out
check_assets bazel-bin/site_site_out ""
build "its site that names files of maindocs" //cross:site
check_cross bazel-bin/cross/site_site_out "" _external/maindocs/ extdocs maindocs
# A main repository needs no name for its own paths. maindocs depends on this
# module by its name, so it has to go.
python3 - <<'PY'
import re

with open("MODULE.bazel") as file:
    module = file.read()
module = module.replace('bazel_dep(name = "maindocs")', "")
module = re.sub(r'local_path_override\(\s*module_name = "maindocs",[^)]*\)', "", module)
with open("MODULE.bazel", "w") as file:
    file.write(module)
PY
sed -i.tmp 's|^module(name = "extdocs", version = "1.0")$|module()|' MODULE.bazel
grep -q '^module()$' MODULE.bazel || fail "the module still has its name"
build "the site of a main repository without a name" //:site
echo "SUCCESS: it builds unchanged, and with no name as well."

exit 0
