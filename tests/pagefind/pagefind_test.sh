#!/usr/bin/env bash
# Tests `//rules/pagefind`, both run directly and by an action.
set -euo pipefail

root="$PWD"
export RUNFILES_DIR="$TEST_SRCDIR"
tool="$root/$1"
unsupported="$root/$2"
stuck_tool="$root/$3"
action_bundle="$root/$4"
action_empty_bundle="$root/$5"
cd "$TEST_TMPDIR"

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

page() {
  printf '<html><body><h1 id="h">%s</h1><p>%s</p></body></html>\n' "$1" "$2"
}

# The addresses of a bundle's pages, one per line. A fragment holds one page.
page_urls() {
  local fragment
  for fragment in "$1"/fragment/*.pf_fragment; do
    gzip -dc < "$fragment" | sed 's/.*"url":"\([^"]*\)".*/\1/'
    echo
  done | sed '/^$/d' | LC_ALL=C sort
}

assert_urls() {
  local actual
  actual="$(page_urls "$1")"
  [[ "$actual" == "$2" ]] || fail "$1 holds the pages: $actual, not: $2"
}

# Pagefind's own files the search dialog loads, and none of the others.
assert_bundle_files() {
  local file
  for file in pagefind.js pagefind-worker.js pagefind-entry.json wasm.unknown.pagefind; do
    [[ -s "$1/$file" ]] || fail "$1 lacks $file"
  done
  for file in "$1"/pagefind-*ui.* "$1"/pagefind-highlight.js "$1"/playground; do
    [[ ! -e "$file" ]] || fail "$file was not deleted"
  done
  ls "$1"/pagefind.*.pf_meta "$1"/index/*.pf_index > /dev/null
  assert_notices "$1"
}

# The notices of the projects the bundle's program code is made of, which were
# collected from one version of Pagefind: `rules/pagefind/LICENSES.txt`.
assert_notices() {
  local version
  version="$(sed 's/^{"version":"\([^"]*\)".*/\1/' "$1/pagefind-entry.json")"
  grep -qF "written by Pagefind $version (" "$1/LICENSES.txt" ||
    fail "$1/LICENSES.txt is missing, or not for Pagefind $version"
}

# Given pages whose names have spaces and non-ASCII letters, one read-only,
# and a list in no order
mkdir "in put"
page "Alpha" "shared first" > "in put/ä 1.html"
page "Beta" "shared second" > "in put/2.html"
page "Gamma" "shared third" > "in put/3.html"
chmod 444 "in put/2.html"
{
  printf 'in put/3.html\tz/index.html\n'
  printf 'in put/ä 1.html\tü ber/a & b.html\n'
  printf 'in put/2.html\tindex.html\n'
} > pages

# When they are indexed
mkdir tmp
TMPDIR="$PWD/tmp" "$tool" out pages > log 2>&1 || { cat log; fail "indexing failed"; }

# Then each page is found under its site path, and nothing is printed or left
assert_bundle_files out
assert_urls out "$(printf '%s\n' /%C3%BC%20ber/a%20\&%20b.html /index.html /z/index.html | LC_ALL=C sort)"
[[ ! -s log ]] || fail "a successful run printed: $(cat log)"
[[ -z "$(ls -A tmp)" ]] || fail "the temporary directory was not removed"
[[ "$(ls -ld out/fragment out/pagefind.js | cut -c 1-10 | tr '\n' ' ')" == "drwxr-xr-x -rw-r--r-- " ]] ||
  fail "unexpected permissions: $(ls -l out)"

# Then the index is the one every machine builds. The hash covers the numbers
# Pagefind gives the pages, which its command line takes from the file system.
# Only an upgrade of Pagefind may change it.
expected_hash="unknown_f7177d9c968b035"
grep -q "\"hash\":\"$expected_hash\"" out/pagefind-entry.json ||
  fail "expected the hash $expected_hash: $(cat out/pagefind-entry.json)"

# Given the same pages in another order, a umask, and settings of Pagefind's
# own in the environment and the working directory
sort pages > pages_sorted
mkdir configured
echo 'exclude_selectors = ["p"]' > configured/pagefind.toml
echo 'this is no TOML' > pagefind.toml
# When they are indexed
(umask 077 && PAGEFIND_EXCLUDE_SELECTORS=p PAGEFIND_KEEP_INDEX_URL=false "$tool" out_again pages_sorted)
sed "s|^|$PWD/|" pages > pages_absolute
(cd configured && "$tool" ../out_configured ../pages_absolute)
# Then every byte is the same
diff -r out out_again || fail "the bundle depends on the order or the environment"
diff -r out out_configured || fail "a pagefind.toml changed the bundle"
rm pagefind.toml

