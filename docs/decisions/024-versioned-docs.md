# 24. Versioned documentation and pull-request previews

## Status

Accepted.

## Context

`.github/workflows/pages.yml` builds `//docs:site` and `//examples:site` once
CI has passed on `main`, and publishes them with `actions/deploy-pages`. That
deployment mode replaces the whole site on every deploy, so the site holds
exactly one build. Two things follow:

- a change's rendered pages cannot be seen until it is merged, although
  rendering *is* the product, and
- once `main` moves on, a release's documentation is gone — a user pinned to
  `v0.1.0` reads about features their version does not have.

What other projects do:

- **Read the Docs** is the norm for Sphinx projects: versions, a switcher and
  pull-request previews out of the box. But its build runs in its own
  environment, so Bazel would build from scratch there, without CI's disk
  cache and under RTD's time limits.
- **`mike`** (MkDocs) keeps one directory per version on a `gh-pages`
  branch, plus a `versions.json` and a `latest` alias. Together with
  `pr-preview-action` for previews, it is the common pattern that needs no
  external service.
- **Netlify / Cloudflare Pages** give every deployment its own URL.
  Netlify's credit-based free tier is too tight for a deploy per push.
  Cloudflare's would do, but it adds an account, a token and a second URL,
  and it still needs the version directories assembled by us.

## Decision

### 1. GitHub Pages, served from a `gh-pages` branch laid out like `mike`

```
/                       redirect to the newest release's docs/index.html
/versions.json          the switcher's data (§4)
/robots.txt             Disallow: /pr/, /main/ and every /*/benchmarks/ — search engines index releases only
/.nojekyll              without it, Pages' Jekyll drops `_images/`
/latest/                redirects into the newest release
/vX.Y.Z/                one per release, immutable
/main/                  rebuilt on every merge to main
/pr/<N>/                one per open pull request, removed by the next publish or daily sweep after it closes
/docs/…, /example-site/…  redirects for the URLs published before this
```

Every version directory has today's shape: `//docs:site` at its root and
`//examples:site` under `example-site/`, plus an `index.html` at each of
the two roots leading to the site's front page, which is where the switcher
lands when a page does not exist in the version switched to.

Since CI started running the benchmarks, `main/`, every `pr/<N>/` and the
**newest release only** also hold the benchmark corpora's rendered sites
under `benchmarks/<name>/`, with a landing page at `benchmarks/index.html`.
They are a comparison point — how this version renders someone else's
documentation — and only those three are worth comparing against, so the
publisher deletes the previous release's `benchmarks/` when a newer release
lands, leaving its documentation untouched. For the same reason they are never
mirrored into `latest/` or the pre-version URLs, and never indexed. Each benchmark script
exports its site with the front page named in an `entry.txt` beside it, so the
publisher and the workflows name no benchmark: `--benchmarks-dir` publishes
whatever subdirectories it is given. A tag from before the benchmarks, or a
run where a corpus failed to build, publishes without them.

