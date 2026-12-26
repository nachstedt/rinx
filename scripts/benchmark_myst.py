"""Benchmark Markdown support against two real MyST documentations.

The first is MyST-Parser's own, which shows every piece of the syntax rinx
takes as its reference: whatever rinx reports there is a gap, or a difference
somebody decided on. The second is mystmd's, written in a dialect of its own
that has the same roots, and only measured: it tells how far a page written for
the other tool gets here.

Both are built in one generated workspace, one after the other so that neither
slows the other's timing. Each warning is reduced to the construct it is about,
and each construct has an entry in the corpus' whitelist that says what kind of
gap it is, and which issue is about it. A warning without an entry fails the
run: unlike in the other benchmarks, the whitelist is complete.

Run it with `bazel run //scripts:benchmark_myst`.
"""

import argparse
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from collections import Counter, defaultdict
from collections.abc import Iterable, Mapping, Sequence
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path
from typing import NamedTuple, TextIO

import benchmark_common
import myst_corpora
from benchmark_common import (
    BuildResult,
    ReportLayout,
    RunOutcome,
    RunOutputs,
    SummaryRow,
    WarningCorpus,
    WarningEntry,
    whitelist_rows,
    write_frequency_summary,
)
from myst_corpora import CORPORA, Corpus, Project
from myst_uses import UseCounter

TARGET_DIR = Path(tempfile.gettempdir()) / "rinx_benchmark_myst"

# What a whitelisted construct is, by the word its entry has for it.
CLASSES = {
    "other-dialect": "another dialect",
    "rst-too": "unsupported in reStructuredText too",
    "filed": "a filed issue",
    "corpus": "a fault of the corpus",
    "out-of-scope": "out of scope by a decision",
}

# The classes whose entries name the issue about them. One that nobody has
# filed yet starts with PLACEHOLDER and says what it will be about.
CLASSES_WITH_ISSUE = frozenset({"rst-too", "filed"})
PLACEHOLDER = "TODO"

# What the edited page has more in the first build than in the second.
EDIT = "\n\nOne more sentence.\n"

UNKNOWN_DIRECTIVE = "directive.unknown"
ROLE_CODES = ("interpreted.unknown-role", "interpreted.unsupported-role")
SETTING = "setting"


# ── Settings ──────────────────────────────────────────────────────────────────

# What rinx says about a setting it knows and does not support.
REFUSED_ENTRY = re.compile(r"`myst\.(?P<key>\w+)` names `(?P<entry>\w+)`, which is not supported")
REFUSED_SETTING = re.compile(r"`myst\.(?P<key>\w+)` is not supported by rinx")


def without_refused(
    settings: Mapping[str, myst_corpora.Setting], message: str
) -> tuple[dict[str, myst_corpora.Setting], list[WarningEntry]]:
    """`settings` without those the `message` of `rinx parse` refuses, and a warning for each."""
    kept = dict(settings)
    warnings: list[WarningEntry] = []
    for refused in REFUSED_ENTRY.finditer(message):
        key, entry = refused["key"], refused["entry"]
        entries = kept.get(key)
        if isinstance(entries, Sequence):
            kept[key] = [item for item in entries if item != entry]
            warnings.append({"kind": SETTING, "target": f"{key}: {entry}"})
    for refused in REFUSED_SETTING.finditer(message):
        if refused["key"] in kept:
            del kept[refused["key"]]
            warnings.append({"kind": SETTING, "target": refused["key"]})
    return kept, warnings


def drop_refused_settings(binary: Path, project: Project) -> list[WarningEntry]:
    """Takes the settings `binary` refuses out of `project`, giving a warning for each.

    rinx is asked rather than a list kept here, which would hide a setting
    after rinx has learned it.
    """
    with tempfile.TemporaryDirectory() as directory:
        config, page = Path(directory) / "config.toml", Path(directory) / "page.md"
        page.write_text("# Page\n")
        config.write_text(myst_corpora.parser_config(project.settings))
        result = subprocess.run(
            [
                str(binary),
                "parse",
                "--input",
                "page.md",
                "--output",
                "page.ast",
                "--parse-config",
                "config.toml",
            ],
            cwd=directory,
            capture_output=True,
            text=True,
            check=False,
        )
    if result.returncode == 0:
        return []
    project.settings, warnings = without_refused(project.settings, result.stderr)
    if not warnings:
        message = f"rinx refuses the translated settings:\n{result.stderr}"
        raise SystemExit(message)
    return warnings


# ── Build ─────────────────────────────────────────────────────────────────────


@dataclass(frozen=True)
class CorpusBuild:
    """The two timed builds of one corpus: from nothing, and after an edit of one page."""

    result: BuildResult
    # None when the first build failed.
    edit_seconds: float | None
    log: str


