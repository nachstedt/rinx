"""The two Markdown documentations `benchmark_myst.py` builds, and their Bazel projects.

MyST-Parser's is a Sphinx project, which `rinx init --from-sphinx` migrates, as
a user's is; `migrate_project` adds what no migration can know. mystmd's has a
`myst.yml`, which rinx does not read: `mystmd_project` makes a `Project` of it,
and `write_project` writes that down for Bazel.

A `Project` also holds `notes`: whatever its build does differently from the
documentation's own, for the report. A setting, a page or a directive must
never be left out or replaced without one.
"""

import json
import re
from collections.abc import Callable, Iterable
from dataclasses import dataclass, field
from pathlib import Path

import benchmark_common
from benchmark_common import Migration, WarningEntry

# The directory of both repositories that holds their documentation, and the
# files in it that rinx reads the settings of the site and the pages from.
DOCS = "docs"
SITE_CONFIG = "rinx.toml"
PARSER_CONFIG = "rinx_parser.toml"

# Where the copies of other sites' inventories are, relative to the root of
# rinx's own workspace, and the package of a generated workspace they go into.
INVENTORIES = Path("scripts/myst_inventories")
INVENTORY_PACKAGE = "inventories"

IMAGE_SUFFIXES = ("gif", "jpeg", "jpg", "mp4", "png", "svg", "webp")


@dataclass
class Project:
    """How one documentation is built by rinx."""

    # Its pages, relative to its `docs` directory.
    documents: list[str]
    # What is built differently from the documentation's own build.
    notes: list[str] = field(default_factory=list)


@dataclass(frozen=True)
class Corpus:
    """One documentation the benchmark builds."""

    # What its published site and its whitelist are called by.
    key: str
    title: str
    # Its clone, a directory of the generated workspace.
    directory: str
    repo_url: str
    revision: str
    # Makes the clone's `docs` directory a project.
    prepare: Callable[[Path], Project]
    # Writes its build with the rinx binary, in a run called by the text, and
    # gives a warning for each setting rinx refuses. After `prepare`, which
    # changes the pages.
    write: Callable[["Corpus", Project, Path, Path, str], list[WarningEntry]]
    # The page that is edited to measure what a build after an edit takes.
    edited: str
    # Whether its Markdown is another dialect than the one rinx reads, so that
    # a warning may be about nothing else.
    is_other_dialect: bool

    def docs(self, workspace: Path) -> Path:
        """Where the documentation lies in `workspace`."""
        return workspace / self.directory / DOCS

    @property
    def package(self) -> str:
        """The Bazel package of the documentation."""
        return f"{self.directory}/{DOCS}"

    def clone(self, workspace: Path) -> bool:
        """Clones the pinned revision into `workspace`; whether that worked."""
        target = workspace / self.directory
        return benchmark_common.clone_commit(self.repo_url, self.revision, target, [DOCS])


# ── MyST-Parser: a Sphinx project ─────────────────────────────────────────────


def rewrite_pages(docs: Path, documents: Iterable[str], pattern: str, replacement: str) -> int:
    """Replaces what `pattern` matches in the Markdown `documents`; how often it did."""
    count = 0
    for name in documents:
        page = docs / name
        text, replaced = re.subn(pattern, replacement, page.read_text(), flags=re.MULTILINE)
        if replaced:
            page.write_text(text)
            count += replaced
    return count


def make_root_paths_relative(docs: Path, documents: Iterable[str]) -> str:
    """Writes `/images/a.png` as a path from its page, and gives the note about it.

    Both tools count such a path from the directory of the documentation, and
    rinx from the root of the Bazel workspace, which lies above it here.
    """
    path = re.compile(r"(?P<before>\]\(|\} |<project:)/(?P<path>[^\s)>#]+)")
    count = 0
    for name in documents:
        page = docs / name
        up = "../" * name.count("/") or "./"
        text = page.read_text()
        there = {
            found[0]: f"{found['before']}{up}{found['path']}"
            for found in path.finditer(text)
            if (docs / found["path"]).is_file()
        }
        for written, relative in there.items():
            count += text.count(written)
            text = text.replace(written, relative)
        page.write_text(text)
    return f"{count} paths from the root of the documentation are written as relative ones."


