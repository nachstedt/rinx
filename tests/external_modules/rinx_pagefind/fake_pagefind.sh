#!/bin/bash
# Called as `rules/pagefind.bzl` calls it: the directory to write, the pages.
mkdir -p "$1"
cut -f 2 "$2" > "$1/pages.txt"
