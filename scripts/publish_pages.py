r"""Publishes rinx's two sites, one version at a time, to the `gh-pages` branch.

The branch holds every published version side by side, each in its own
directory (docs/decisions/024-versioned-docs.md):

    main/           rebuilt on every merge to main
    vX.Y.Z/         one per release, never overwritten without --force
    pr/<N>/         one per open pull request, pruned once it closes
    latest/         redirects into the newest release
    docs/, …        redirects for the URLs published before versions existed
    versions.json   the default theme's version switcher reads this

Each version directory holds //docs:site at its root and //examples:site under
`example-site/`, and the benchmark sites CI rendered, if any, under
`benchmarks/<name>/` — kept on main, the previews and the newest release only.
Previews give way when the site outgrows its budget, so that they never keep
main or a release from being deployed.
Everything outside the version directories is derived from them and
regenerated on every run, so no run has to know what an earlier one wrote.

Every workflow writing the branch calls this script, which fetches the branch,
applies one change, commits and pushes. A push that loses a race with another
writer is retried from a fresh fetch rather than rebased: the derived files are
regenerated from the tree anyway, so re-applying the change is always exact.

    python3 scripts/publish_pages.py publish --pages-dir _pages \
        --base-url https://nachstedt.github.io/rinx/ --slot main \
        --docs bazel-bin/docs/site_site_out --examples bazel-bin/examples/site_site_out \
        --benchmarks-dir _benchmarks --open 41 43
    python3 scripts/publish_pages.py remove --pages-dir _pages \
        --base-url https://nachstedt.github.io/rinx/ --slot pr/42
    python3 scripts/publish_pages.py prune-previews --pages-dir _pages \
        --base-url https://nachstedt.github.io/rinx/ --open 41 43
    python3 scripts/publish_pages.py squash --pages-dir _pages

`--pages-dir` is any clone of the repository whose `origin` can be pushed to;
its checkout is replaced. Stdlib-only, since the workflows run it with a bare
`python3`.
"""

from __future__ import annotations

import argparse
import html
import json
import os
import random
import re
import shutil
import subprocess
import sys
import time
from collections.abc import Callable, Iterator, Sequence
from dataclasses import dataclass
from enum import Enum
from pathlib import Path, PurePosixPath
from typing import NotRequired, TypedDict
from urllib.parse import quote

BRANCH = "gh-pages"
# The local branch the checkout is moved to; never pushed under this name.
WORK_BRANCH = "publish-pages"
BOT_NAME = "github-actions[bot]"
BOT_EMAIL = "41898282+github-actions[bot]@users.noreply.github.com"
# Writers are not queued (a GitHub concurrency group keeps only one pending
# run and cancels the rest), so a burst of them — a merge, a preview, the
# daily preview prune, a release — races here instead; enough attempts, spread out by a
# random wait growing with each, lets every one of them land.
PUSH_ATTEMPTS = 10
RETRY_WAIT_SECONDS = 3.0

# Where //examples:site goes inside a version directory, and each site's front
# page, which a version's root redirects to.
EXAMPLES_DIR = "example-site"
DOCS_ENTRY = "docs/index.html"
EXAMPLES_ENTRY = "examples/index.html"

LATEST_DIR = "latest"
PREVIEWS_DIR = "pr"

# Where a version's benchmark sites go, one directory each, and the names the
# benchmark scripts export a site's full report and its front page's path under
# beside it (`benchmark_common`'s `REPORT_NAME` and `ENTRY_NAME`).
BENCHMARKS_DIR = "benchmarks"
BENCHMARK_REPORT = "report.txt"
BENCHMARK_ENTRY = "entry.txt"
BENCHMARK_NAME_PATTERN = re.compile(r"[a-z0-9]+(?:-[a-z0-9]+)*")

