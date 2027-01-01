# Reviewing the change for one issue

A read-only review of the top commit (`git show HEAD`) in the worktree your task names. Never edit, commit or push there. Read GitHub with `gh-agent`, never `gh`. `N` is the issue and `D` is `~/.cache/rinx-work-issues/N`. Start each call with `cd <worktree> && S=.claude/skills/work-issues/scripts && …`, as neither lasts to the next.

Read the issue (`gh-agent issue view N --comments`), then judge:

1. **Does it do what the issue asks**, at the cause, and in all siblings: reStructuredText and Markdown, build and language server, nested content? For a feature also: is anything the issue or the reference has missing without being said? Try input the author did not test, above all at the edges of the changed lines.
2. **Does it break or change anything else:** output of unchanged pages, cache keys (`.ast`, `.index`), determinism, running time, panics on odd input, what users did to work around the problem?
3. **Tests:** would they fail without the change, and do they assert the behaviour?
4. **`CLAUDE.md` and `guidelines.md`:** types, one implementation per question, comments, changelog, guide and compatibility page.
5. **Decisions:** did the author settle something only the maintainer should?
6. **`D/pr.md`:** true, short and clear?

To review `D/comment.md` instead: reproduce its claims, check that a decision is really needed, and that options and recommendation are complete.

Size the effort to the risk: a style rule or a message needs a few calls; code that reads untrusted input, deletes something or changes existing output a thorough look. Aim for under 40 calls, several commands in each. Start no agents.

**Machine:** the complete checks run beside you, so do not repeat the test suite. Their shell tests change files of the worktree for a moment: read the change with `git show`, and take no such edit for the author's. They hold the lock of `$S/heavy` for some minutes, but build `target/debug/rinx` early: once it is newer than the commit, copy it to `D/tmp-review/` and use it. Small runs need no lock; heavy commands go through `$S/heavy` or `$S/cargo`. Keep generated comparisons to about a minute, and delete the directory at the end.

**Findings** go to `D/review.md`, for the author who will apply them: numbered, each with file and line, the input, what goes wrong (observed, or say that you only read it) and the fix. Only what is worth a change; mark the rest `(optional)`.

**Report** in at most 8 lines: `APPROVE` (then write no file) or `CHANGES` with a line per finding; what you did not check; anything for the maintainer to decide. A problem outside this change: `SEPARATE`, one line with its reproduction.
