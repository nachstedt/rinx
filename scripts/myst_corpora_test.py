import tomllib
from pathlib import Path

import pytest

import benchmark_common
import myst_corpora
from benchmark_common import Migration, MigrationFinding
from myst_corpora import CORPORA, Project, TocEntry

TOC = """project:
  toc:
    - file: index.md
    # - file: old.md
    - title: First steps
      children:
        - file: start.md # soon
        - file: book.ipynb
    - file: more.md
      children:
        - file: a.md
        - title: Cases
          children:
            - file: b.md
    - title: Reference
      file: c.md

extends:
  - abbreviations.yml
"""


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


class TestRenameDirective:
    def test_only_the_directive_of_that_name_is_renamed(self, tmp_path: Path) -> None:
        # Given
        write(tmp_path / "a.md", ":::{old}\n  ```{old} x\n```{older}\n{old}`x`\n")

        # When
        note = myst_corpora.rename_directive(tmp_path, ["a.md"], "old", "new")

        # Then
        assert (tmp_path / "a.md").read_text() == ":::{new}\n  ```{new} x\n```{older}\n{old}`x`\n"
        assert note.startswith("2 directives {old}")


class TestRewritePages:
    def test_every_match_is_counted_and_replaced(self, tmp_path: Path) -> None:
        # Given
        write(tmp_path / "a.md", "x\ny x\n")
        write(tmp_path / "b.md", "x\n")

        # When
        count = myst_corpora.rewrite_pages(tmp_path, ["a.md", "b.md"], "^(x)$", r"\1!")

        # Then
        assert count == 2
        assert (tmp_path / "a.md").read_text() == "x!\ny x\n"


class TestMakeRootPathsRelative:
    def test_only_a_path_to_a_file_changes(self, tmp_path: Path) -> None:
        # Given
        write(tmp_path / "images/a.png", "")
        write(tmp_path / "b/c.md", "![](/images/a.png) [x](/x)\n```{figure} /images/a.png\n```\n")
        write(tmp_path / "d.md", "[a](/b/c.md#e) <project:/b/c.md>\n")

        # When
        note = myst_corpora.make_root_paths_relative(tmp_path, ["b/c.md", "d.md"])

        # Then
        assert (tmp_path / "b/c.md").read_text() == (
            "![](../images/a.png) [x](/x)\n```{figure} ../images/a.png\n```\n"
        )
        assert (tmp_path / "d.md").read_text() == "[a](./b/c.md#e) <project:./b/c.md>\n"
        assert note.startswith("4 paths")


class TestWriteEmbedsAsRoles:
    def test_an_embed_becomes_a_role_but_not_in_code(self, tmp_path: Path) -> None:
        # Given
        write(tmp_path / "a.md", "![](#b) ![c](d.png) `![](#e)`\n:::{figure} #f\n")

        # When
        note = myst_corpora.write_embeds_as_roles(tmp_path, ["a.md"])

        # Then
        assert (tmp_path / "a.md").read_text() == (
            "{embed}`#b` ![c](d.png) `![](#e)`\n:::{embed} #f\n"
        )
        assert note.startswith("2 embeds")


class TestEmptyVideos:
    def test_every_video_is_empty(self, tmp_path: Path) -> None:
        # Given
        write(tmp_path / "a/b.mp4", "film")

        # When
        note = myst_corpora.empty_videos(tmp_path)

        # Then
        assert (tmp_path / "a/b.mp4").read_bytes() == b""
        assert note.startswith("1 videos")


class TestWriteApiPage:
    def test_the_page_is_there(self, tmp_path: Path) -> None:
        # When
        note = myst_corpora.write_api_page(tmp_path)

        # Then
        assert (tmp_path / myst_corpora.API_PAGE).is_file()
        assert myst_corpora.API_PAGE in note


# What `rinx init` writes for a project with one page that reads one file.
MIGRATED = """load("@rinx//:defs.bzl", "rinx_library", "rinx_site")

rinx_library(
    name = "docs",
    parse_data = ["a.csv"],
    images = ["a.svg"],
)

rinx_site(
    name = "site",
    deps = [":docs"],
)
"""