# Given no pages, or only pages with nothing to index
: > no_pages
printf '<html><body></body></html>\n' > empty.html
: > blank.html
printf 'empty.html\ta.html\nblank.html\tb.html\n' > empty_pages
for list in no_pages empty_pages; do
  # When they are indexed
  "$tool" "out_$list" "$list" > log 2>&1 || { cat log; fail "indexing $list failed"; }
  # Then the bundle is complete and has the language `pagefind.js` needs
  assert_bundle_files "out_$list"
  grep -q '"languages":{"unknown":{' "out_$list/pagefind-entry.json" || fail "$list: no language"
  [[ ! -s log ]] || fail "a successful run printed: $(cat log)"
done

# Given one empty page among others
printf 'in put/3.html\tc.html\nempty.html\ta.html\n' > some_empty
# When they are indexed
"$tool" out_some_empty some_empty
# Then only the other one is found
assert_urls out_some_empty /c.html

# Given a site path that is not in its one plain spelling
for site_path in "" /a.html //a.html . ./a.html a/./b.html a/. .. ../a.html \
  a/../b.html a/.. a//b.html a.html/ a/; do
  printf 'empty.html\t%s\n' "$site_path" > refused
  # When it is indexed, then the run fails and names it, without Pagefind
  if "$stuck_tool" out_refused refused > log 2>&1; then fail "'$site_path' was accepted"; fi
  grep -qF "error: '$site_path' is not a plain path below the site root" log ||
    fail "'$site_path': $(cat log)"
  ! grep -q 'stand-in started' log || fail "'$site_path' reached Pagefind"
done

# Given two files for one page, when they are indexed, then the run fails and
# names the page, without Pagefind, which would never stop allocating memory
printf 'empty.html\ta.html\nblank.html\ta.html\n' > twice
if "$stuck_tool" out_twice twice > log 2>&1; then fail "two files for one page were accepted"; fi
grep -q '^error: two search files are given for a.html$' log || fail "twice: $(cat log)"
! grep -q 'stand-in started' log || fail "two files for one page reached Pagefind"

# Given names with dots that are plain all the same
printf 'in put/2.html\t.a/..b/c..html\n' > dots
# When they are indexed, then they are accepted
"$tool" out_dots dots
assert_urls out_dots /.a/..b/c..html

# Given a Pagefind that never answers
printf 'empty.html\ta.html\n' > one_page
# When a page is indexed, then the run fails soon and says so
SECONDS=0
if "$stuck_tool" out_stuck one_page > log 2>&1; then fail "a stuck Pagefind succeeded"; fi
((SECONDS < 10)) || fail "a stuck Pagefind was waited for: $SECONDS s"
grep -q '^error: Pagefind stopped answering: nothing for 1 s$' log || fail "stuck: $(cat log)"
grep -q 'stand-in started' log || fail "Pagefind's own output is not shown: $(cat log)"

# Given a search file that does not exist, when it is indexed, then the run
# fails and names it
printf 'missing.html\ta.html\n' > missing
if "$tool" out_missing missing > log 2>&1; then fail "a missing search file was accepted"; fi
grep -q 'missing.html' log || fail "missing: $(cat log)"

# Given a page Pagefind does not index, when it is indexed, then the run fails
# and shows what Pagefind said
printf 'empty.html\ta.txt\n' > no_html
if "$tool" out_no_html no_html > log 2>&1; then fail "indexing no_html succeeded"; fi
grep -q 'could not index a.txt' log || fail "the page is not named: $(cat log)"
grep -q 'Found 0 files' log || fail "Pagefind's own output is not shown: $(cat log)"

# Given a platform without a binary, when the tool runs, then it fails and says
# which platforms there are and how to go without search
if "$unsupported" out_unsupported pages > log 2>&1; then fail "an unsupported platform succeeded"; fi
grep -q 'Linux and macOS, on x86_64 and aarch64' log || fail "no platforms: $(cat log)"
grep -qF '`search = False`' log || fail "no way out: $(cat log)"

# Given bundles built by actions, then they hold their pages
assert_bundle_files "$action_bundle"
assert_urls "$action_bundle" "$(printf '%s\n' /guide/%C3%A4%20b.html /index.html)"
assert_bundle_files "$action_empty_bundle"

echo PASS