# What shows its content as source and as result here, and is not counted among
# the directives the pages use: the script writes it for another.
EXAMPLE = "myst-example"


def rename_directive(docs: Path, documents: Iterable[str], old: str, new: str) -> str:
    """Writes the directive `old` as `new` in `documents`, and gives the note about it.

    For a directive that shows its content as source and as result, under a
    name rinx does not have. Unknown, it would hide its whole content from the
    measurement, which in both projects is most of the syntax there is.
    """
    opening = rf"^(\s*[`:~]{{3,}}){{{re.escape(old)}}}"
    count = rewrite_pages(docs, documents, opening, rf"\1{{{new}}}")
    return f"{count} directives {{{old}}} are read as rinx's {{{new}}}, which does the same."


# The page that lists what sphinx-autodoc2 writes about MyST-Parser's code, which
# would not build here: the navigation names it, and a page of no library there
# is an error.
API_PAGE = "apidocs/index.rst"


def write_api_page(docs: Path) -> str:
    """Writes a stand-in for API_PAGE, and gives the note about it."""
    page = docs / API_PAGE
    page.parent.mkdir()
    page.write_text("""API reference
=============

sphinx-autodoc2 writes this page from the source code. rinx does not run it.
""")
    return f"{API_PAGE}, written by autodoc2 from the source code, is one sentence."


def myst_parser_project(docs: Path) -> Project:
    """MyST-Parser's documentation, whose settings `rinx init` takes from its `conf.py`."""
    api_note = write_api_page(docs)
    pages = [*docs.rglob("*.rst"), *docs.rglob("*.md")]
    documents = sorted(str(page.relative_to(docs)) for page in pages)
    return Project(
        documents=documents,
        notes=[
            rename_directive(docs, documents, "syntax-example", EXAMPLE),
            api_note,
            make_root_paths_relative(docs, documents),
            "The theme and the other extensions of conf.py are not used.",
        ],
    )


# What `rinx init` says about a setting that rinx knows and does not support.
REFUSED = re.compile(
    r"`myst_(?P<key>\w+)` (names `(?P<entry>\w+)`, which )?is not supported by rinx"
)

# What a migration reports about a setting of conf.py, about another site and
# about a file beside the documentation.
CONFIGURATION = "configuration"
INVENTORY = "inventory"
OUTSIDE = "outside-source-root"


# The image that a page shows by including a file beside `docs`. rinx init counts
# that file's paths from `docs`, but the build from the root of the workspace, so
# it says that there is no such image.
IMAGE_BY_INCLUDE = "_static/logo-wide.svg"


def refused_settings(migration: Migration) -> list[WarningEntry]:
    """A warning for each setting of `conf.py` that rinx does not support."""
    warnings: list[WarningEntry] = []
    for finding in migration.of_kind(CONFIGURATION):
        if refused := REFUSED.search(finding["message"]):
            key, entry = refused["key"], refused["entry"]
            warnings.append({"kind": "setting", "target": f"{key}: {entry}" if entry else key})
    return warnings


def replace_once(text: str, old: str, new: str) -> str:
    """`text` with `new` for its only `old`; an error when `old` is not there once."""
    if text.count(old) != 1:
        message = f"The build that rinx init wrote does not hold this once: {old!r}"
        raise ValueError(message)
    return text.replace(old, new)