class TestMystParserProject:
    def test_every_page_is_a_document(self, tmp_path: Path) -> None:
        # Given
        write(tmp_path / "a/b.md", "```{syntax-example}\n```\n")

        # When
        project = myst_corpora.myst_parser_project(tmp_path)

        # Then
        assert project.documents == ["a/b.md", "apidocs/index.rst"]
        assert "1 directives {syntax-example}" in "\n".join(project.notes)


def migration(*findings: MigrationFinding) -> Migration:
    return Migration(files=[], findings=list(findings))


class TestRefusedSettings:
    def test_a_refused_setting_and_a_refused_entry_are_named(self) -> None:
        # Given
        messages = (
            "conf.py:1: `myst_enable_extensions` names `fieldlist`, which is not supported by rinx",
            "conf.py:2: `myst_footnote_transition` is not supported by rinx: no",
            "conf.py:3: `language` must be a string",
        )

        # When
        warnings = myst_corpora.refused_settings(
            migration(*(MigrationFinding(kind="configuration", message=it) for it in messages))
        )

        # Then
        assert [warning["target"] for warning in warnings] == [
            "enable_extensions: fieldlist",
            "footnote_transition",
        ]


class TestReplaceOnce:
    def test_a_text_that_is_not_there_once_is_an_error(self) -> None:
        # When / Then
        assert myst_corpora.replace_once("a b", "a", "c") == "c b"
        with pytest.raises(ValueError, match="does not hold this once: 'a'"):
            myst_corpora.replace_once("a a", "a", "c")


class TestInventoryRule:
    def test_the_address_ends_with_a_slash(self) -> None:
        # When / Then
        assert 'base_url = "https://s.org/en/"' in myst_corpora.inventory_rule(
            "s", "https://s.org/en"
        )


class TestMigrateProject:
    def test_the_build_gets_what_init_leaves_out(
        self, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
    ) -> None:
        # Given
        corpus = CORPORA[0]
        docs = corpus.docs(tmp_path)
        write(docs / "BUILD.bazel", MIGRATED)
        write(docs / "rinx.toml", "project = 'a'\n")
        write(docs / myst_corpora.PARSER_CONFIG, "[myst]\n")
        write(tmp_path / "inventories/s.inv", "")
        report = migration(
            {"kind": "inventory", "name": "s", "base_url": "https://s.org", "message": ""},
            {"kind": "inventory", "name": "t", "base_url": "https://t.org", "message": ""},
            {"kind": "outside-source-root", "path": str(docs.parent / "Y.md"), "message": ""},
            {"kind": "missing-file", "message": f"{docs}/a.png does not exist"},
        )
        monkeypatch.setattr(benchmark_common, "migrate_corpus", lambda *_args: report)
        project = Project(["x.md"])

        # When
        warnings = corpus.write(corpus, project, tmp_path, Path("rinx"), "7")

        # Then
        assert warnings == []
        build = (docs / "BUILD.bazel").read_text()
        for part in (
            'parse_data = ["//myst_parser:Y.md"] + ["a.csv"]',
            'images = ["_static/logo-wide.svg"] + ["a.svg"]',
            "//inventories:s.inv",
            'inventories = [":s"],',
            '"rinx_inventory", ',
        ):
            assert part in build
        assert (docs.parent / "BUILD.bazel").read_text() == 'exports_files(["Y.md"])\n'
        assert (docs / "rinx.toml").read_text().startswith("# Run 7\n")
        assert (docs / myst_corpora.PARSER_CONFIG).read_text() == "# Run 7\n[myst]\n"
        assert "left out: t." in project.notes[0]
        assert project.notes[1] == "Left out by rinx init: a.png does not exist"

    def test_a_failed_migration_ends_the_run(self, monkeypatch: pytest.MonkeyPatch) -> None:
        # Given
        monkeypatch.setattr(benchmark_common, "migrate_corpus", lambda *_args: None)

        # When / Then
        with pytest.raises(SystemExit, match="did not migrate"):
            CORPORA[0].write(CORPORA[0], Project([]), Path("w"), Path("rinx"), "7")


