//! Links and images (markdown-it's `link`, `image` and `parse_link_label`).
//!
//! markdown-it looks for the closing bracket at each opening one, which reads
//! nested brackets again and again. Here the text is read once, with the open
//! brackets on a stack, and a pair is judged when it closes. The outcome is the
//! same: whatever is inside a pair was judged before it.
//!
//! One decision has to wait. `[a][` is a reference to `a` if the second bracket
//! never closes, and otherwise depends on the label in it. So the second
//! bracket remembers the first pair.
//!
//! # Footnotes
//!
//! `[^a]` is a reference to a footnote unless `[^a](b)` or the like makes it a
//! link. Its label ends at the first `]`, even within code or behind a
//! backslash. So once it proves to be no link, what follows that `]` has to be
//! read again.
//!
//! For this to take no more than a few times as long, at most one `[^` waits
//! for its bracket to close. No link stands around a footnote or another link,
//! so when the next `[^` comes, the one before is none. Nor does it wait for a
//! label behind it, which is [looked up](footnote::read_label) at once.
//!
//! # Deviations from markdown-it
//!
//! - After `[a](`, when no destination follows, only a reference to `a` is
//!   tried. markdown-it looks for a label behind the character it failed at:
//!   in `[a](b c[d]` it takes `[d]` for one, and `(b c` is lost.
//! - In `![[a](](b)` the description holds a reference to `a`. markdown-it reads
//!   a description again by itself, and there the text ends after `(`, for
//!   which see [`TargetScan::EndOfText`](target::TargetScan::EndOfText).
//! - Brackets nested any number of times are read alike. markdown-it gives up
//!   at a depth of 20 (`maxNesting`) and may miss links in there; here only the
//!   tree is limited.
//! - A `[^` in an image, or one that starts its description, ends the wait of
//!   the one before it as anywhere else. markdown-it finds the end of an image
//!   first and reads the description by itself. So the first `[^` of
//!   `[^a![[^b]](c)](d)`, `![^a[^b]](c)` and `![^[]_[^a] ]()` starts a footnote
//!   here, and a link or image there.
//! - `[^\\]][b` starts with a footnote, whatever is defined. markdown-it takes
//!   `[^\\]]` for a link if that has a definition and the last bracket never
//!   closes.
//! - In `[a][^b[^c] d`, `[a]` is text, as if the second bracket were closed
//!   somewhere. In markdown-it it is a link to `a`, and so it is in
//!   `![[a][^a[a]](/u)`, where the description ends before the label does.
//! - In ``![[^`](/u)](/u)` `` the description holds a footnote, as the last `]`
//!   is taken for code. markdown-it finds a link in it, for which the
//!   description ends before the second backtick.

mod brackets;
mod footnote;
mod target;

pub(super) use brackets::{Opener, close, finish, open};
pub(super) use target::{Target, Written};
