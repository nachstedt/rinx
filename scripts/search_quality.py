"""Scores a site's search: how often the right page comes first, and in the top five.

Runs the queries of search_queries.json, written for CPython's documentation,
on a built site: in headless Chrome, on the site's own search page, so through
the search.js and the index the site ships. benchmark.py shows the score of the
site it builds. To measure one alone:

    bazel run //scripts:search_quality -- /path/to/site --json /tmp/score.json

Only for information: what a change of the ranking does to the score is for its
author to judge (docs/decisions/053-search.md).
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Generator, Mapping, Sequence
from contextlib import contextmanager
from dataclasses import asdict, dataclass, field
from functools import partial
from http import HTTPStatus
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import NotRequired, TextIO, TypedDict, cast

from benchmark_common import SummaryRow

QUERIES_PATH = Path(__file__).with_name("search_queries.json")
DRIVER_PATH = Path(__file__).with_name("search_quality_driver.html")

# Where the driver's files are served, beside the site's own.
DRIVER_PREFIX = "/search_quality/"

CHROME_NAMES = ("google-chrome", "google-chrome-stable", "chromium", "chromium-browser")

# The 45 queries take 10 to 20 seconds, most of it waiting for typing to pause.
TIMEOUT_SECONDS = 180.0
TOP = 5


class Query(TypedDict):
    """One query of search_queries.json, whose `about` explains the fields."""

    set: str
    kind: str
    query: str
    pages: list[str]
    anchor: NotRequired[str]
    also: NotRequired[list[str]]


# The page of each row the search lists, best first, for each query.
Found = Mapping[str, Sequence[str]]


@dataclass(frozen=True)
class Score:
    """How the queries of one kind in one set did."""

    set: str
    kind: str
    queries: int
    first: int
    top_five: int
    # The same if the further pages that answer an ambiguous name count too.
    first_also: int
    top_five_also: int


@dataclass(frozen=True)
class Measurement:
    """The scores of a site and what they were counted from, or why there are none."""

    scores: Sequence[Score] = ()
    found: Found = field(default_factory=dict)
    problem: str | None = None


class MeasureError(Exception):
    """What kept a site from being measured."""


def read_queries(path: Path) -> list[Query]:
    """The queries in a file such as search_queries.json."""
    return json.loads(path.read_text(encoding="utf-8"))["queries"]


# ── The score ─────────────────────────────────────────────────────────────────


def rank_of(found: Sequence[str], expected: Sequence[str]) -> int | None:
    """The place, from 1, of the first row leading to an expected page."""
    return next((place for place, page in enumerate(found, 1) if page in expected), None)


def score_queries(queries: Sequence[Query], found: Found) -> list[Score]:
    """The score of each set and kind, in the order the queries first name them."""
    groups: dict[tuple[str, str], list[Query]] = {}
    for query in queries:
        groups.setdefault((query["set"], query["kind"]), []).append(query)
    scores = []
    for (name, kind), group in groups.items():
        strict = [rank_of(found[query["query"]], query["pages"]) for query in group]
        lenient = [
            rank_of(found[query["query"]], [*query["pages"], *query.get("also", [])])
            for query in group
        ]
        scores.append(
            Score(
                name,
                kind,
                len(group),
                first=count_up_to(strict, 1),
                top_five=count_up_to(strict, TOP),
                first_also=count_up_to(lenient, 1),
                top_five_also=count_up_to(lenient, TOP),
            )
        )
    return scores


def count_up_to(ranks: Sequence[int | None], limit: int) -> int:
    """How many of `ranks` are at most `limit`."""
    return sum(rank is not None and rank <= limit for rank in ranks)


def render_report(queries: Sequence[Query], measurement: Measurement) -> str:
    """The scores as a table, and below it each query whose page was not first."""
    if measurement.problem is not None:
        return f"Not measured: {measurement.problem}\n"
    row = "{:<14}{:<7}{:>7}{:>7}{:>10}{:>8}{:>11}".format
    lines = [
        row("set", "kind", "queries", "first", "top five", "first*", "top five*"),
        *(row(*asdict(score).values()) for score in measurement.scores),
        "* counting further pages that answer an ambiguous name",
        "",
    ]
    for query in queries:
        found = measurement.found[query["query"]]
        rank = rank_of(found, query["pages"])
        if rank is None:
            expected = " or ".join(query["pages"])
            lines.append(f"  not found: '{query['query']}', expected {expected}")
        elif rank > 1:
            lines.append(f"  2nd or later: '{query['query']}' at {rank}, after {found[0]}")
    return "\n".join(lines) + "\n"


def to_json(queries: Sequence[Query], measurement: Measurement) -> str:
    """The scores, and the rank and the pages found of each query, for a program."""
    return json.dumps(
        {
            "problem": measurement.problem,
            "scores": [asdict(score) for score in measurement.scores],
            "queries": [
                {
                    **query,
                    "rank": rank_of(measurement.found[query["query"]], query["pages"]),
                    "found": list(measurement.found[query["query"]]),
                }
                for query in queries
                if query["query"] in measurement.found
            ],
        },
        indent=2,
    )


def summary_rows(measurement: Measurement) -> list[SummaryRow]:
    """The lines of a benchmark's summary: one for each set, or why there are none."""
    if measurement.problem is not None:
        return [SummaryRow("Search:", f"not measured: {measurement.problem}")]
    sets: dict[str, list[Score]] = {}
    for score in measurement.scores:
        sets.setdefault(score.set, []).append(score)
    return [
        SummaryRow(
            f"Search ({name}):",
            "right page first: "
            + ", ".join(f"{score.first}/{score.queries} {score.kind}" for score in scores)
            + "; top five: "
            + ", ".join(f"{score.top_five}/{score.queries} {score.kind}" for score in scores),
        )
        for name, scores in sets.items()
    ]