# What the branch may hold before previews are cut down. GitHub documents 1 GB
# as the most a published site may have, and stops deploying it altogether at
# some size above that:
# https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits
SITE_BUDGET_BYTES = 900_000_000
# The most one preview may have, about twice what it does have: a pull request
# chooses what it uploads, and must not cost all the others their previews.
PREVIEW_MAX_BYTES = 200_000_000

# Replaces a preview's benchmark sites when they are dropped to save room. The
# link leads from pr/<N>/benchmarks/ to those of main.
DROPPED_BENCHMARKS_PAGE = """\
<!doctype html>
<meta charset="utf-8">
<title>Benchmarks</title>
<h1>Benchmarks</h1>
<p>This preview's benchmark sites were removed to make room for others. The
pull request's next CI run publishes them again; until then, see
<a href="../../../main/benchmarks/index.html">those of main</a>.</p>
"""

RELEASE_PATTERN = re.compile(r"v(\d+)\.(\d+)\.(\d+)")
PREVIEW_PATTERN = re.compile(r"pr/([1-9]\d*)")


class SlotKind(Enum):
    """What a version directory holds, which decides how it may be written."""

    MAIN = "main"
    RELEASE = "release"
    PREVIEW = "preview"


@dataclass(frozen=True)
class Slot:
    """A version directory on the branch: `main`, `vX.Y.Z` or `pr/<N>`."""

    kind: SlotKind
    path: str

    @classmethod
    def parse(cls, raw: str) -> Slot:
        """The slot `raw` names.

        Raises:
            ValueError: `raw` is none of the three shapes, so it could name a
                directory the derived files own, or one outside the branch.

        """
        if raw == "main":
            return cls(SlotKind.MAIN, raw)
        if RELEASE_PATTERN.fullmatch(raw):
            return cls(SlotKind.RELEASE, raw)
        if PREVIEW_PATTERN.fullmatch(raw):
            return cls(SlotKind.PREVIEW, raw)
        msg = f"'{raw}' is not a version slot: expected main, vX.Y.Z or pr/<number>"
        raise ValueError(msg)


@dataclass(frozen=True)
class BenchmarkSite:
    """A benchmark's rendered site: its name, the page to enter it by, and where it was built."""

    name: str
    # The front page, relative to the site's root.
    entry: str
    path: Path

    @classmethod
    def read(cls, directory: Path) -> BenchmarkSite:
        """The site a benchmark script exported into `directory`, named after it.

        Raises:
            PublishError: the directory's name is not a lower-case slug (it
                becomes a directory on the branch), or it names no front page
                that exists inside the site.

        """
        name = directory.name
        entry_file = directory / BENCHMARK_ENTRY
        entry = entry_file.read_text(encoding="utf-8").strip() if entry_file.is_file() else ""
        entry_path = PurePosixPath(entry)
        if BENCHMARK_NAME_PATTERN.fullmatch(name) is None:
            msg = f"{directory} is not a benchmark site: '{name}' is not a lower-case name"
            raise PublishError(msg)
        if (
            not entry
            or entry_path.is_absolute()
            or ".." in entry_path.parts
            or not (directory / entry_path).is_file()
        ):
            msg = f"{directory} is not a benchmark site: {BENCHMARK_ENTRY} names no page inside it"
            raise PublishError(msg)
        return cls(name, entry, directory)


def read_benchmark_sites(parent: Path | None) -> list[BenchmarkSite]:
    """Every benchmark site exported below `parent`, by name.

    Nothing when `parent` is not given or does not exist: a run whose
    benchmarks all failed, or a tag from before they were published, has none.
    """
    if parent is None or not parent.is_dir():
        return []
    return [BenchmarkSite.read(entry) for entry in sorted(parent.iterdir()) if entry.is_dir()]


@dataclass(frozen=True)
class Build:
    """Everything one version publishes: the two sites, and the benchmark sites CI rendered."""

    docs: Path
    examples: Path
    benchmarks: Sequence[BenchmarkSite] = ()


class VersionEntry(TypedDict):
    """One entry of `versions.json`, in pydata-sphinx-theme's format."""

    version: str
    name: NotRequired[str]
    url: str
    preferred: NotRequired[bool]


