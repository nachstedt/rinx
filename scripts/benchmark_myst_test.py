import io
import subprocess
from collections import Counter
from pathlib import Path

import pytest

import benchmark_common
import benchmark_myst
import myst_corpora
from benchmark_common import BuildResult, RunOutputs, WarningEntry
from benchmark_myst import CorpusBuild
from myst_corpora import CORPORA, Project

MYST_PARSER, MYSTMD = CORPORA
KBD: WarningEntry = {"kind": "interpreted.unsupported-role", "target": "kbd"}
LOG = (
    "warning: myst_parser/docs/a.md:1:1: interpreted.unsupported-role: role 'kbd' is not "
    "supported by rinx yet; shown as written\n"
    "warning: myst_parser/docs/a.md:2:1: interpreted.unsupported-role: role 'kbd' is not "
    "supported by rinx yet; shown as written\n"
)


def corpus_build(log: str = LOG, *, succeeded: bool = True) -> CorpusBuild:
    result = BuildResult(succeeded=succeeded, warmup_seconds=1.0, corpus_seconds=2.0)
    return CorpusBuild(result, 0.5 if succeeded else None, log)


@pytest.fixture
def workspace(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    """A workspace with one page of the first corpus, and rinx's root as current directory."""
    docs = MYST_PARSER.docs(tmp_path / "work")
    docs.mkdir(parents=True)
    (docs / "a.md").write_text("{kbd}`x`\n{kbd}`y` {ref}`z`\n")
    root = tmp_path / "root"
    (root / "scripts").mkdir(parents=True)
    monkeypatch.chdir(root)
    return tmp_path / "work"


class TestWithoutRefused:
    def test_refused_settings_go_and_each_is_a_warning(self) -> None:
        # Given what rinx says of a table with a setting and an extension it lacks
        message = (
            "`myst.enable_extensions` names `fieldlist`, which is not supported by rinx: no; "
            "`myst.footnote_transition` is not supported by rinx: no; check"
        )
        settings: dict[str, myst_corpora.Setting] = {
            "enable_extensions": ["alert", "fieldlist"],
            "footnote_transition": True,
            "heading_anchors": 2,
        }

        # When
        kept, warnings = benchmark_myst.without_refused(settings, message)

        # Then
        assert kept == {"enable_extensions": ["alert"], "heading_anchors": 2}
        assert [warning["target"] for warning in warnings] == [
            "enable_extensions: fieldlist",
            "footnote_transition",
        ]


class TestDropRefusedSettings:
    def test_an_answer_that_names_no_setting_ends_the_run(
        self, monkeypatch: pytest.MonkeyPatch
    ) -> None:
        # Given a rinx that fails for another reason
        failed = subprocess.CompletedProcess([], 1, "", "no such file")
        monkeypatch.setattr(subprocess, "run", lambda *_args, **_kwargs: failed)

        # When / Then
        with pytest.raises(SystemExit, match="no such file"):
            benchmark_myst.drop_refused_settings(Path("rinx"), Project({}, []))

    def test_settings_rinx_takes_stay(self, monkeypatch: pytest.MonkeyPatch) -> None:
        # Given
        worked = subprocess.CompletedProcess([], 0, "", "")
        monkeypatch.setattr(subprocess, "run", lambda *_args, **_kwargs: worked)
        project = Project({"heading_anchors": 2}, [])

        # When / Then
        assert benchmark_myst.drop_refused_settings(Path("rinx"), project) == []
        assert project.settings == {"heading_anchors": 2}


class TestGenerateWorkspace:
    def test_it_holds_the_inventories_and_nothing_old(
        self, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
    ) -> None:
        # Given
        root, target = tmp_path / "rinx", tmp_path / "work"
        (root / myst_corpora.INVENTORIES).mkdir(parents=True)
        (root / myst_corpora.INVENTORIES / "s.inv").write_text("x")
        (root / "templates").mkdir()
        (root / "templates/default.html").write_text("")
        (target / "old").mkdir(parents=True)
        monkeypatch.chdir(root)

        # When
        benchmark_myst.generate_workspace(target, str(root))

        # Then
        assert not (target / "old").exists()
        assert (target / "MODULE.bazel").exists()
        assert (target / "inventories/s.inv").read_text() == "x"
        assert "exports_files" in (target / "inventories/BUILD.bazel").read_text()


class TestCloneCorpora:
    def test_a_corpus_that_cannot_be_fetched_ends_the_run(
        self, monkeypatch: pytest.MonkeyPatch, tmp_path: Path
    ) -> None:
        # Given
        def clone(repo_url: str, *_args: object) -> bool:
            return repo_url != MYSTMD.repo_url

        monkeypatch.setattr(benchmark_common, "clone_commit", clone)

        # When / Then
        with pytest.raises(SystemExit, match="mystmd"):
            benchmark_myst.clone_corpora(tmp_path)


class TestBuildCorpus:
    def test_the_second_build_takes_the_edit_back(
        self, monkeypatch: pytest.MonkeyPatch, tmp_path: Path
    ) -> None:
        # Given
        page = MYSTMD.docs(tmp_path) / MYSTMD.edited
        page.parent.mkdir(parents=True)
        page.write_text("Text")
        seen = []

        def build(directory: Path, _target: str, log: str) -> tuple[bool, float]:
            seen.append(page.read_text())
            (directory / log).write_text(f"log {len(seen)}")
            return True, float(len(seen))

        monkeypatch.setattr(benchmark_common, "timed_bazel_build", build)
        monkeypatch.setattr(benchmark_common, "discard_stale_corpus_outputs", lambda *_args: None)

        # When
        built = benchmark_myst.build_corpus(MYSTMD, tmp_path, 9.0)

        # Then the warnings are those of the build that read every page
        assert seen == ["Text" + benchmark_myst.EDIT, "Text"]
        assert built == CorpusBuild(BuildResult(True, 9.0, 1.0), 2.0, "log 1")


class TestConstructOf:
    @pytest.mark.parametrize(
        ("code", "message", "expected"),
        [
            ("directive.unknown", "unknown directive type 'card'", "card"),
            (
                "directive.unknown-option",
                "Invalid or non-standard Sphinx code option encountered: :filename: a.yml",
                "code :filename:",
            ),
            (
                "directive.unknown-option",
                "Invalid or non-standard Sphinx code option encountered: filename: a.yml",
                "code :filename:",
            ),
            ("directive.missing-argument", "figure: 1 argument(s) required", "figure"),
            ("attribute.unused", "`a=b` has no effect on `c`", "a=b"),
            ("math.invalid-latex", 'invalid math: Unknown command "\\x".', "\\x"),
            ("footnote.unsupported", "footnotes are not supported by rinx yet", ""),
        ],
    )
    def test_the_construct_is_named_without_the_words_around_it(
        self, code: str, message: str, expected: str
    ) -> None:
        # Given / When / Then
        assert benchmark_myst.construct_of(code, message) == expected


class TestCategoryOf:
    @pytest.mark.parametrize(
        ("code", "expected"),
        [
            ("setting", "Settings and extensions"),
            ("directive.unknown-option", "Options"),
            ("directive.unknown", "Directives"),
            ("interpreted.unknown-role", "Roles"),
            ("link.broken-ref", "Links"),
            ("footnote.unsupported", "Other syntax"),
        ],
    )
    def test_each_code_has_one(self, code: str, expected: str) -> None:
        # Given / When / Then
        assert benchmark_myst.category_of(code) == expected


class TestByConstruct:
    def test_pages_and_words_are_gone(self) -> None:
        # Given
        occurrences = benchmark_common.build_warning_occurrences(LOG)

        # When / Then
        assert benchmark_myst.by_construct(occurrences) == [KBD, KBD]


class TestFormatConstruct:
    def test_a_code_about_one_construct_alone_says_so(self) -> None:
        # Given / When / Then
        entry: WarningEntry = {"kind": "footnote.unsupported", "target": ""}
        assert benchmark_myst.format_construct(entry) == "footnote.unsupported: (all)"
        assert benchmark_myst.format_construct(KBD, include_kind=False) == "kbd"


class TestFaultsOfWhitelist:
    @pytest.mark.parametrize(
        ("more", "fault"),
        [
            ({}, "no class of"),
            ({"classification": "nonsense"}, "no class of"),
            ({"classification": "other-dialect"}, "the dialect rinx reads"),
            ({"classification": "rst-too"}, "names no issue"),
            ({"classification": "filed", "issue": 831}, None),
            ({"classification": "corpus"}, None),
            ({"classification": "out-of-scope"}, "no reason"),
            ({"classification": "out-of-scope", "comment": "a"}, None),
        ],
    )
    def test_an_entry_says_what_it_is(self, more: WarningEntry, fault: str | None) -> None:
        # When
        faults = benchmark_myst.faults_of_whitelist([{**KBD, **more}], is_other_dialect=False)

        # Then
        assert len(faults) == (fault is not None)
        assert fault is None or fault in faults[0]

    def test_another_dialect_is_a_class_where_there_is_one(self) -> None:
        # Given / When / Then
        entry: WarningEntry = {**KBD, "classification": "other-dialect"}
        assert not benchmark_myst.faults_of_whitelist([entry], is_other_dialect=True)

    @pytest.mark.parametrize("corpus", CORPORA, ids=lambda corpus: corpus.key)
    def test_the_whitelists_have_none(self, corpus: myst_corpora.Corpus) -> None:
        # Given
        whitelist = Path(__file__).parent / benchmark_myst.whitelist_of(corpus).name
        entries = benchmark_common.load_whitelist(whitelist)

        # When / Then
        assert entries
        assert not benchmark_myst.faults_of_whitelist(
            entries, is_other_dialect=corpus.is_other_dialect
        )


class TestClassified:
    def test_uses_of_one_construct_are_one_finding_with_its_entry(self) -> None:
        # Given
        entry: WarningEntry = {**KBD, "classification": "rst-too", "issue": 831}
        other: WarningEntry = {"kind": "directive.unknown", "target": "card"}

        # When
        findings = benchmark_myst.classified([other, KBD, KBD], ["c", "b", "a"], [entry])

        # Then
        assert findings == [(entry, 2, ["a", "b"]), (other, 1, ["c"])]


class TestClassLabel:
    def test_the_issue_is_named(self) -> None:
        # Given / When / Then
        label = benchmark_myst.class_label
        assert label(KBD) == "NOT CLASSIFIED"
        assert label({"classification": "corpus"}) == "a fault of the corpus"
        assert label({"classification": "filed", "issue": 1}) == "a filed issue, #1"
        assert label({"classification": "filed", "issue": "TODO: x"}) == "a filed issue, TODO: x"


class TestWriteFindings:
    def test_each_category_lists_its_constructs(self) -> None:
        # Given
        out = io.StringIO()
        findings = benchmark_myst.classified([KBD, KBD], ["a.md", "b.md"], [])

        # When
        benchmark_myst.write_findings(out, findings)

        # Then
        assert "Roles (2):" in out.getvalue()
        assert "    2  interpreted.unsupported-role: kbd [NOT CLASSIFIED] in a.md and 1 more" in (
            out.getvalue()
        )


class TestCountUses:
    def test_what_was_warned_about_is_unsupported(self, workspace: Path) -> None:
        # When
        uses = benchmark_myst.count_uses(MYST_PARSER, Project({}, ["a.md"]), workspace, [KBD])

        # Then
        assert uses.roles.unsupported == Counter(kbd=2)
        assert uses.roles.supported == Counter(ref=1)


class TestAnalyze:
    def test_a_classified_warning_passes_and_is_counted(self, workspace: Path) -> None:
        # Given
        entry: WarningEntry = {**KBD, "classification": "rst-too", "issue": "TODO: kbd"}
        benchmark_common.write_whitelist(benchmark_myst.whitelist_of(MYST_PARSER), [entry])
        project = Project({}, ["a.md"], notes=["A note."])

        # When
        rows, failures = benchmark_myst.analyze(MYST_PARSER, project, workspace, corpus_build(), [])

        # Then
        assert failures == []
        values = {row.label: row.value for row in rows}
        assert values["Warnings:"] == "2 about 1 constructs"
        assert values["- unsupported in reStructuredText too:"] == "2"
        assert values["Roles supported:"] == "1 of 3 uses (33 %)"
        assert values["After an edit of one page:"] == "0.5 s"
        assert values["Issues to file:"] == "1"
        assert "- A note." in benchmark_myst.report_of(MYST_PARSER).read_text()

    def test_a_warning_without_an_entry_fails_and_a_stale_entry_goes(self, workspace: Path) -> None:
        # Given an entry about something else
        stale: WarningEntry = {"kind": "x.y", "target": "z", "classification": "corpus"}
        path = benchmark_myst.whitelist_of(MYST_PARSER)
        benchmark_common.write_whitelist(path, [stale])

        # When
        rows, failures = benchmark_myst.analyze(
            MYST_PARSER, Project({}, ["a.md"]), workspace, corpus_build(), []
        )

        # Then
        assert len(failures) == 1
        assert "kbd: a warning without an entry" in failures[0]
        assert ("Stale whitelist entries:", "1 (removed)") in rows
        assert benchmark_common.load_whitelist(path) == []

    def test_a_failed_build_leaves_the_whitelist_alone(self, workspace: Path) -> None:
        # Given
        stale: WarningEntry = {"kind": "x.y", "target": "z", "classification": "corpus"}
        path = benchmark_myst.whitelist_of(MYST_PARSER)
        benchmark_common.write_whitelist(path, [stale])

        # When
        rows, _ = benchmark_myst.analyze(
            MYST_PARSER, Project({}, ["a.md"]), workspace, corpus_build(succeeded=False), []
        )

        # Then
        assert ("After an edit of one page:", "not run") in rows
        assert benchmark_common.load_whitelist(path) == [stale]


class TestOutputsOf:
    def test_each_corpus_has_a_directory_for_its_site(self) -> None:
        # Given
        outputs = RunOutputs(Path("sites"), Path("summary.md"))

        # When / Then
        assert benchmark_myst.outputs_of(MYSTMD, outputs) == RunOutputs(
            Path("sites/mystmd"), Path("summary.md")
        )
        assert benchmark_myst.outputs_of(MYSTMD, RunOutputs()) == RunOutputs()


class TestReportOf:
    def test_each_corpus_has_files_of_its_own(self) -> None:
        # Given / When / Then
        assert benchmark_myst.report_of(MYST_PARSER) == Path("benchmark_myst_parser_result.txt")
        assert benchmark_myst.whitelist_of(MYSTMD) == Path("scripts/mystmd_warnings_whitelist.json")