def migrate_project(
    corpus: Corpus, project: Project, workspace: Path, binary: Path, run: str
) -> list[WarningEntry]:
    """Migrates `corpus` with `rinx init`, and adds what that leaves to its user.

    That is the inventories, of which the pages need those that lie in
    INVENTORIES (the sites change with every release of theirs, and one that
    does not answer must not fail the benchmark), and the files beside `docs`
    that pages include. For `run` see `write_project`.
    """
    docs = corpus.docs(workspace).resolve()
    migration = benchmark_common.migrate_corpus(binary, docs)
    if migration is None:
        message = f"rinx init did not migrate {corpus.title}."
        raise SystemExit(message)
    outside = sorted(
        str(Path(finding["path"]).relative_to(docs.parent))
        for finding in migration.of_kind(OUTSIDE)
    )
    (docs.parent / "BUILD.bazel").write_text(f"exports_files({json.dumps(outside)})\n")
    sites = {it["name"]: it["base_url"] for it in migration.of_kind(INVENTORY)}
    copies = workspace / INVENTORY_PACKAGE
    known = [name for name in sites if (copies / f"{name}.inv").is_file()]
    build = (docs / "BUILD.bazel").read_text()
    # A load is needed for the one rule that a migration does not use.
    build = replace_once(build, '"rinx_library", ', '"rinx_inventory", "rinx_library", ')
    labels = json.dumps([f"//{corpus.directory}:{name}" for name in outside])
    build = replace_once(build, "    parse_data = [", f"    parse_data = {labels} + [")
    images = f"    images = {json.dumps([IMAGE_BY_INCLUDE])} + ["
    build = replace_once(build, "    images = [", images)
    names = json.dumps([f":{name}" for name in known])
    deps = '    deps = [":docs"],'
    build = replace_once(build, deps, f"    inventories = {names},\n{deps}")
    rules = [inventory_rule(name, sites[name]) for name in known]
    (docs / "BUILD.bazel").write_text("\n".join([build, *rules]))
    for config in (docs / SITE_CONFIG, docs / PARSER_CONFIG):
        config.write_text(f"# Run {run}\n{config.read_text()}")
    unused = ", ".join(name for name in sites if name not in known)
    project.notes.append(f"Inventories of conf.py that no page links into, left out: {unused}.")
    project.notes.extend(
        f"Left out by rinx init: {finding['message']}".replace(f"{docs}/", "")
        for finding in migration.findings
        if finding["kind"] not in {CONFIGURATION, INVENTORY, OUTSIDE}
        and IMAGE_BY_INCLUDE not in finding["message"]
    )
    return refused_settings(migration)


def inventory_rule(name: str, base_url: str) -> str:
    """The rule for the inventory `name`, a copy in INVENTORIES of that of `base_url`."""
    return (
        "rinx_inventory(\n"
        f'    name = "{name}",\n'
        f'    src = "//{INVENTORY_PACKAGE}:{name}.inv",\n'
        f"    base_url = {json.dumps(base_url.rstrip('/') + '/')},\n"
        ")\n"
    )


# ── mystmd: a project with a myst.yml ─────────────────────────────────────────

# What of MyST-Parser's syntax mystmd reads without being asked for it.
MYSTMD_SETTINGS: dict[str, bool | int | list[str]] = {
    "enable_extensions": [
        "amsmath",
        "attrs_inline",
        "colon_fence",
        "deflist",
        "dollarmath",
        "smartquotes",
        "strikethrough",
        "tasklist",
    ],
    "heading_anchors": 6,
    "title_to_header": True,
}


@dataclass
class TocEntry:
    """An entry of the `toc` of a `myst.yml`: a page, a titled group, or both."""

    title: str | None = None
    file: str | None = None
    children: list["TocEntry"] = field(default_factory=list)