# ── The browser ───────────────────────────────────────────────────────────────


def find_chrome() -> str | None:
    """The browser `CHROME` names, or else one of the usual names on `PATH`."""
    return os.environ.get("CHROME") or next(filter(None, map(shutil.which, CHROME_NAMES)), None)


class DriverServer(ThreadingHTTPServer):
    """Serves a site on this machine, with the page driving its search beside it."""

    daemon_threads = True

    def __init__(self, site: Path, queries: Sequence[Query]) -> None:
        """Listen on a free port; `serve_forever` answers."""
        super().__init__(("127.0.0.1", 0), partial(DriverHandler, directory=str(site)))
        self.driver_files = {
            "driver.html": ("text/html", DRIVER_PATH.read_bytes()),
            "queries.json": (
                "application/json",
                json.dumps([query["query"] for query in queries]).encode(),
            ),
        }
        self.answer: bytes | None = None
        self.answered = threading.Event()

    @property
    def driver_url(self) -> str:
        """The page to open."""
        return f"http://127.0.0.1:{self.server_port}{DRIVER_PREFIX}driver.html"


class DriverHandler(SimpleHTTPRequestHandler):
    """Answers one request to a `DriverServer`."""

    @property
    def driver(self) -> DriverServer:
        """The server this answers for."""
        return cast("DriverServer", self.server)

    def do_GET(self) -> None:
        """Send a file of the driver, or one of the site."""
        name = self.path.removeprefix(DRIVER_PREFIX)
        if name not in self.driver.driver_files:
            super().do_GET()
            return
        content_type, body = self.driver.driver_files[name]
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self) -> None:
        """Take the driver's answer."""
        self.driver.answer = self.rfile.read(int(self.headers["Content-Length"]))
        self.send_response(HTTPStatus.NO_CONTENT)
        self.end_headers()
        self.driver.answered.set()

    def log_request(self, code: int | str = "-", size: int | str = "-") -> None:
        """Keep quiet about each request; a file that is missing is still reported."""


@contextmanager
def serve(site: Path, queries: Sequence[Query]) -> Generator[DriverServer]:
    """A `DriverServer` answering in the background."""
    with DriverServer(site, queries) as server:
        thread = threading.Thread(target=server.serve_forever)
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join()


@contextmanager
def open_browser(chrome: str, url: str) -> Generator[tuple[subprocess.Popen[str], TextIO]]:
    """Chrome without a window, showing `url` with a profile of its own, and its log."""
    # Its helpers may write to the profile for a moment after it ended.
    with tempfile.TemporaryDirectory(prefix="rinx-search-", ignore_cleanup_errors=True) as profile:
        command = [
            chrome,
            "--headless=new",
            f"--user-data-dir={profile}",
            "--no-first-run",
            "--disable-gpu",
            # A page's web fonts must not wait for the network.
            "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
            url,
        ]
        with (Path(profile) / "stderr.txt").open("w+", encoding="utf-8") as log:
            try:
                process = subprocess.Popen(
                    command, stdout=subprocess.DEVNULL, stderr=log, text=True
                )
            except OSError as error:
                msg = f"Chrome does not start: {error}"
                raise MeasureError(msg) from error
            try:
                yield process, log
            finally:
                process.terminate()
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()


def run_queries(site: Path, queries: Sequence[Query], chrome: str, timeout: float) -> Found:
    """What the site's search page lists for each query.

    Raises:
        MeasureError: the browser or the search failed.

    """
    deadline = time.monotonic() + timeout
    with serve(site, queries) as server:
        with open_browser(chrome, server.driver_url) as (process, log):
            while not server.answered.wait(0.1):
                if process.poll() is not None:
                    log.seek(0)
                    said = (log.read().strip().splitlines() or ["it said nothing"])[-1]
                    msg = f"Chrome ended with status {process.returncode}: {said}"
                    raise MeasureError(msg)
                if time.monotonic() > deadline:
                    msg = f"Chrome gave no result within {timeout:g} s"
                    raise MeasureError(msg)
        answer = json.loads(server.answer or b"{}")
    if "found" not in answer:
        raise MeasureError(answer["error"])
    return answer["found"]


def measure(
    site: Path, queries: Sequence[Query], chrome: str | None, timeout: float = TIMEOUT_SECONDS
) -> Measurement:
    """The score of a built site, or what kept it from being measured."""
    if not (site / "search.html").is_file():
        return Measurement(problem=f"{site} has no search.html")
    if chrome is None:
        return Measurement(problem="no Chrome or Chromium on PATH, and CHROME names none")
    try:
        found = run_queries(site, queries, chrome, timeout)
    except MeasureError as error:
        return Measurement(problem=str(error))
    return Measurement(score_queries(queries, found), found)


def main(argv: list[str] | None = None) -> int:
    """Print the score of one site, failing only if there is none."""
    parser = argparse.ArgumentParser(description="Score the search of a built site.")
    parser.add_argument("site", type=Path, help="the site's root directory, with search.html")
    parser.add_argument("--queries", type=Path, default=QUERIES_PATH)
    parser.add_argument("--json", type=Path, help="also write the score to this file")
    args = parser.parse_args(argv)

    # `bazel run` starts a program elsewhere than where it was called.
    called_from = Path(os.environ.get("BUILD_WORKING_DIRECTORY", ""))
    queries = read_queries(called_from / args.queries)
    measurement = measure(called_from / args.site, queries, find_chrome())
    print(render_report(queries, measurement), end="")
    if args.json is not None:
        (called_from / args.json).write_text(to_json(queries, measurement) + "\n", encoding="utf-8")
    return 0 if measurement.problem is None else 1


if __name__ == "__main__":
    sys.exit(main())
