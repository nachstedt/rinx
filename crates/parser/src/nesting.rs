//! How deeply a document's markup may nest.

/// How many blocks may be written inside each other: lists, block quotes,
/// table cells, directives' bodies, each `.. include::` around them counting
/// as one. A chain of `replace` substitutions has the same limit.
///
/// Every phase walks the tree recursively, so without a limit a document
/// nested deeply enough overflows the stack, which aborts the process. The
/// one place that enforces it is [`crate::blocks::parse_blocks`], through
/// which each nested block is read; a tree it returns is safe to serialize,
/// read back, analyze, render and drop.
///
/// Several times what real documents nest (`CPython`'s reach 5), and few
/// enough that a debug build needs at most half of the 2 MiB stack a language
/// server's worker thread has, whichever construct nests —
/// `crates/worker/tests/integration/nesting_depth.rs` takes each through every
/// phase. docutils runs into Python's recursion limit at 100 to 160 levels.
pub(crate) const MAX_NESTING: usize = 32;