def generate_workspace(workspace: Path, rinx_root: str) -> None:
    """Writes the workspace both corpora are cloned into."""
    if workspace.exists():
        shutil.rmtree(workspace)
    workspace.mkdir(parents=True)
    module = benchmark_common.rinx_module_bazel("rinx_benchmark_myst", rinx_root)
    (workspace / "MODULE.bazel").write_text(module)
    benchmark_common.write_assets_alias(workspace)
    benchmark_common.generate_warmup_package(workspace, rinx_root)
    inventories = workspace / myst_corpora.INVENTORY_PACKAGE
    shutil.copytree(myst_corpora.INVENTORIES, inventories)
    (inventories / "BUILD.bazel").write_text('exports_files(glob(["*.inv"]))\n')


def clone_corpora(workspace: Path) -> None:
    """Clones both corpora side by side, or ends the run."""
    with ThreadPoolExecutor() as pool:
        cloned = list(pool.map(lambda corpus: corpus.clone(workspace), CORPORA))
    for corpus, worked in zip(CORPORA, cloned, strict=True):
        if not worked:
            message = f"Failed to fetch {corpus.repo_url} at {corpus.revision}."
            raise SystemExit(message)


def build_corpus(corpus: Corpus, workspace: Path, warmup_seconds: float) -> CorpusBuild:
    """Builds `corpus` from nothing, and again after an edit of one of its pages.

    The edit takes back what the first build had more, so the site that stays
    is the corpus' own.
    """
    target = f"//{corpus.package}:site"
    benchmark_common.discard_stale_corpus_outputs(workspace, corpus.package)
    page = corpus.docs(workspace) / corpus.edited
    text = page.read_text()
    page.write_text(text + EDIT)
    print(f"\nBuilding the documentation of {corpus.title}...")
    log_name = f"{corpus.key}_build.log"
    built, seconds = benchmark_common.timed_bazel_build(workspace, target, log_name)
    page.write_text(text)
    edit_seconds = None
    if built:
        rebuilt, edit_seconds = benchmark_common.timed_bazel_build(
            workspace, target, f"{corpus.key}_edit.log"
        )
        built = rebuilt
    return CorpusBuild(
        BuildResult(succeeded=built, warmup_seconds=warmup_seconds, corpus_seconds=seconds),
        edit_seconds,
        (workspace / log_name).read_text(),
    )


# ── Analysis ──────────────────────────────────────────────────────────────────

OPTION = re.compile(
    r"^Invalid or non-standard Sphinx (?P<name>\S+) option .*?: :?(?P<option>[^:]+):"
)
QUOTED = re.compile(r"'(?P<single>[^']+)'|`(?P<back>[^`]+)`|\"(?P<double>[^\"]+)\"")
# `figure: 1 argument(s) required`.
NAMED_FIRST = re.compile(r"^(?P<name>[\w:-]+): ")


def construct_of(code: str, message: str) -> str:
    """What a warning is about, without the words around it: `figure :label:`, `kbd`.

    The whitelists name a construct once, not each of its uses, and stay valid
    when a message is reworded.
    """
    if code == "directive.unknown-option" and (option := OPTION.match(message)):
        return f"{option['name']} :{option['option'].strip()}:"
    if named := NAMED_FIRST.match(message):
        return named["name"]
    if quoted := QUOTED.search(message):
        return quoted["single"] or quoted["back"] or quoted["double"]
    return ""


def category_of(code: str) -> str:
    """What kind of construct the warnings of `code` are about."""
    if code == SETTING:
        return "Settings and extensions"
    if code == "directive.unknown-option":
        return "Options"
    if code in ROLE_CODES:
        return "Roles"
    if code.startswith("link."):
        return "Links"
    if code.startswith("directive."):
        return "Directives"
    return "Other syntax"


def by_construct(occurrences: Iterable[WarningEntry]) -> list[WarningEntry]:
    """The warnings with the construct each is about as their `target`, and no page."""
    return [
        {"kind": entry["kind"], "target": construct_of(entry["kind"], entry["target"])}
        for entry in occurrences
    ]


def format_construct(entry: WarningEntry, *, include_kind: bool = True) -> str:
    """One-line rendering of a construct, or of the whitelist entry for it."""
    kind = f"{entry.get('kind')}: " if include_kind else ""
    return f"{kind}{entry.get('target') or '(all)'}"