class PublishError(Exception):
    """A refusal to change the branch, reported without a traceback."""


def release_key(name: str) -> tuple[int, int, int]:
    """The version numbers of a release directory's name, for ordering."""
    match = RELEASE_PATTERN.fullmatch(name)
    if match is None:
        msg = f"'{name}' is not a release"
        raise ValueError(msg)
    major, minor, patch = (int(part) for part in match.groups())
    return (major, minor, patch)


def list_releases(root: Path) -> list[str]:
    """The release directories on the branch, newest first."""
    names = [
        entry.name
        for entry in root.iterdir()
        if entry.is_dir() and RELEASE_PATTERN.fullmatch(entry.name)
    ]
    return sorted(names, key=release_key, reverse=True)


def versions_manifest(releases: list[str], *, has_main: bool, base_url: str) -> list[VersionEntry]:
    """The switcher's `versions.json`: the newest release, then main, then the rest.

    The newest release is the preferred one, and pull-request previews are
    never listed, which is what makes the switcher call them previews.
    """
    entries: list[VersionEntry] = []
    for position, release in enumerate(releases):
        entry: VersionEntry = {"version": release, "url": f"{base_url}{release}/"}
        if position == 0:
            entry["name"] = f"{release} (latest)"
            entry["preferred"] = True
        entries.append(entry)
    if has_main:
        main: VersionEntry = {
            "version": "main",
            "name": "main (development)",
            "url": f"{base_url}main/",
        }
        entries.insert(1 if releases else 0, main)
    return entries


def redirect_page(target: str) -> str:
    """A page sending its reader to the URL `target`, keeping their `?query` and `#fragment`.

    A meta refresh alone would drop both, such as the `?q=` of a search page,
    so a script replaces the location first; the refresh and the link cover a
    reader without scripts. What the address holds is only ever appended to
    `target`, after its path, so it can neither lead to another page nor become
    markup.
    """
    attribute = html.escape(target, quote=True)
    destination = f"{script_string(target)} + location.search + location.hash"
    return (
        "<!doctype html>\n"
        '<meta charset="utf-8">\n'
        "<title>Redirecting…</title>\n"
        f'<link rel="canonical" href="{attribute}">\n'
        f"<script>location.replace({destination})</script>\n"
        f'<meta http-equiv="refresh" content="0; url={attribute}">\n'
        f'<p>This page has moved to <a href="{attribute}">{html.escape(target)}</a>.</p>\n'
    )


def script_string(text: str) -> str:
    """`text` as a JavaScript string literal that cannot end the `<script>` holding it."""
    literal = json.dumps(text)
    return literal.replace("<", "\\u003c").replace(">", "\\u003e").replace("&", "\\u0026")


def walk_files(root: Path) -> Iterator[Path]:
    """Every file below `root`, relative to it, in a stable order."""
    for directory, _, files in sorted(os.walk(root)):
        for name in sorted(files):
            yield (Path(directory) / name).relative_to(root)


def write_redirect_tree(source: Path, dest: Path) -> None:
    """Mirrors `source`'s pages into `dest` as redirects to them.

    Each redirect is relative, so the branch works under any host and path. An
    `objects.inv` is copied rather than redirected, since a tool fetching one
    does not follow an HTML redirect; its entries are relative too, so they
    resolve to the redirects here and from there to the real pages.

    A version's benchmark sites are left out: they are a version's own record,
    never a URL anyone was given, and mirroring them would regenerate a
    redirect per page of a third party's documentation on every run.
    """
    for relative in walk_files(source):
        if relative.parts[0] == BENCHMARKS_DIR:
            continue
        if relative.suffix == ".html":
            page = dest / relative
            target = os.path.relpath(source / relative, page.parent)
            page.parent.mkdir(parents=True, exist_ok=True)
            page.write_text(redirect_page(quote(Path(target).as_posix())), encoding="utf-8")
        elif relative.name == "objects.inv":
            (dest / relative).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source / relative, dest / relative)


