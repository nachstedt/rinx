"""Tests for the search's quality score.

None needs a browser: a program speaking to the driver's server as the page
would stands in for it.
"""

import json
import os
import subprocess
import sys
import textwrap
from pathlib import Path

import pytest

import search_quality
from search_quality import Measurement, Query, Score

QUERIES: list[Query] = [
    {"set": "development", "kind": "api", "query": "dumps", "pages": ["json.html"]},
    {
        "set": "development",
        "kind": "api",
        "query": "load",
        "pages": ["json.html"],
        "also": ["pickle.html"],
    },
    {"set": "check", "kind": "prose", "query": "sort a list", "pages": ["a.html", "b.html"]},
]


@pytest.fixture
def site(tmp_path: Path) -> Path:
    path = tmp_path / "site"
    path.mkdir()
    (path / "search.html").write_text("<p>search</p>", encoding="utf-8")
    return path


def fake_browser(tmp_path: Path, body: str) -> str:
    """A program called as Chrome is, running `body` with the page's address in `url`."""
    program = tmp_path / "browser"
    program.write_text(
        f"#!{sys.executable}\n"
        "import json, sys, time\n"
        "from urllib.request import Request, urlopen\n"
        "url = sys.argv[-1]\n" + textwrap.dedent(body),
        encoding="utf-8",
    )
    program.chmod(0o755)
    return str(program)


# Asks for what the page would, and answers every query with one page.
ANSWERING = """
    with urlopen(url) as page, urlopen(url.replace("driver.html", "queries.json")) as queries:
        assert b"queries.json" in page.read()
        found = {query: ["json.html"] for query in json.load(queries)}
    with urlopen(url.replace("search_quality/driver.html", "search.html")) as page:
        assert page.read() == b"<p>search</p>"
    data = json.dumps({"found": found}).encode()
    urlopen(Request(url.replace("driver.html", "results"), data=data)).close()
    time.sleep(60)
"""


class TestReadQueries:
    def test_reads_the_checked_in_queries(self) -> None:
        # Given / When
        queries = search_quality.read_queries(search_quality.QUERIES_PATH)

        # Then
        assert {query["set"] for query in queries} == {"development", "check", "second-check"}
        assert all(query["query"] and query["pages"] for query in queries)


class TestRankOf:
    def test_is_the_place_of_the_first_expected_page(self) -> None:
        # Given / When / Then
        assert search_quality.rank_of(["x.html", "b.html", "a.html"], ["a.html", "b.html"]) == 2

    def test_is_none_for_a_page_not_found(self) -> None:
        # Given / When / Then
        assert search_quality.rank_of(["x.html"], ["a.html"]) is None


class TestScoreQueries:
    def test_counts_each_set_and_kind_apart_in_the_order_of_the_file(self) -> None:
        # Given one query answered first, one only by a page that is right as
        # well, and one whose page comes sixth
        found = {
            "dumps": ["json.html"],
            "load": ["pickle.html", "x.html", "json.html"],
            "sort a list": ["1", "2", "3", "4", "5", "a.html"],
        }

        # When
        scores = search_quality.score_queries(QUERIES, found)

        # Then
        assert scores == [
            Score("development", "api", 2, first=1, top_five=2, first_also=2, top_five_also=2),
            Score("check", "prose", 1, first=0, top_five=0, first_also=0, top_five_also=0),
        ]


class TestRenderReport:
    def test_shows_a_table_and_what_was_not_first(self) -> None:
        # Given
        found = {"dumps": ["json.html"], "load": ["pickle.html", "json.html"], "sort a list": []}
        scores = search_quality.score_queries(QUERIES, found)

        # When
        report = search_quality.render_report(QUERIES, Measurement(scores, found))

        # Then
        lines = [line.split() for line in report.splitlines()]
        assert ["development", "api", "2", "1", "2", "2", "2"] in lines
        assert ["check", "prose", "1", "0", "0", "0", "0"] in lines
        assert "  2nd or later: 'load' at 2, after pickle.html" in report
        assert "  not found: 'sort a list', expected a.html or b.html" in report
        assert "'dumps'" not in report

    def test_says_why_there_is_no_score(self) -> None:
        # Given / When / Then
        measurement = Measurement(problem="no Chrome")
        assert search_quality.render_report(QUERIES, measurement) == "Not measured: no Chrome\n"


class TestToJson:
    def test_holds_the_scores_and_the_place_of_each_query(self) -> None:
        # Given
        found = {"dumps": ["json.html"], "load": ["x.html"], "sort a list": ["x.html", "b.html"]}
        scores = search_quality.score_queries(QUERIES, found)

        # When
        written = json.loads(search_quality.to_json(QUERIES, Measurement(scores, found)))

        # Then
        assert written["scores"][0] == {
            "set": "development",
            "kind": "api",
            "queries": 2,
            "first": 1,
            "top_five": 1,
            "first_also": 1,
            "top_five_also": 1,
        }
        assert [entry["rank"] for entry in written["queries"]] == [1, None, 2]
        assert written["queries"][2]["found"] == ["x.html", "b.html"]