def faults_of_whitelist(entries: Iterable[WarningEntry], *, is_other_dialect: bool) -> list[str]:
    """What is wrong with the `entries` of a whitelist, each in a sentence."""
    faults = []
    for entry in entries:
        name = format_construct(entry)
        classification = entry.get("classification")
        if classification not in CLASSES:
            faults.append(f"{name}: no class of {', '.join(CLASSES)}")
        elif classification == "other-dialect" and not is_other_dialect:
            faults.append(f"{name}: this corpus is written in the dialect rinx reads")
        elif classification in CLASSES_WITH_ISSUE and not entry.get("issue"):
            faults.append(f"{name}: names no issue")
        elif classification == "out-of-scope" and not entry.get("comment"):
            faults.append(f"{name}: gives no reason in a comment")
    return faults


class Finding(NamedTuple):
    """One construct rinx warned about, and how often."""

    entry: WarningEntry
    count: int
    pages: list[str]


def classified(
    warnings: Sequence[WarningEntry], pages: Sequence[str], whitelist: Iterable[WarningEntry]
) -> list[Finding]:
    """One finding per construct of `warnings`, with its whitelist entry if it has one.

    `pages` holds the page of each warning. The most frequent come first.
    """
    entries = {benchmark_common.warning_key(entry): entry for entry in whitelist}
    places: dict[benchmark_common.WarningKey, list[str]] = defaultdict(list)
    for warning, page in zip(warnings, pages, strict=True):
        key = benchmark_common.warning_key(warning)
        entries.setdefault(key, warning)
        places[key].append(page)
    findings = [Finding(entries[key], len(at), sorted(set(at))) for key, at in places.items()]
    return sorted(
        findings,
        key=lambda finding: (-finding.count, format_construct(finding.entry)),
    )


def class_label(entry: WarningEntry) -> str:
    """What `entry` is, in words, with its issue."""
    label = CLASSES.get(entry.get("classification", ""), "NOT CLASSIFIED")
    issue = entry.get("issue")
    if issue is None:
        return label
    return f"{label}, #{issue}" if isinstance(issue, int) else f"{label}, {issue}"


def write_findings(out: TextIO, findings: Iterable[Finding]) -> None:
    """Lists every construct by its category, with what it is and where it is used."""
    categories: dict[str, list[Finding]] = defaultdict(list)
    for finding in findings:
        categories[category_of(finding.entry["kind"])].append(finding)
    for category, members in sorted(categories.items()):
        title = f"{category} ({sum(finding.count for finding in members)})"
        print(f"\n{title}:\n{'-' * (len(title) + 1)}", file=out)
        for finding in members:
            where = f" in {finding.pages[0]}" if finding.pages[0] else ""
            more = f" and {len(finding.pages) - 1} more" if len(finding.pages) > 1 else ""
            name = format_construct(finding.entry)
            print(
                f"{finding.count:5d}  {name} [{class_label(finding.entry)}]{where}{more}", file=out
            )


def count_uses(
    corpus: Corpus, project: Project, workspace: Path, warnings: Iterable[WarningEntry]
) -> UseCounter:
    """The directives and roles the pages use, by whether rinx supports them."""
    kinds: dict[str, set[str]] = defaultdict(set)
    for warning in warnings:
        kinds[warning["kind"]].add(warning["target"])
    unknown_roles = set().union(*(kinds[code] for code in ROLE_CODES))
    counter = UseCounter(kinds[UNKNOWN_DIRECTIVE], unknown_roles, (myst_corpora.EXAMPLE,))
    for name in project.documents:
        counter.read((corpus.docs(workspace) / name).read_text())
    return counter


