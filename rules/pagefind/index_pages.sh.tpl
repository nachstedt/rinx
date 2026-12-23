#!/usr/bin/env bash
# Builds a full-text search bundle from rendered pages with Pagefind.
#
#   <this script> <output directory> <pages file>
#
# Each line of the pages file is a search file, a tab, and the path below the
# site root of the page it stands for, which becomes the address of its
# results: `bazel-out/.../json.search.html<TAB>library/json.html`. The order of
# the lines does not matter. `run_pagefind` in `//rules:pagefind.bzl` writes it.
#
# A search file needs an outer `<html>` element: Pagefind skips a page without
# one. When no page has a word to index, the bundle is valid and finds nothing.
#
# Pagefind's command line indexes a directory in the order the file system
# lists it and numbers the pages in that order, so the same pages would give
# different bytes on another machine. Its service mode, which its Node.js and
# Python packages use, takes one page after the other instead: here each page
# has a directory of its own, added in the order of the site paths.
#
# Runs on macOS's bash 3.2 and BSD tools too.
set -euo pipefail

# File names are bytes here, and sort the same everywhere.
export LC_ALL=C
umask 022

if [[ $# -ne 2 ]]; then
  echo "usage: $0 <output directory> <pages file>" >&2
  exit 2
fi
output_dir="$1"
pages_file="$2"

if [[ -d "$0.runfiles" ]]; then
  runfiles="$0.runfiles"
else
  runfiles="${RUNFILES_DIR:?no runfiles for $0}"
fi
pagefind="$(cd "$runfiles" && pwd)/{pagefind}"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
# Writing to a Pagefind that died must reach the error message below.
trap '' PIPE

# Prints a request for Pagefind's service, padded to the length every request
# has, so that one `base64` can encode them all.
request() {
  printf '%-150s' "{\"message_id\":0,\"payload\":{$1}}"
}

# What Pagefind answers, encoded, when it indexed the one page of a directory.
one_page_indexed="$(printf '%s' \
  '{"message_id":0,"payload":{"type":"IndexedDir","page_count":1}}' | base64 | tr -d '\n')"

# Indexes `$1/pages/1` to `$1/pages/$2`, each a directory holding one page
# (whose path is the line of that number in `$1/names`), into `$1/bundle`.
# Pagefind runs in `$1`, where no configuration file can be, and without the
# environment, since it reads `PAGEFIND_*`.
index_pages() {
  local work="$1" count="$2" number response answered=0
  mkfifo "$work/requests" "$work/responses"
  (cd "$work" && exec env -i "$pagefind" --service) \
    < "$work/requests" > "$work/responses" 2> "$work/stderr" &
  exec 3> "$work/requests" 4< "$work/responses"

  # The input must stay open until the last answer: Pagefind exits at its end.
  {
    request '"type":"NewIndex","config":{"keep_index_url":true,"logfile":"log"}'
    for ((number = 1; number <= count; number++)); do
      request "\"type\":\"AddDir\",\"index_id\":0,\"path\":\"pages/$number\""
    done
    request '"type":"WriteFiles","index_id":0,"output_path":"bundle"'
  } | base64 | tr -d '\n' | fold -w 200 | tr '\n' ',' >&3 || true
  printf ',' >&3 || true

  # One answer per request, in the same order.
  while ((answered < count + 2)) && IFS= read -r -d , response <&4; do
    if ((answered > 0 && answered <= count)) && [[ "$response" != "$one_page_indexed" ]]; then
      echo "error: Pagefind could not index $(sed -n "${answered}p" "$work/names")" >&2
      break
    fi
    answered=$((answered + 1))
  done
  exec 3>&- 4<&-
  wait $! || true

  if ((answered < count + 2)) || [[ ! -f "$work/bundle/pagefind-entry.json" ]]; then
    echo "error: Pagefind failed to build the search index" >&2
    printf '%s' "${response:-}" | base64 --decode >&2 || true
    echo >&2
    cat "$work/stderr" >&2
    if [[ -f "$work/log" ]]; then cat "$work/log" >&2; fi
    exit 1
  fi
}

mkdir -p "$tmp/site/pages"
sort -t $'\t' -k 2 "$pages_file" > "$tmp/pages"
count=0
previous=""
while IFS=$'\t' read -r search_file site_path; do
  case "/$site_path/" in
    // | //* | */../*)
      echo "error: '$site_path' is not a path below the site root" >&2
      exit 1
      ;;
  esac
  if [[ "$site_path" == "$previous" ]]; then
    echo "error: two search files are given for $site_path" >&2
    exit 1
  fi
  previous="$site_path"
  count=$((count + 1))
  copy="$tmp/site/pages/$count/$site_path"
  mkdir -p "${copy%/*}"
  cp "$search_file" "$copy"
  printf '%s\n' "$site_path" >> "$tmp/site/names"
done < "$tmp/pages"

index_pages "$tmp/site" "$count"
bundle="$tmp/site/bundle"

# An index of no language makes `pagefind.js` throw. Index a page whose only
# word is a letter of Linear A instead, a script nobody can read or types.
if grep -q '"languages":{}' "$bundle/pagefind-entry.json"; then
  mkdir -p "$tmp/empty/pages/1"
  printf '<html><body>\360\220\230\200</body></html>\n' > "$tmp/empty/pages/1/index.html"
  echo "the placeholder page" > "$tmp/empty/names"
  index_pages "$tmp/empty" 1
  bundle="$tmp/empty/bundle"
fi

# What rinx's own search dialog does not load (ADR 053, section 5).
rm -f "$bundle"/pagefind-ui.* "$bundle"/pagefind-modular-ui.* \
  "$bundle"/pagefind-component-ui.* "$bundle"/pagefind-highlight.js

mkdir -p "$output_dir"
cp -R "$bundle/." "$output_dir/"