`latest/` and the URLs from before versions existed (the release's tree at
the branch's root) are **redirects, not copies**: one page per page, each
relative and keeping the `?query` and `#fragment` it was opened with. A copy
would sit under no `url` in `versions.json`, so the switcher would take it for
a preview; a redirect lands the reader on the real `vX.Y.Z/` page, where it
knows its version. Each `objects.inv` is the exception and *is* copied, since
a tool fetching one does not follow an HTML redirect (ADR-023). Its entries are
relative too, so they resolve to the redirects and from there to the real
pages: another site can name `…/latest/objects.inv` and keep up with releases.
Until a release is published, all of these lead to `main/`.

The branch is storage, not history. A scheduled job squashes it into a single
orphan commit monthly, so pull-request churn does not accumulate. One build is
about 6 MB, most of it the documentation — plus about 104 MB of benchmark
sites, 71 MB of it CPython's, for main, each open preview and the newest
release. GitHub documents 1 GB as the most a site may have, which is why an
older release keeps no benchmarks: that way their cost does not grow with the release count, only
with the number of open pull requests, which the size budget (§2) bounds.
ADR-031 is how they got that small; CPython's site alone was 612 MB before the
sidebar collapsed.

### 2. One script writes the branch

`scripts/publish_pages.py` (stdlib-only, tested like the other scripts) is the
only writer. It publishes or removes one version directory and then
regenerates everything outside the version directories from them —
`versions.json`, the redirects, `robots.txt` — so no run depends on what an
earlier one wrote. It refuses to overwrite or remove an existing `vX.Y.Z/`
without `--force`. A push that loses a race is not rebased: the script fetches
the new tip and applies its change again, which is exact because everything
derived is regenerated anyway.
Writers are deliberately **not** queued in a `concurrency` group: GitHub keeps
one pending run per group and cancels every other, so a release's publish
could be dropped behind a pull request's preview. They race instead, and the
retry — up to ten attempts, each after a random wait growing with the attempt
— is what makes a burst of them all land. A `main` build whose commit is no
longer `main`'s tip publishes nothing, so a run finishing late cannot put an
older `main/` back.

**Previews give way to `main/` and the releases.** GitHub documents
[1 GB as the most a published site may have](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits).
In December 2026 it still deployed 3 GB but refused more than 10 GB, and 113
previews of about 100 MB kept `main/` from being deployed. So every publish
and sweep ends by cutting the previews down until the whole branch fits into
900 MB: first the benchmark sites, about 95 % of a preview, from the lowest
pull-request number up, and whole previews only when none are left. The
preview just published comes last. `main/` and the releases are never cut. A
preview's `benchmarks/index.html`, which the pull request's comment links,
then leads to `main/`'s, until its next CI run publishes them again. That is
room for about five previews with benchmarks, or a hundred without.

A preview over 200 MB, or one that does not fit beside `main/` and the
releases even without its benchmarks, is refused before anything is cut: the
run fails, and the branch and the pull request's comment stay as they were.
A pull request chooses what it uploads, so it must not cost all others their
previews.

| Trigger | Writes |
|---|---|
| CI succeeded on `main` (`pages.yml`) | `main/`, with the benchmark sites CI rendered |
| the release workflow's `finalize` succeeded | `vX.Y.Z/` (and so `latest/`) |
| `workflow_dispatch` with a tag | the same, to backfill a release (first: `v0.1.0`) |
| CI succeeded on a pull request | `pr/<N>/`, with CI's benchmark sites, and a sticky comment linking it |
| daily, and with each publish above | removes `pr/<N>/` of every pull request no longer open |
| monthly | squashes the branch |

### 3. Previews are built unprivileged and published privileged

This is GitHub's recommended split for pull requests from forks. `ci.yml`,
which `pull-request.yml` calls, already builds both sites on a pull request,
with a read-only token. It now also uploads them, with the pull request's
number, as an artifact. A separate workflow triggered by `workflow_run`
downloads that artifact and publishes it. It holds write permissions, but it
never checks out or runs the pull request's code; it only copies static files.

The cleanup is a sweep, not a reaction to a pull request closing. It
first used `pull_request_target`, which GitHub's default Actions policy has
blocked on public repositories since December 2026, and `pull_request` holds
no write access for a fork's pull request. The sweep runs the default branch's
code and takes nothing from any pull request, only the list of open ones, from
which it removes every other `pr/<N>/`. It runs daily and as part of every
publish, in the same commit, since each push deploys the whole site again and
GitHub asks for at most ten such builds an hour. After a merge, the publish of
`main/` therefore removes the preview; one closed on a quiet day outlives its
pull request by up to a day. A publish that cannot list the open pull requests
publishes without sweeping, and the next run catches up.

On a pull request from a fork, CI runs the fork's own workflow files, so
the artifact is entirely the fork's to choose. The files are acceptable: they are
what a preview is. The pull-request number is not, since it decides which
directory is written. The publisher therefore publishes only when that pull
request is open and its head is exactly the commit CI built. A fork cannot
name another pull request's preview, and a run overtaken by a newer push
publishes nothing.

CI uploads the preview right after building the sites, before the remaining
checks. A pull request whose tests fail still gets its preview, which is
often exactly when a reviewer wants it. One comment per pull request links the
preview and is edited on every push, rather than a new one being added.

### 4. The version switcher is a feature of rinx's default theme

This is not deploy-time glue, because every rinx user publishing more than one
version needs the same thing. It follows pydata-sphinx-theme's design, which is
the de-facto standard, including its `versions.json` format:

```toml
[version_switcher]
json_url = "https://nachstedt.github.io/rinx/versions.json"
```

```json
[{"version": "v0.2.0", "name": "v0.2.0 (latest)", "url": "https://nachstedt.github.io/rinx/v0.2.0/", "preferred": true},
 {"version": "main", "name": "main (development)", "url": "https://nachstedt.github.io/rinx/main/"}]
```

A URL is not a file path, so this respects ADR-001's rule for `rinx.toml`.
With it set, `templates/default.html` renders a placeholder in the sidebar
header and loads `version_switcher.js`, which `rinx_site` copies next to
`default.css`. Without it, the page is byte-identical to today's.

**The build never learns which version it is.** The script identifies the
current version as the `versions.json` entry whose `url` is a prefix of the
page's address, and a page matching none is an unlisted build — a preview.
pydata-sphinx-theme instead stamps a `version_match` into every page. Here
that would make a commit's `main/` and `pr/<N>/` builds differ in every page,
so neither could reuse the other's cached render action.

The script:

- offers every listed version, keeping the current page's path when switching
  and falling back to the version's root when that page does not exist there;
- shows a banner on anything other than the preferred release: the development
  version, an older release, or an unlisted build;
- shows nothing when `versions.json` cannot be fetched, which is the case for
  a local `bazel build`'s output and in the VS Code preview.

## Consequences

- Once the new workflow is live, the Pages source has to be switched by hand
  to *Deploy from a branch: `gh-pages` /*. The `github-pages` environment is
  no longer used.
- Published releases are permanent. A fix to an old release's docs is an
  explicit `--force` backfill, never a side effect.
- Previews share the origin of the real site. The site sets no cookies and
  has no login, so a pull request's HTML can do nothing there that it could
  not do on any other page.
- Each preview is an ordinary directory, so it can be linked, archived and
  reviewed like the released site. The price is the branch's size: the budget
  bounds its tree, and the monthly squash its history.