class TestReadToc:
    def test_pages_and_groups_nest_by_their_indentation(self) -> None:
        # Given / When / Then
        assert myst_corpora.read_toc(TOC) == [
            TocEntry(file="index.md"),
            TocEntry(
                title="First steps",
                children=[TocEntry(file="start.md"), TocEntry(file="book.ipynb")],
            ),
            TocEntry(
                file="more.md",
                children=[
                    TocEntry(file="a.md"),
                    TocEntry(title="Cases", children=[TocEntry(file="b.md")]),
                ],
            ),
            TocEntry(title="Reference", file="c.md"),
        ]

    def test_a_line_of_another_kind_is_an_error(self) -> None:
        # Given / When / Then
        with pytest.raises(ValueError, match="pattern"):
            myst_corpora.read_toc("toc:\n  - pattern: '*.md'\n")


class TestFilesOf:
    def test_every_file_is_named_in_order(self) -> None:
        # Given / When
        files = myst_corpora.files_of(myst_corpora.read_toc(TOC))

        # Then
        assert files == ["index.md", "start.md", "book.ipynb", "more.md", "a.md", "b.md", "c.md"]


class TestWriteToctrees:
    def test_each_page_gets_the_navigation_below_it(self, tmp_path: Path) -> None:
        # Given
        for name in ("index.md", "more.md", "c.md"):
            write(tmp_path / name, "x")

        # When
        toc = myst_corpora.read_toc(TOC)
        pages = myst_corpora.write_toctrees(tmp_path, "index.md", toc[1:])

        # Then
        assert pages == ["start.md", "more.md", "a.md", "b.md", "c.md"]
        assert (tmp_path / "c.md").read_text() == "x"
        assert (tmp_path / "index.md").read_text() == (
            "x\n\n```{toctree}\n:hidden:\n:caption: First steps\n\nstart.md\n```\n\n"
            "```{toctree}\n:hidden:\n\nmore.md\nc.md\n```\n"
        )
        assert ":caption: Cases\n\nb.md\n" in (tmp_path / "more.md").read_text()


class TestMystmdProject:
    def test_what_is_no_page_is_noted(self, tmp_path: Path) -> None:
        # Given
        write(tmp_path / "myst.yml", TOC)
        for name in ("index", "start", "more", "a", "b", "c", "README"):
            write(tmp_path / f"{name}.md", "```{myst}\n```\n")

        # When
        project = myst_corpora.mystmd_project(tmp_path)

        # Then
        assert project.documents == ["index.md", "start.md", "more.md", "a.md", "b.md", "c.md"]
        notes = "\n".join(project.notes)
        assert "6 directives {myst}" in notes
        assert "cannot read: book.ipynb." in notes
        assert "no pages: README.md." in notes


class TestCorpus:
    def test_the_docs_are_a_package_of_the_workspace(self) -> None:
        # Given
        corpus = CORPORA[0]

        # When / Then
        assert corpus.package == "myst_parser/docs"
        assert corpus.docs(Path("w")) == Path("w/myst_parser/docs")

    def test_clone_fetches_the_pinned_docs(self, monkeypatch: pytest.MonkeyPatch) -> None:
        # Given
        calls = []
        monkeypatch.setattr(
            benchmark_common, "clone_commit", lambda *args: calls.append(args) or True
        )
        corpus = CORPORA[1]

        # When / Then
        assert corpus.clone(Path("w"))
        assert calls == [(corpus.repo_url, corpus.revision, Path("w/mystmd"), ["docs"])]


class TestWriteProject:
    def test_the_build_names_all_the_project_has(self, tmp_path: Path) -> None:
        # Given
        corpus = CORPORA[1]
        docs = corpus.docs(tmp_path)
        docs.mkdir(parents=True)

        # When
        warnings = corpus.write(corpus, Project(["x.md"]), tmp_path, Path("rinx"), "7")

        # Then
        assert warnings == []
        assert '"x.md"' in (docs / "BUILD.bazel").read_text()
        site = (docs / "rinx.toml").read_text()
        assert site.startswith("# Run 7\n")
        assert tomllib.loads(site) == {"project": corpus.title, "root_doc": "mystmd/docs/index"}
        parser = (docs / myst_corpora.PARSER_CONFIG).read_text()
        assert parser.startswith("# Run 7\n")
        assert tomllib.loads(parser) == {"myst": myst_corpora.MYSTMD_SETTINGS}