class TestFindChrome:
    def test_takes_the_one_the_environment_names(self, monkeypatch: pytest.MonkeyPatch) -> None:
        # Given
        monkeypatch.setenv("CHROME", "/opt/my chrome")

        # When / Then
        assert search_quality.find_chrome() == "/opt/my chrome"

    def test_looks_for_the_usual_names_on_the_path(
        self, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
    ) -> None:
        # Given
        monkeypatch.delenv("CHROME", raising=False)
        monkeypatch.setenv("PATH", str(tmp_path))
        assert search_quality.find_chrome() is None
        chromium = tmp_path / "chromium"
        chromium.touch(mode=0o755)

        # When / Then
        assert search_quality.find_chrome() == str(chromium)


class TestMeasure:
    def test_scores_what_the_browser_reports(self, site: Path, tmp_path: Path) -> None:
        # Given a browser that would stay open, as Chrome does
        chrome = fake_browser(tmp_path, ANSWERING)

        # When
        measurement = search_quality.measure(site, QUERIES, chrome)

        # Then
        assert measurement.problem is None
        assert measurement.found["load"] == ["json.html"]
        assert [score.first for score in measurement.scores] == [2, 0]

    def test_reports_what_went_wrong_in_the_page(self, site: Path, tmp_path: Path) -> None:
        # Given
        chrome = fake_browser(
            tmp_path,
            """
            data = b'{"error": "the full text could not be loaded"}'
            urlopen(Request(url.replace("driver.html", "results"), data=data)).close()
            time.sleep(60)
            """,
        )

        # When
        measurement = search_quality.measure(site, QUERIES, chrome)

        # Then
        assert measurement == Measurement(problem="the full text could not be loaded")

    def test_reports_a_browser_that_ends_by_itself(self, site: Path, tmp_path: Path) -> None:
        # Given
        chrome = fake_browser(tmp_path, "sys.exit('no usable sandbox')")

        # When
        problem = search_quality.measure(site, QUERIES, chrome).problem

        # Then
        assert problem == "Chrome ended with status 1: no usable sandbox"

    def test_gives_up_on_a_browser_that_never_answers(self, site: Path, tmp_path: Path) -> None:
        # Given
        chrome = fake_browser(tmp_path, "time.sleep(60)")

        # When
        problem = search_quality.measure(site, QUERIES, chrome, timeout=0.5).problem

        # Then
        assert problem == "Chrome gave no result within 0.5 s"

    def test_reports_a_browser_that_cannot_start(self, site: Path, tmp_path: Path) -> None:
        # Given / When
        problem = search_quality.measure(site, QUERIES, str(tmp_path / "gone")).problem

        # Then
        assert problem is not None
        assert problem.startswith("Chrome does not start: ")

    def test_needs_a_browser(self, site: Path) -> None:
        # Given / When
        problem = search_quality.measure(site, QUERIES, None).problem

        # Then
        assert problem is not None
        assert "no Chrome or Chromium on PATH" in problem

    def test_needs_a_site_with_a_search(self, tmp_path: Path) -> None:
        # Given / When
        problem = search_quality.measure(tmp_path, QUERIES, "chrome").problem

        # Then
        assert problem == f"{tmp_path} has no search.html"


class TestSummaryRows:
    def test_gives_each_set_a_line(self) -> None:
        # Given
        scores = [
            Score("check", "api", 4, first=3, top_five=4, first_also=3, top_five_also=4),
            Score("check", "prose", 5, first=2, top_five=5, first_also=2, top_five_also=5),
        ]

        # When / Then
        assert search_quality.summary_rows(Measurement(scores)) == [
            (
                "Search (check):",
                "right page first: 3/4 api, 2/5 prose; top five: 4/4 api, 5/5 prose",
            )
        ]

    def test_says_why_there_is_no_score(self) -> None:
        # Given / When / Then
        assert search_quality.summary_rows(Measurement(problem="no Chrome")) == [
            ("Search:", "not measured: no Chrome")
        ]


class TestMain:
    def test_prints_the_report_and_writes_the_json(
        self,
        site: Path,
        tmp_path: Path,
        monkeypatch: pytest.MonkeyPatch,
        capsys: pytest.CaptureFixture[str],
    ) -> None:
        # Given
        monkeypatch.setenv("CHROME", fake_browser(tmp_path, ANSWERING))
        output = tmp_path / "score.json"

        # When
        status = search_quality.main([str(site), "--json", str(output)])

        # Then
        assert status == 0
        assert "development" in capsys.readouterr().out
        assert json.loads(output.read_text(encoding="utf-8"))["scores"]

    def test_fails_without_a_score(
        self,
        site: Path,
        monkeypatch: pytest.MonkeyPatch,
        capsys: pytest.CaptureFixture[str],
    ) -> None:
        # Given
        monkeypatch.delenv("CHROME", raising=False)
        monkeypatch.setenv("PATH", os.devnull)

        # When / Then
        assert search_quality.main([str(site)]) == 1
        assert "Not measured: no Chrome" in capsys.readouterr().out


def test_runs_as_a_script() -> None:
    # Given / When
    result = subprocess.run(
        [sys.executable, search_quality.__file__, "--help"],
        capture_output=True,
        text=True,
        check=False,
    )

    # Then
    assert result.returncode == 0
    assert "--json" in result.stdout