def copy_site(source: Path, dest: Path) -> None:
    """Copies every file below `source` to `dest`, contents only.

    Bazel's outputs are read-only, and `shutil.copytree` would carry that over,
    leaving a checkout whose next change cannot delete what this one wrote.
    """
    for relative in walk_files(source):
        (dest / relative).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source / relative, dest / relative)


def place_build(root: Path, slot: Slot, build: Build, *, force: bool) -> None:
    """Replaces `slot`'s directory with `build`'s sites.

    Raises:
        PublishError: `slot` is a release that is already published, since a
            reader of an old release must be able to trust it has not moved; or
            a directory given is not a built site; or two benchmarks share a name.

    """
    target = root / slot.path
    if slot.kind is SlotKind.RELEASE and target.exists() and not force:
        msg = f"{slot.path} is already published; pass --force to replace a release"
        raise PublishError(msg)
    benchmarks = build.benchmarks
    for site in (build.docs, build.examples, *(benchmark.path for benchmark in benchmarks)):
        # Every rinx site writes an inventory at its root.
        if not (site / "objects.inv").is_file():
            msg = f"{site} is not a built rinx site: it has no objects.inv"
            raise PublishError(msg)
    names = [benchmark.name for benchmark in benchmarks]
    for name in names:
        if names.count(name) > 1:
            msg = f"benchmark '{name}' is given twice"
            raise PublishError(msg)
    if target.exists():
        shutil.rmtree(target)
    copy_site(build.docs, target)
    copy_site(build.examples, target / EXAMPLES_DIR)
    if benchmarks:
        for benchmark in benchmarks:
            copy_site(benchmark.path, target / BENCHMARKS_DIR / benchmark.name)
        (target / BENCHMARKS_DIR / "index.html").write_text(
            benchmarks_page(benchmarks), encoding="utf-8"
        )
    # A version's root is where the switcher falls back to when a page does not
    # exist in the version switched to.
    (target / "index.html").write_text(redirect_page(DOCS_ENTRY), encoding="utf-8")
    (target / EXAMPLES_DIR / "index.html").write_text(
        redirect_page(EXAMPLES_ENTRY), encoding="utf-8"
    )


def benchmarks_page(benchmarks: Sequence[BenchmarkSite]) -> str:
    """The page listing a version's benchmark sites, each with its report when it has one."""
    items = []
    for benchmark in benchmarks:
        name = html.escape(benchmark.name)
        entry = quote(f"{benchmark.name}/{benchmark.entry}")
        item = f'<li><a href="{entry}">{name}</a>'
        if (benchmark.path / BENCHMARK_REPORT).is_file():
            report = html.escape(f"{benchmark.name}/{BENCHMARK_REPORT}", quote=True)
            item += f' (<a href="{report}">full report</a>)'
        items.append(item + "</li>\n")
    return (
        "<!doctype html>\n"
        '<meta charset="utf-8">\n'
        "<title>Benchmarks</title>\n"
        "<h1>Benchmarks</h1>\n"
        "<p>Real-world documentation projects rendered by this version of rinx. "
        'What they show is explained in <a href="../docs/showcase.html">the documentation</a>.'
        "</p>\n"
        f"<ul>\n{''.join(items)}</ul>\n"
    )


def remove_slot(root: Path, slot: Slot, *, force: bool) -> None:
    """Deletes `slot`'s directory, and a `pr/` left empty by it.

    Raises:
        PublishError: `slot` is a release and `force` was not given.

    """
    if slot.kind is SlotKind.RELEASE and not force:
        msg = f"refusing to remove release {slot.path} without --force"
        raise PublishError(msg)
    target = root / slot.path
    if target.exists():
        shutil.rmtree(target)
    parent = target.parent
    if parent != root and parent.exists() and not any(parent.iterdir()):
        parent.rmdir()


