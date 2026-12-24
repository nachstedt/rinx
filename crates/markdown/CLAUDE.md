# Notes on the Markdown grammar (`rinx_markdown`)

- **markdown-it-py 4.4 is the specification**, also where it differs from CommonMark. The files in `blocks/` have its rules' names, and the comments name its variables (`bMarks`, `sCount`); compare with its source before changing a rule. `tests/spec/README.md` says how to regenerate what it reads.
- A rule comes in two parts: `starts`, whether it ends a block above it (markdown-it's `silent` mode), and `read`. Its place in `Rule::ALL` and its row in `can_end` decide the rest.
- **What a rule looks at beyond the lines it takes must not add up**: `tests/growth.rs` repeats such text. A quote looks for its last line before its content is read, so `Layers` keeps what it found for the next quote, and lines below a deep quote are kept once rather than per level; its module comment explains when that holds.
- `Text` never copies the source: every line is a slice with its place, and `tests/slices/` checks that for each text of the suite, the property tests and the fuzzer. Give any new piece of the tree a `Slice` or `ZeroBasedSpan`, and a check there. `Text::positions` finds the place of an offset without counting along the line.
- A line may start inside a tab, of which `padding` spaces are left: text and place are then those after the tab.
- Lines and columns count from 0 here and from 1 in `rinx_ast`; the types are named `ZeroBased…` for that, and the lowering is to convert them in one function.
- `inlines.rs` says how the markup within a text is read: three passes, each linear. A rule for it takes its place at the character it starts with, in `tokenize` and `starts_markup`; delimiters like `~~` join `balance_pairs`. Brackets are judged when they close, so whatever may follow `]` is decided in `link::close`.
- Where the rules for markup deviate from markdown-it, `inlines/link.rs` says so. Where markdown-it deviates from CommonMark, `tests/pulldown.rs` lists it in `KNOWN_DIFFERENCES`.
- Recursion goes through `read_container` alone, which counts `nesting_left`; the tree of inlines is built without any, and `build.rs` limits its depth.
- The crate knows nothing of rinx: a message, a directive's name or a diagnostic code belongs in `rinx_parser`.