def analyze(
    corpus: Corpus,
    project: Project,
    workspace: Path,
    build: CorpusBuild,
    settings: Sequence[WarningEntry],
) -> tuple[list[SummaryRow], list[str]]:
    """Writes the full report of `corpus`; gives the summary's rows and what fails the run."""
    occurrences = benchmark_common.build_warning_occurrences(build.log)
    warnings = [*settings, *by_construct(occurrences)]
    pages = [*("" for _ in settings), *(entry["doc_path"] for entry in occurrences)]
    whitelist_path = whitelist_of(corpus)
    whitelist = benchmark_common.load_whitelist(whitelist_path)
    findings = classified(warnings, pages, whitelist)
    uses = count_uses(corpus, project, workspace, warnings)
    with report_of(corpus).open("w") as out:
        print(f"=== rinx Markdown benchmark: {corpus.title} ===", file=out)
        print(
            f"\n{len(project.documents)} documents of {corpus.repo_url} at {corpus.revision}.",
            file=out,
        )
        print("\nBuilt differently from the documentation's own build:", file=out)
        for note in project.notes:
            print(f"- {note}", file=out)
        write_frequency_summary(
            out, "Warnings By Code", Counter(entry["kind"] for entry in warnings)
        )
        write_findings(out, findings)
        for title, used in (("Directives", uses.directives), ("Roles", uses.roles)):
            print(f"\n{title} supported: {used.share()}", file=out)
            write_frequency_summary(out, f"Supported {title}", used.supported)
            write_frequency_summary(out, f"Unsupported {title}", used.unsupported)
        summary = benchmark_common.report_warnings(
            WarningCorpus(warnings, len(project.documents)),
            whitelist_path,
            ReportLayout([], format_construct),
            build_succeeded=build.result.succeeded,
            out=out,
        )
    print(f"Full report written to: {report_of(corpus)}")
    by_class: Counter[str] = Counter()
    for finding in findings:
        by_class[CLASSES.get(finding.entry.get("classification", ""), "not classified")] += (
            finding.count
        )
    edit = f"{build.edit_seconds:.1f} s" if build.edit_seconds is not None else "not run"
    rows = [
        SummaryRow("After an edit of one page:", edit),
        SummaryRow("Documents:", str(len(project.documents))),
        SummaryRow("Directives supported:", uses.directives.share()),
        SummaryRow("Roles supported:", uses.roles.share()),
        SummaryRow("Warnings:", f"{len(warnings)} about {len(findings)} constructs"),
        *(SummaryRow(f"- {name}:", str(count)) for name, count in by_class.most_common()),
        *whitelist_rows(summary),
    ]
    failures = faults_of_whitelist(whitelist, is_other_dialect=corpus.is_other_dialect)
    issues = {str(entry.get("issue", "")) for entry in whitelist}
    unfiled = [issue for issue in issues if issue.startswith(PLACEHOLDER)]
    if unfiled:
        rows.append(SummaryRow("Issues to file:", str(len(unfiled))))
    failures += [
        f"{format_construct(finding.entry)}: a warning without an entry in {whitelist_path}"
        for finding in findings
        if "classification" not in finding.entry
    ]
    return rows, failures


def whitelist_of(corpus: Corpus) -> Path:
    """The file that says what each construct rinx warns about is, relative to rinx's root."""
    return Path("scripts") / f"{corpus.key.replace('-', '_')}_warnings_whitelist.json"


def report_of(corpus: Corpus) -> Path:
    """Where the full report about `corpus` is written, relative to rinx's root."""
    return Path(f"benchmark_{corpus.key.replace('-', '_')}_result.txt")


def outputs_of(corpus: Corpus, outputs: RunOutputs) -> RunOutputs:
    """The outputs for `corpus`, whose site gets a directory of its own."""
    site_out = outputs.site_out / corpus.key if outputs.site_out else None
    return RunOutputs(site_out=site_out, summary_markdown=outputs.summary_markdown)


def run_corpus(
    corpus: Corpus, project: Project, warmup_seconds: float, binary: Path, outputs: RunOutputs
) -> int:
    """Builds `corpus` and reports about it, returning the exit status."""
    settings = drop_refused_settings(binary, project)
    myst_corpora.write_project(corpus, project, TARGET_DIR, run=str(time.time_ns()))
    build = build_corpus(corpus, TARGET_DIR, warmup_seconds)
    rows, failures = analyze(corpus, project, TARGET_DIR, build, settings)
    outcome = RunOutcome(
        title=corpus.title,
        build=build.result,
        analysis_rows=rows,
        site_dir=TARGET_DIR / "bazel-bin" / corpus.package / "site_site_out",
        entry=f"{corpus.package}/index.html",
        report=report_of(corpus),
        failures=failures,
    )
    return benchmark_common.finish_run(outcome, outputs_of(corpus, outputs))


def main() -> int:
    """Build both documentations and report about them.

    Returns the exit status: non-zero when one did not build, or has a warning
    its whitelist does not classify.
    """
    parser = argparse.ArgumentParser(description="Build two Markdown documentations with rinx.")
    benchmark_common.add_output_arguments(parser)
    args = parser.parse_args()

    rinx_root = os.environ.get("BUILD_WORKSPACE_DIRECTORY", str(Path.cwd()))
    os.chdir(rinx_root)

    generate_workspace(TARGET_DIR, rinx_root)
    clone_corpora(TARGET_DIR)
    projects = [corpus.prepare(corpus.docs(TARGET_DIR)) for corpus in CORPORA]
    print("Building rinx and its toolchains (not timed as doc build)...")
    built, warmup_seconds = benchmark_common.build_warmup_site(TARGET_DIR, "bazel_deps_build.log")
    binary = benchmark_common.find_rinx_binary(TARGET_DIR) if built else None
    if binary is None:
        print("The warm-up build failed, or left no rinx binary.")
        return 1
    outputs = RunOutputs.from_args(args)
    # A list, not a generator: one that fails still shows the other.
    statuses = [
        run_corpus(corpus, project, warmup_seconds, binary, outputs)
        for corpus, project in zip(CORPORA, projects, strict=True)
    ]
    return max(statuses)


if __name__ == "__main__":
    sys.exit(main())
