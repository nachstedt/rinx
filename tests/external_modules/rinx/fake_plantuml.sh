#!/bin/bash
# Called as `rules/site.bzl` calls PlantUML: options, `-o <directory>`, files.
while [ "$1" != "-o" ]; do shift; done
OUT=$2
shift 2
for file in "$@"; do
    echo '<svg xmlns="http://www.w3.org/2000/svg"/>' > "$OUT/$(basename "$file" .puml).svg"
done
