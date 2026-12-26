#!/usr/bin/env bash
# Runs one fuzz target for a number of seconds, with the seeds and options it
# needs, so CI's smoke run, the nightly run and a local run cannot differ:
#
#   ./run.sh parse 60
#   ./run.sh lsp_session 600
#   ./run.sh pyconf 60
#   ./run.sh markdown 60
#   ./run.sh parse_markdown 60
#   ./run.sh parse_includes 60
#   ./run.sh expression 60
#
# New inputs collect in corpus/<target>; a crashing one lands in
# artifacts/<target>/, and `cargo fuzz run <target> <file>` replays it.
set -euo pipefail
cd "$(dirname "$0")"

target=$1
seconds=$2
mkdir -p "corpus/$target"
# cargo-fuzz defaults to the triple it was itself built for, which for a
# prebuilt download (as CI installs) is musl, where the sanitizers do not work.
host=$(rustc -vV | sed -n 's/^host: //p')
case "$target" in
  # This repository's own documents as seeds, and markup tokens as a
  # dictionary, so the parser's constructs are reached rather than guessed.
  parse)
    exec cargo fuzz run --target "$host" parse "corpus/parse" ../examples ../docs -- \
      -dict=dictionaries/rst.dict -max_len=4096 -max_total_time="$seconds"
    ;;
  lsp_session)
    exec cargo fuzz run --target "$host" lsp_session "corpus/lsp_session" -- \
      -dict=dictionaries/markdown.dict -len_control=0 -max_len=1024 -max_total_time="$seconds"
    ;;
  # Real `conf.py` files as seeds, so the reader starts from the shapes
  # projects write.
  pyconf)
    exec cargo fuzz run --target "$host" pyconf "corpus/pyconf" ../crates/pyconf/testdata -- \
      -max_len=8192 -max_total_time="$seconds"
    ;;
  # The Markdown this repository has as seeds: `markdown` is the grammar alone,
  # `parse_markdown` what the parser makes of it.
  markdown | parse_markdown)
    exec cargo fuzz run --target "$host" "$target" "corpus/$target" ../docs ../crates/markdown/tests/spec \
      ../crates/markdown/tests/myst ../crates/parser/tests/myst ../crates/parser/tests/twins/samples -- \
      -dict=dictionaries/markdown.dict -max_len=4096 -max_total_time="$seconds"
    ;;
  # Several files in one input, which its seeds and dictionary know how to cut.
  parse_includes)
    exec cargo fuzz run --target "$host" parse_includes "corpus/parse_includes" seeds/parse_includes -- \
      -dict=dictionaries/includes.dict -max_len=4096 -max_total_time="$seconds"
    ;;
  # What an expression of a substitution asks for may be large. It has to be
  # refused soon, long before libFuzzer's own limits of 20 minutes and 2 GB.
  expression)
    exec cargo fuzz run --target "$host" expression "corpus/expression" -- \
      -dict=dictionaries/expression.dict -max_len=1100 -timeout=10 -rss_limit_mb=1024 \
      -max_total_time="$seconds"
    ;;
  *)
    echo "unknown fuzz target '$target'" >&2
    exit 2
    ;;
esac