def read_toc(text: str) -> list[TocEntry]:
    """The `toc` of a `myst.yml`.

    Python reads no YAML without a package, and this list needs next to none:
    `file:`, `title:` and `children:` by their indentation. A line of any
    other kind is an error, so that no page can get lost.
    """
    root = TocEntry()
    # The entries that are open, each with the column of its `-`.
    open_entries = [(-1, root)]
    lines = iter(text.splitlines())
    toc = next((line for line in lines if line.strip() == "toc:"), "")
    for line in lines:
        written = line.split(" #")[0].strip()
        if not written or written.startswith("#"):
            continue
        indent = len(line) - len(line.lstrip())
        if indent <= len(toc) - len(toc.lstrip()):
            break
        key, _, value = written.removeprefix("- ").partition(":")
        if key not in {"file", "title", "children"}:
            message = f"read_toc cannot read this line of the toc: {line!r}"
            raise ValueError(message)
        while indent <= open_entries[-1][0]:
            open_entries.pop()
        if written.startswith("- "):
            entry = TocEntry()
            open_entries[-1][1].children.append(entry)
            open_entries.append((indent, entry))
        if key != "children":
            setattr(open_entries[-1][1], key, value.strip())
    return root.children


def write_toctrees(docs: Path, page: str, entries: Iterable[TocEntry]) -> list[str]:
    """Appends the navigation below `page` to it as hidden toctrees, and to the pages in it.

    Gives the pages the navigation has, `page` left out. An entry that is no
    Markdown page has no place in it.
    """
    pages: list[str] = []
    # Pages that follow each other form one toctree; each group is one of its own.
    toctrees: list[tuple[str | None, list[str]]] = []
    for entry in entries:
        if entry.file is None:
            toctrees.append((entry.title, []))
            members = entry.children
        else:
            if not toctrees or toctrees[-1][0] is not None:
                toctrees.append((None, []))
            members = [entry]
        for member in members:
            if member.file is None or not member.file.endswith(".md"):
                continue
            toctrees[-1][1].append(member.file)
            pages.append(member.file)
            pages.extend(write_toctrees(docs, member.file, member.children))
    blocks = [
        "\n".join(
            [
                "```{toctree}",
                ":hidden:",
                *([f":caption: {caption}"] if caption else []),
                "",
                *names,
                "```",
            ]
        )
        for caption, names in toctrees
        if names
    ]
    if blocks:
        with (docs / page).open("a") as out:
            out.write("\n\n" + "\n\n".join(blocks) + "\n")
    return pages


def files_of(entries: Iterable[TocEntry]) -> list[str]:
    """Every file the `entries` name, in their order."""
    files = []
    for entry in entries:
        files.extend([entry.file] if entry.file else [])
        files.extend(files_of(entry.children))
    return files


def write_embeds_as_roles(docs: Path, documents: Iterable[str]) -> str:
    """Writes `![](#label)` and `{figure} #label` as `{embed}`, and gives the note about it.

    All are mystmd's words for showing the content of the label there. The
    first two are images to rinx, and one that no file is declared for is an
    error; the last is a role or directive it does not know, which it reports.
    """
    embed = r"(?<!`)!\[[^\]]*\]\((#[^)\s]+)\)"
    count = rewrite_pages(docs, documents, embed, r"{embed}`\1`")
    # A figure may show such content, too: `{figure} #label`.
    figure = r"^(\s*[`:]{3,}\{)figure(\} #)"
    count += rewrite_pages(docs, documents, figure, r"\1embed\2")
    names = "![](#label) and {figure} #label"
    return f"{count} embeds, {names}, are written as {{embed}}, mystmd's other name."


def empty_videos(docs: Path) -> str:
    """Empties the videos, and gives the note about it: rinx shows one as an image."""
    videos = sorted(docs.rglob("*.mp4"))
    for video in videos:
        video.write_bytes(b"")
    return f"{len(videos)} videos are empty files, as rinx shows them as images."


