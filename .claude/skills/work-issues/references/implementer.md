# Implementing one issue

The change for one GitHub issue is one commit, one layer of a pull request stack. Work only in the worktree and on the branch your task names; the coordinator has checked it out. `CLAUDE.md` and `guidelines.md` there apply: read `guidelines.md`, and the `CLAUDE.md` of every crate you change. Below, `N` is the issue and `D` is `~/.cache/rinx-work-issues/N`. Start each call with `cd <worktree> && S=.claude/skills/work-issues/scripts && …`, as neither lasts to the next.

## Steps

1. **Understand.** `gh-agent issue view N --comments`. An issue is a report, not a truth.
   - *Bug:* reproduce it on the current code first, and check the cause the issue names.
   - *Feature or task:* read the ADR and the guide it touches, find the construct closest to it in the code, and list the cases it has to cover, from the issue and from the reference.
   - Where Sphinx, docutils, MyST-Parser or another tool is the reference, check its real source or output (`uv run --with sphinx …`), not your memory.
2. **Is a decision of the maintainer needed?** Only where several outcomes are defensible, users would notice the difference, and neither the issue, the guidelines, an ADR nor the reference settles it. Effort or an implementation choice is not one. Where an issue says something "may" be kept or changed, it is one.
   - Needed, or only fixable upstream: leave the tree unchanged and write `D/comment.md` for a maintainer who has not looked at the code lately: what is confirmed, what is settled, then each question with its options, their consequences and your recommendation. Do not post it, here or upstream.
   - If a sound part does not depend on it, do that part (`Refs #N`) and write the comment for the rest. Never do half and stay silent.
3. **Build it test-first**, at the cause or in the one place that owns it, for every construct that shares it: reStructuredText and Markdown, build and language server, nested content. A small, idiomatic diff without unrelated cleanups. If it turns out too large for one reviewable pull request, stop and propose how to split it.
4. **Documentation** as `CLAUDE.md` asks: changelog, guide, example, `docs/compatibility.rst`, ADR.
5. **Check what you touched:** `$S/cargo test -p <crate> <filter>`, clippy for the crates changed (`--tests`), `cargo fmt`. For a change in `editors/vscode` also its `typecheck`, `lint` and `format:check`, which only CI runs otherwise. The coordinator runs the complete checks; do not run them. Settle questions of layout in a headless browser. Read untrusted input with odd input in mind: panics, depth, quadratic time.
6. **Commit** once: a conventional subject, a body with what and why, `Fixes #N` (or `Refs #N`), then the trailer your task names. Do not push, open pull requests or use `gh-agent stack`.
7. **Pull request text** in `D/pr.md`, at most about 15 lines for the maintainer who reviews it: `Fixes #N` first, the problem or the new ability, what changed, then what deserves a look: changed behaviour, choices, what could not be tested. Last line: `🤖 Generated with [Claude Code](https://claude.com/claude-code)`.

A problem you find and do not fix becomes an issue: search for an existing one, then `gh-agent issue create --type Bug|Feature|Task`, with a reproduction and what the reference does. A bug also gets `--label "priority: high"` (crash, silently wrong output or broken link, or likely in a normal project) or `"priority: low"`. Write no `@name` on GitHub. Use `gh-agent` for everything there, never `gh`; report what it cannot do.

## Machine and tokens

- Every heavy command goes through `$S/heavy <command>` (`$S/cargo` does it itself); waiting for its lock is normal. Bazel: `--jobs=3 --local_resources=memory=HOST_RAM*.3`, then `bazel shutdown`. Never run `npm test` in `editors/vscode`: it starts several VS Codes and has used up a machine's memory. CI runs it.
- Scratch files go to `D/tmp/`, deleted at the end. Stop only processes you started.
- Each call rereads your whole context: put independent commands in one call, search before reading, read ranges, print counts and failures only. Aim for under 80 calls. Keep probes to about a minute. Start no agents.

## Report

At most 8 lines: `DONE`, `PARTIAL` or `DECISION`; the cause or design and the change in two sentences; what you did not check; issues filed; doubts the reviewer should look at.

## When the review asks for changes

The findings are in `D/review.md`. Apply each, or say in one line why it is wrong. Test the new code as carefully as the first: fixes for findings have brought new mistakes. Amend the commit, update its message and `D/pr.md`, and repeat step 5. Report in at most 4 lines.