def list_previews(root: Path) -> list[int]:
    """The pull-request numbers with a preview on the branch, smallest first."""
    previews = root / PREVIEWS_DIR
    if not previews.is_dir():
        return []
    return sorted(
        int(entry.name)
        for entry in previews.iterdir()
        if entry.is_dir() and PREVIEW_PATTERN.fullmatch(f"{PREVIEWS_DIR}/{entry.name}")
    )


def stale_previews(root: Path, open_numbers: set[int]) -> list[Slot]:
    """The previews on the branch whose pull request is not among `open_numbers`."""
    return [
        Slot(SlotKind.PREVIEW, f"{PREVIEWS_DIR}/{number}")
        for number in list_previews(root)
        if number not in open_numbers
    ]


def remove_stale_previews(root: Path, open_numbers: set[int]) -> None:
    """Deletes the preview of every pull request not in `open_numbers`."""
    for slot in stale_previews(root, open_numbers):
        print(f"Removing {slot.path}")
        remove_slot(root, slot, force=False)


def site_size(root: Path) -> int:
    """The bytes of every file below `root`, leaving out a repository's `.git`."""
    return sum(
        (root / relative).stat().st_size
        for relative in walk_files(root)
        if relative.parts[0] != ".git"
    )


def drop_preview_benchmarks(preview: Path) -> None:
    """Replaces a preview's benchmark sites with a page leading to those of main."""
    benchmarks = preview / BENCHMARKS_DIR
    shutil.rmtree(benchmarks)
    benchmarks.mkdir()
    (benchmarks / "index.html").write_text(DROPPED_BENCHMARKS_PAGE, encoding="utf-8")


def refuse_oversized_preview(root: Path, published: Slot, budget: int) -> None:
    """Checks that `published`, already placed below `root`, can stay if it is a preview.

    Called before `trim_previews`, which would otherwise remove every other
    preview for its sake, and then this one.

    Raises:
        PublishError: `published` is a preview larger than one may be, or too
            large to fit into `budget` beside main and the releases even
            without its benchmark sites.

    """
    if published.kind is not SlotKind.PREVIEW:
        return
    preview = root / published.path
    size = site_size(preview)
    if size > PREVIEW_MAX_BYTES:
        msg = f"{published.path} has {size} bytes; a preview may have {PREVIEW_MAX_BYTES}"
        raise PublishError(msg)
    benchmarks = preview / BENCHMARKS_DIR
    if benchmarks.is_dir():
        size += len(DROPPED_BENCHMARKS_PAGE.encode()) - site_size(benchmarks)
    room = budget - (site_size(root) - site_size(root / PREVIEWS_DIR))
    if size > room:
        msg = (
            f"{published.path} has {size} bytes without its benchmarks, and main and "
            f"the releases leave room for {max(room, 0)}"
        )
        raise PublishError(msg)


def trim_previews(root: Path, published: Slot | None, budget: int) -> None:
    """Cuts previews down until everything below `root` fits into `budget` bytes.

    Their benchmark sites go first, being nearly all of a preview's size, and
    whole previews only when that is not enough. Either way the lowest pull
    request number loses its own first, and `published`, the slot this
    run writes, last. main and the releases are never touched.
    """
    slots = [Slot(SlotKind.PREVIEW, f"{PREVIEWS_DIR}/{number}") for number in list_previews(root)]
    # Stable, so the others stay in the order of their numbers.
    slots.sort(key=lambda slot: slot == published)
    size = site_size(root)
    for slot in slots:
        benchmarks = root / slot.path / BENCHMARKS_DIR
        if size <= budget:
            return
        # A page of its own is all that is left once they were dropped.
        if benchmarks.is_dir() and any(entry.is_dir() for entry in benchmarks.iterdir()):
            print(f"Dropping the benchmarks of {slot.path} to save room")
            size -= site_size(benchmarks)
            drop_preview_benchmarks(root / slot.path)
            size += site_size(benchmarks)
    for slot in slots:
        if size <= budget:
            return
        print(f"Removing {slot.path} to save room")
        size -= site_size(root / slot.path)
        remove_slot(root, slot, force=False)
    if size > budget:
        print(f"::warning::The site has {size} bytes without any preview; its budget is {budget}.")