def mystmd_project(docs: Path) -> Project:
    """Mystmd's documentation, its navigation taken from its `myst.yml`."""
    toc = read_toc((docs / "myst.yml").read_text())
    front = toc[0].file or ""
    documents = [front, *write_toctrees(docs, front, toc[1:])]
    missing = sorted(set(files_of(toc)) - set(documents))
    outside_toc = sorted({page.name for page in docs.glob("*.md")} - set(documents))
    return Project(
        documents=documents,
        notes=[
            rename_directive(docs, documents, "myst", EXAMPLE),
            write_embeds_as_roles(docs, documents),
            make_root_paths_relative(docs, documents),
            empty_videos(docs),
            "The navigation of myst.yml is appended to its pages as hidden toctrees.",
            f"Pages rinx cannot read: {', '.join(missing) or 'none'}.",
            f"Files outside the navigation, so no pages: {', '.join(outside_toc) or 'none'}.",
            "The plugins, references and abbreviations of myst.yml are not read.",
        ],
    )


def write_project(
    corpus: Corpus, project: Project, workspace: Path, _binary: Path, run: str
) -> list[WarningEntry]:
    """Writes the build of `corpus`, mystmd's, into its clone in `workspace`.

    `run`, another text in each run, goes into both configuration files as a
    comment. Every page is parsed with the one and rendered with the other, so
    Bazel does both anew. Otherwise a build "from nothing" would copy the pages
    from the disk cache that CI keeps between runs. Doing without that cache is no
    way out: Bazel would compile rinx again, which it took from there.
    """
    docs = corpus.docs(workspace)
    # Without the front page's name, each page outside the navigation would be
    # taken for another one, and not reported.
    front = f"{corpus.package}/index"
    (docs / SITE_CONFIG).write_text(
        f"# Run {run}\nproject = {json.dumps(corpus.title)}\nroot_doc = {json.dumps(front)}\n"
    )
    # TOML's booleans, numbers, basic strings and lists are JSON's.
    settings = "".join(f"{name} = {json.dumps(it)}\n" for name, it in MYSTMD_SETTINGS.items())
    (docs / PARSER_CONFIG).write_text(f"# Run {run}\n[myst]\n{settings}")
    images = [f"**/*.{suffix}" for suffix in IMAGE_SUFFIXES]
    rules = [
        'load("@rinx//:defs.bzl", "rinx_library", "rinx_site")',
        # Every file a page may read, or offer for download.
        (
            "FILES = glob(\n"
            '    ["**/*"],\n'
            f"    exclude = {json.dumps([*images, 'BUILD.bazel', SITE_CONFIG, PARSER_CONFIG])},\n"
            ")"
        ),
        (
            "rinx_library(\n"
            '    name = "docs",\n'
            f"    srcs = {json.dumps(project.documents, indent=4)},\n"
            "    downloads = FILES,\n"
            f"    images = glob({json.dumps(images)}, allow_empty = True),\n"
            f'    parse_config = "{PARSER_CONFIG}",\n'
            "    parse_data = FILES,\n"
            ")"
        ),
        ('rinx_site(\n    name = "site",\n    config = "rinx.toml",\n    deps = [":docs"],\n)'),
    ]
    (docs / "BUILD.bazel").write_text("\n\n".join(rules) + "\n")
    return []


CORPORA = (
    Corpus(
        key="myst-parser",
        title="MyST-Parser 5.2.1",
        directory="myst_parser",
        repo_url="https://github.com/executablebooks/MyST-Parser.git",
        # Tag v5.2.1, the version rinx takes as its reference.
        revision="5b70dbfbbff3afaae0823621f65e322076e55ec8",
        prepare=myst_parser_project,
        write=migrate_project,
        edited="syntax/tables.md",
        is_other_dialect=False,
    ),
    Corpus(
        key="mystmd",
        title="mystmd (2026-12-08)",
        directory="mystmd",
        repo_url="https://github.com/jupyter-book/mystmd.git",
        revision="171a7ff3aad0f7ae78b635f64b779edf15639c88",
        prepare=mystmd_project,
        write=write_project,
        edited="analytics.md",
        is_other_dialect=True,
    ),
)
