# Releasing rinx

Pushing a tag `vX.Y.Z` releases rinx. `.github/workflows/release.yaml` does the
rest:

1. **ci** runs the full CI (`ci.yml`) again on the tagged commit, macOS
   included, which pull requests and main do not test. When jobs fail only
   because no macOS runner took them, `nightly-triage.yml` re-runs them, up to
   the fifth attempt; any other failure opens an issue.
2. **release** runs `.github/workflows/release_prep.sh`, which refuses a tag
   that disagrees with `MODULE.bazel`, `Cargo.toml` or `CHANGELOG.md`. It then
   writes `rinx-vX.Y.Z.tar.gz` (the archive `.bcr/source.template.json` points
   at), attests it, and creates a **draft** GitHub release. The draft's notes
   are the changelog section followed by the `bazel_dep` line.
3. **publish-bcr** opens a draft pull request against the Bazel Central
   Registry from your fork (`publish.yaml`).
4. **crates** publishes every crate to crates.io in dependency order
   (`scripts/publish_crates.py`). It skips a crate already published at its
   version, and waits out crates.io's limit on new crates.
5. **finalize** publishes the draft release, but only once both 3 and 4
   succeeded.
6. **docs** publishes the release's documentation and example site as
   `vX.Y.Z/` on the `gh-pages` branch (`pages.yml`, see
   `docs/decisions/024-versioned-docs.md`). From then on it is the preferred
   version: the site's front page, `latest/` and the version switcher lead to
   it.

## Cutting a release

1. In one pull request:
   - Set the new version in `Cargo.toml`: `[workspace.package] version`, and
     the `version` of every entry under `[workspace.dependencies]`.
   - Set it in `MODULE.bazel`'s `module(version = ...)`.
   - Run `cargo build` so `Cargo.lock` follows, and `bazel build //:rinx` so
     `MODULE.bazel.lock` does.
   - In `CHANGELOG.md`, rename `## [Unreleased]`'s entries into a dated
     `## [X.Y.Z] - YYYY-MM-DD` section, and update the compare links at the
     bottom.
2. Merge it, then tag the merge commit and push the tag:

   ```bash
   git checkout main && git pull
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```

3. Watch the **Release** workflow. When the registry pull request appears in
   `bazelbuild/bazel-central-registry`, mark it **Ready for review**. As the
   maintainer named in `.bcr/metadata.template.json`, that is your approval.
   A BCR maintainer merges it after its presubmit (`.bcr/presubmit.yml`)
   passes.

You can check a release's preparation locally before tagging: with a
throwaway local tag, `.github/workflows/release_prep.sh vX.Y.Z` prints the
release notes or the reason it would refuse. To learn of a macOS failure before
the tag does, check that the last **Nightly** run on `main` passed, or dispatch
one: `gh workflow run nightly.yml`.

## The registry's presubmit

CI replays `.bcr/presubmit.yml`: the **Bazel / BCR presubmit** jobs run each
of its tasks on each of its platforms and Bazel versions, the Linux ones on
every pull request, the macOS ones only in the nightly run and a release.
Linux runs in the registry's own images (`gcr.io/bazel-public/*`), which lack
things GitHub's runners have, such as system fonts. A green nightly run on
`main` therefore passes the registry's presubmit too.
`.github/workflows/bcr_presubmit_matrix.sh` expands the file into the matrix.
It fails on a platform it has no GitHub runner for, so add the platform there
when adding it to the presubmit. It also fails when the presubmit doesn't test
the oldest Bazel that `MODULE.bazel`'s `bazel_compatibility` admits.

The jobs share a Bazel repository cache per GitHub runner, which `main` saves
from one job per runner and pull requests only restore. Without it, a dozen
jobs download every dependency at once, and Maven Central rate-limits the
PlantUML jar (`429 Too Many Requests`). A pull request that changes a
`MODULE.bazel` or its lockfile restores `main`'s older cache and downloads
only what changed.

## If a step fails

- **ci or release:** nothing was published. Fix the problem, delete the tag
  (`git push --delete origin vX.Y.Z`, `git tag -d vX.Y.Z`) and the draft
  release if there is one, and tag again.
- **publish-bcr:** rerun the failed job, or run **Publish to BCR** by hand
  from the Actions tab with the tag.
- **docs:** rerun the job, or run **Pages** by hand from the Actions tab with
  the tag as its version. A published release's documentation is never
  replaced unless you tick **force**.
- **crates:** crates.io publishes are permanent, but the step is resumable:
  rerun the failed job and it skips the crates that made it and publishes the
  rest. **finalize** then runs by itself. The same script works by hand from a
  clean checkout of the tag (`python3 scripts/publish_crates.py`, with a token
  from `cargo login`).

## One-time setup

- **BCR fork and token.** Fork `bazelbuild/bazel-central-registry` to
  `nachstedt/bazel-central-registry`. Create a *classic* personal access
  token with the `repo` and `workflow` scopes, and store it as the repository
  secret `BCR_PUBLISH_TOKEN`.
- **crates.io, first release.** Trusted publishing can only be enabled on a
  crate that already exists. So for the first release, create a crates.io API
  token (scopes `publish-new` and `publish-update`) and store it as the
  repository secret `CARGO_REGISTRY_TOKEN`. The **crates** job uses it when it
  is present.
- **crates.io, afterwards.** On crates.io, add a trusted publisher to every
  crate (repository `nachstedt/rinx`, workflow `release.yaml`, no
  environment), then delete the `CARGO_REGISTRY_TOKEN` secret. Every later
  release authenticates through GitHub's OIDC token, and no long-lived token is
  stored.

- **GitHub Pages.** The site is served from the `gh-pages` branch, which
  `scripts/publish_pages.py` writes. Under *Settings → Pages*, set the source
  to *Deploy from a branch*, branch `gh-pages`, folder `/ (root)`. The branch
  is created by the first run of **Pages** (after CI succeeds on `main`, or by
  hand); publish the existing releases' documentation once by running
  **Pages** by hand with each tag, starting with `v0.1.0`.

## A release that adds a crate

Trusted publishing cannot create a crate: its token only works for crates that
already name this repository as a trusted publisher. A release that adds a
workspace crate therefore needs a token again, for that release only:

1. Store a crates.io API token (scopes `publish-new` and `publish-update`) as
   the `CARGO_REGISTRY_TOKEN` secret before tagging. The **crates** job uses
   it when present.
2. After the release, add the trusted publisher to the new crate and delete
   the secret again.

crates.io also limits new crates to a burst of five, then one every ten
minutes. The **crates** job waits that out by itself, so a release adding many
crates just takes longer.