def is_version_directory(entry: Path) -> bool:
    """Whether `entry`, at the branch's root, holds published builds rather than derived files."""
    return entry.is_dir() and (
        entry.name in {"main", PREVIEWS_DIR} or RELEASE_PATTERN.fullmatch(entry.name) is not None
    )


def remove_derived_files(root: Path) -> None:
    """Deletes everything at the branch's root but the version directories and `.git`."""
    for entry in root.iterdir():
        if entry.name == ".git" or is_version_directory(entry):
            continue
        if entry.is_dir():
            shutil.rmtree(entry)
        else:
            entry.unlink()


def refresh_derived_files(root: Path, base_url: str) -> None:
    """Regenerates everything at the branch's root from its version directories.

    The newest release is what `latest/`, the site root and the URLs from
    before versions existed lead to — or `main/` until a release is published.
    """
    remove_derived_files(root)

    releases = list_releases(root)
    drop_superseded_benchmarks(root, releases)
    has_main = (root / "main").is_dir()
    front = releases[0] if releases else ("main" if has_main else None)
    if front is not None:
        if releases:
            write_redirect_tree(root / front, root / LATEST_DIR)
        # The pre-version layout was one version's tree at the root.
        write_redirect_tree(root / front, root)
        (root / "index.html").write_text(redirect_page(f"{front}/{DOCS_ENTRY}"), encoding="utf-8")

    manifest = versions_manifest(releases, has_main=has_main, base_url=base_url)
    (root / "versions.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    # Search engines should send readers to a release, not to work in progress.
    (root / "robots.txt").write_text(
        # A benchmark site is someone else's documentation; never index a copy.
        "User-agent: *\nDisallow: /main/\nDisallow: /pr/\nDisallow: /*/benchmarks/\n",
        encoding="utf-8",
    )
    # Without it, GitHub Pages runs Jekyll, which drops every `_`-prefixed path.
    (root / ".nojekyll").write_text("", encoding="utf-8")


def drop_superseded_benchmarks(root: Path, releases: list[str]) -> None:
    """Deletes the benchmark sites of every release but the newest.

    A release's documentation is permanent, but its benchmarks are a
    comparison point, and only the newest release is one worth keeping beside
    main and the previews. The rest would only spend the branch's 1 GB budget.
    """
    for release in releases[1:]:
        benchmarks = root / release / BENCHMARKS_DIR
        if benchmarks.exists():
            shutil.rmtree(benchmarks)


def normalize_base_url(raw: str) -> str:
    """`raw` with exactly one trailing slash, since version urls are appended to it."""
    if not raw.startswith(("https://", "http://")):
        msg = f"--base-url must be an http(s):// URL, got '{raw}'"
        raise PublishError(msg)
    return raw.rstrip("/") + "/"


# ── The branch ────────────────────────────────────────────────────────────────


def git(repo: Path, *args: str, check: bool = True) -> subprocess.CompletedProcess[str]:
    """Runs git in `repo` as the workflows' bot, capturing its output."""
    return subprocess.run(
        ["git", "-c", f"user.name={BOT_NAME}", "-c", f"user.email={BOT_EMAIL}", *args],
        cwd=repo,
        check=check,
        capture_output=True,
        text=True,
    )


def check_out_branch(repo: Path) -> str | None:
    """Replaces `repo`'s checkout with the branch's tip, or an empty tree before its first push.

    Returns the tip's commit, or None when the branch does not exist yet. Only
    the tip is fetched: the branch is storage, and its history is squashed away.
    """
    fetched = git(repo, "fetch", "--depth=1", "origin", BRANCH, check=False)
    if fetched.returncode == 0:
        tip = git(repo, "rev-parse", "FETCH_HEAD").stdout.strip()
        git(repo, "checkout", "--force", "-B", WORK_BRANCH, tip)
        git(repo, "clean", "-fdxq")
        return tip
    if "couldn't find remote ref" not in fetched.stderr:
        raise subprocess.CalledProcessError(
            fetched.returncode, fetched.args, fetched.stdout, fetched.stderr
        )
    start_orphan(repo, WORK_BRANCH)
    git(repo, "rm", "-rfq", "--ignore-unmatch", ".")
    git(repo, "clean", "-fdxq")
    return None


def start_orphan(repo: Path, branch: str) -> None:
    """Makes `branch` a branch with no history yet, keeping the index and checkout.

    A branch of that name left by an earlier attempt in the same clone is
    deleted first. HEAD is detached before that when it names a commit, since
    git refuses to delete the branch checked out — and left alone when it names
    none, as after an attempt that committed nothing.
    """
    if git(repo, "rev-parse", "--verify", "--quiet", "HEAD", check=False).returncode == 0:
        git(repo, "checkout", "--quiet", "--force", "--detach")
    git(repo, "branch", "--delete", "--force", branch, check=False)
    git(repo, "symbolic-ref", "HEAD", f"refs/heads/{branch}")


def commit_and_push(repo: Path, message: str) -> bool:
    """Commits the checkout and pushes it to the branch.

    Returns whether the push was accepted; nothing to commit counts as
    accepted. A rejection means another writer got there first.
    """
    git(repo, "add", "--all")
    if git(repo, "diff", "--cached", "--quiet", check=False).returncode == 0:
        print("Nothing changed.")
        return True
    git(repo, "commit", "--quiet", "--message", message)
    pushed = git(repo, "push", "origin", f"HEAD:refs/heads/{BRANCH}", check=False)
    return pushed.returncode == 0


def retry_wait(attempt: int) -> float:
    """Seconds to wait after the `attempt`-th rejected push: random, growing with each.

    Random so that writers rejected by the same push do not collide again.
    """
    return random.uniform(0, RETRY_WAIT_SECONDS * attempt)  # noqa: S311 - jitter, not secrecy


def publish_change(repo: Path, change: Callable[[Path], object], message: str) -> None:
    """Applies `change` to the branch's tree and pushes it, retrying lost races.

    Raises:
        PublishError: every attempt lost its race.

    """
    for attempt in range(1, PUSH_ATTEMPTS + 1):
        check_out_branch(repo)
        change(repo)
        if commit_and_push(repo, message):
            return
        wait = retry_wait(attempt)
        print(f"Push rejected (attempt {attempt} of {PUSH_ATTEMPTS}); retrying in {wait:.1f}s.")
        time.sleep(wait)
    msg = f"gave up after {PUSH_ATTEMPTS} rejected pushes to {BRANCH}"
    raise PublishError(msg)


def squash_branch(repo: Path) -> None:
    """Replaces the branch's history with one commit of its current tree.

    Pushed with a lease on the tip it was made from, so a publish landing
    meanwhile is never overwritten; the squash just fails and waits for the
    next run.
    """
    tip = check_out_branch(repo)
    if tip is None:
        print(f"No {BRANCH} branch yet.")
        return
    start_orphan(repo, f"{WORK_BRANCH}-squashed")
    git(repo, "commit", "--quiet", "--allow-empty", "--message", f"Squash {BRANCH}")
    git(
        repo,
        "push",
        f"--force-with-lease=refs/heads/{BRANCH}:{tip}",
        "origin",
        f"HEAD:refs/heads/{BRANCH}",
    )


# ── Command line ──────────────────────────────────────────────────────────────


def parse_args(argv: list[str]) -> argparse.Namespace:
    """The command line: `publish`, `remove`, `prune-previews` or `squash`."""
    parser = argparse.ArgumentParser(
        description="Publish rinx's sites, one version at a time, to the gh-pages branch."
    )
    commands = parser.add_subparsers(dest="command", required=True)

    def add_common(command: argparse.ArgumentParser) -> None:
        command.add_argument("--pages-dir", type=Path, required=True)

    publish = commands.add_parser("publish", help="publish the two sites into a version slot")
    add_common(publish)
    publish.add_argument("--base-url", required=True)
    publish.add_argument("--slot", type=Slot.parse, required=True)
    publish.add_argument("--docs", type=Path, required=True)
    publish.add_argument("--examples", type=Path, required=True)
    publish.add_argument(
        "--benchmarks-dir",
        type=Path,
        help="a directory of exported benchmark sites, each published under benchmarks/<name>/",
    )
    publish.add_argument(
        "--open",
        type=int,
        nargs="*",
        metavar="NUMBER",
        help="the open pull requests; the previews of all others are removed, or none without it",
    )
    publish.add_argument("--force", action="store_true")

    remove = commands.add_parser("remove", help="remove a version slot")
    add_common(remove)
    remove.add_argument("--base-url", required=True)
    remove.add_argument("--slot", type=Slot.parse, required=True)
    remove.add_argument("--force", action="store_true")

    prune = commands.add_parser(
        "prune-previews", help="remove the previews of every pull request not open"
    )
    add_common(prune)
    prune.add_argument("--base-url", required=True)
    # Required even when empty, so that a forgotten flag cannot mean "none open".
    prune.add_argument("--open", type=int, nargs="*", required=True, metavar="NUMBER")

    squash = commands.add_parser("squash", help="squash the branch into one commit")
    add_common(squash)
    return parser.parse_args(argv)


def run(args: argparse.Namespace) -> None:
    """Carries out the parsed command."""
    repo: Path = args.pages_dir
    if args.command == "squash":
        squash_branch(repo)
        return

    base_url = normalize_base_url(args.base_url)
    if args.command == "prune-previews":
        change = pruning(set(args.open), base_url)
        publish_change(repo, change, "Remove the previews of closed pull requests")
        return

    slot: Slot = args.slot
    if args.command == "publish":
        build = Build(
            args.docs.resolve(),
            args.examples.resolve(),
            read_benchmark_sites(args.benchmarks_dir and args.benchmarks_dir.resolve()),
        )
        open_numbers = None if args.open is None else set(args.open)
        change = publishing(slot, build, base_url, force=args.force, open_numbers=open_numbers)
        message = f"Publish {slot.path}"
    else:
        change = removing(slot, base_url, force=args.force)
        message = f"Remove {slot.path}"
    publish_change(repo, change, message)


def publishing(
    slot: Slot, build: Build, base_url: str, *, force: bool, open_numbers: set[int] | None
) -> Callable[[Path], object]:
    """The change publishing `build` into `slot`, and cleaning up the previews.

    Those of pull requests not in `open_numbers` are removed in the same
    commit, unless it is None: which are open is not known then.
    """

    def change(root: Path) -> None:
        if open_numbers is not None:
            remove_stale_previews(root, open_numbers)
        place_build(root, slot, build, force=force)
        refresh_derived_files(root, base_url)
        refuse_oversized_preview(root, slot, SITE_BUDGET_BYTES)
        trim_previews(root, slot, SITE_BUDGET_BYTES)

    return change


def removing(slot: Slot, base_url: str, *, force: bool) -> Callable[[Path], object]:
    """The change removing `slot`."""

    def change(root: Path) -> None:
        remove_slot(root, slot, force=force)
        refresh_derived_files(root, base_url)

    return change


def pruning(open_numbers: set[int], base_url: str) -> Callable[[Path], object]:
    """The change removing the preview of every pull request not in `open_numbers`."""

    def change(root: Path) -> None:
        remove_stale_previews(root, open_numbers)
        refresh_derived_files(root, base_url)
        trim_previews(root, None, SITE_BUDGET_BYTES)

    return change


def main(argv: list[str] | None = None) -> int:
    """Runs the command line, reporting a refusal as one line."""
    try:
        run(parse_args(sys.argv[1:] if argv is None else argv))
    except PublishError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
