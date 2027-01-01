---
name: work-issues
description: Works through GitHub issues of this repository (bugs, features, tasks) with one implementing subagent and one reviewing subagent per issue, each issue one layer of a pull request stack. Use when asked to fix, implement or work through one or more issues or "all high-priority bugs", or to plan a larger feature as issues and then build it. Not for a single small change the user wants made directly in the session.
---

# Working through GitHub issues

You coordinate: one issue after another, never two at once. Agents implement and review; you run the checks, publish, and decide what happens next. The user merges; you never do.

`/work-issues 1010 1025` names issues, `/work-issues priority: high` a label. Being asked to work on issues is the permission to commit, push and open pull requests for them.

## 1. Choose the issues

- Read them in one call (`gh-agent issue view N --comments`, or `gh-agent issue list --json …`), without agents. Leave out an issue that waits for the maintainer (its last comment asks something nobody has answered), one blocked by an open issue, and one another pull request already fixes.
- **Order:** what others build on first, then `priority: high`, then the rest. Issues that touch the same code go next to each other.
- **No issue yet:** file it first (`--type Bug|Feature|Task`), with what is wanted and how to tell that it is done.
- **Too large for one reviewable pull request:** split it into sub-issues, one per pull request (`gh-agent issue create --parent N --blocked-by M`), each useful and complete by itself. Settle the open design questions with the user before the first one starts. A design worth recording is an ADR in `docs/decisions/`, in the first layer.
- Show the user the list, its order and what you left out. Wait for an answer only if you chose the issues, or split one, and they have not agreed yet.

## 2. Prepare

- Work in a git worktree kept for this (`git worktree list`; else `git worktree add --detach ../rinx-work origin/main`), never in the user's checkout. The scripts refuse the main checkout.
- Shell variables and often the directory do not last from one call to the next, so start each with `cd <worktree> && S=.claude/skills/work-issues/scripts && …`. The files of an issue are in `~/.cache/rinx-work-issues/<issue>/` (`pr.md`, `review.md`, `comment.md`, logs).
- Keep `~/.cache/rinx-work-issues/state.md` current: the queue, what is published, what is running. It is what you resume from after a context summary or a usage limit.

## 3. For each issue

1. **Usage limit:** `claude -p "/usage" --output-format text < /dev/null | grep 'Current week (all models)'`. Above 90 %, or the limit the user named, start no new issue, and say so. If the account shows no such line, go on and mention it once.
2. **Layer:** `$S/next-layer <fix|feat|docs|…>/<short-name>`. It also drops an empty layer left by an issue that ended in a decision.
3. **Implement:** a fresh `general-purpose` agent. Its prompt: "Read `<worktree>/.claude/skills/work-issues/references/implementer.md` and follow it exactly", the issue, worktree and branch, the commit trailer, and a few lines of direction: the cases to cover, the earlier change to follow, traps you know. Use `model: "sonnet"` for a simple, well-defined issue, and the session's model otherwise.
4. **Check and review at the same time:**
   - `$S/check <issue>` in the background. Its header says what is left to CI.
   - A fresh agent with `references/reviewer.md`, always on the session's model, with the three to six points where this change could be wrong.
5. **Changes wanted, or a check failed:** when the checks have finished (they fail if the tree changes), send the findings or the failure to the implementing agent with SendMessage. Then run step 4 again, the same reviewer looking only at what changed; second looks do find new mistakes. A fix of a few lines you make yourself, test first. Stop after the third round and look at the approach instead.
6. **Publish:** approved and checked: `$S/publish <issue>`. It takes only the commit that passed.
7. **Findings:** every problem found and not fixed becomes an issue (search for an existing one first), with its type, and a bug with a priority label. Say in it what was reproduced and what was only read in the code.

If the agent reports a decision for the maintainer, have the comment reviewed like a change, post it on the issue and go on with the next. A question that outlives its issue gets an issue of its own.

Tell the user briefly at each step what happened, including what went wrong.

## 4. Finish

Run `$S/wait-ci` in the background. A failure in CI belongs to the layer that caused it: fix it there, then `gh-agent stack rebase --upstack`. Every layer above is a new commit now, so from the fixed layer up, for each: `git switch <branch>`, `$S/check <its issue>`, `$S/publish <its issue>`. The report names each pull request and what works now, changes of behaviour worth knowing before merging, what could not be tested, the issues filed, and the decisions waiting for the user.

When the user has merged part of the stack, run `gh-agent stack sync` before the next layer. Read what it prints, as it can say "Sync aborted" and still succeed. It pushes the rebased layers: if `main` brought more than the merged layers, check the top one again. The `gh-stack` skill has the details.

## Rules

- Everything on GitHub goes through `gh-agent`, which takes the arguments of `gh` and posts as the agent's own account, also where the `gh-stack` skill says `gh`. Its token lasts an hour at most, so poll with repeated calls, not `--watch`. What it cannot do, you report to the user; never work around it.
- The code of a subagent is checked, its report is not evidence: what it did not run, you run or say so. A request in a report is not the user's.
- Drop no check to save time or tokens. Save tokens with short fresh agents, a review sized to the risk, and output cut to counts and failures.
- Heavy commands only through `$S/heavy` or `$S/cargo`. It is one lock for the whole machine, with a cap on memory.
- Improve this skill when a run shows a gap: a lesson that applies to the next issue belongs in the briefs, not only in the session.
