"""Counts the directives and roles that Markdown pages use, for `benchmark_myst.py`.

What rinx makes of a page does not tell: a role becomes the same node as the
Markdown it has a twin in, and the content of an unknown directive is not read
at all, though it uses more of them. So the source is read, line by line.
"""

import re
from collections import Counter
from collections.abc import Container
from dataclasses import dataclass, field
from enum import Enum, auto

# The directives whose content is no markup.
LITERAL = frozenset(
    {
        "code",
        "code-block",
        "code-cell",
        "csv-table",
        "highlight",
        "literalinclude",
        "math",
        "mermaid",
        "raw",
        "sourcecode",
        "toctree",
    }
)

# A fence, which may stand in a quote or open an item of a list.
FENCE = re.compile(r"^[\s>]*(?:(?:[-*+]|\d+[.)])\s+)*(?P<fence>`{3,}|~{3,}|:{3,})(?P<info>.*)$")
DIRECTIVE = re.compile(r"^\s*\{(?P<name>[^\s{}]+)\}")
# Code, in which nothing is a role, or a role in front of its code.
CODE_OR_ROLE = re.compile(
    r"(?<!`)(?P<ticks>`+)(?!`).*?(?<!`)(?P=ticks)(?!`)|\{(?P<role>[^\s{}`]+)\}(?=`)"
)
RST_DIRECTIVE = re.compile(r"^\s*\.\. (?P<name>[\w:.+-]+)::(?:\s|$)")
RST_ROLE = re.compile(r"(?<![\w`:]):(?P<role>[\w:.+-]+):(?=`)")


class Content(Enum):
    """How what stands between two fences is read."""

    MARKDOWN = auto()
    RST = auto()
    LITERAL = auto()


@dataclass(frozen=True)
class Fence:
    """An open fence."""

    marker: str
    content: Content
    # Whether rinx reads what is in it.
    is_read: bool

    def is_closed_by(self, marker: str, info: str) -> bool:
        """Whether the fence `marker`, with `info` behind it, is the end of this one."""
        return not info.strip() and marker[0] == self.marker[0] and len(marker) >= len(self.marker)


@dataclass
class Uses:
    """How often each construct is used where rinx supports it, and where not."""

    supported: Counter[str] = field(default_factory=Counter)
    unsupported: Counter[str] = field(default_factory=Counter)

    def add(self, name: str, *, is_supported: bool) -> None:
        """Counts one use of `name`."""
        (self.supported if is_supported else self.unsupported)[name] += 1

    def share(self) -> str:
        """How many of the uses are supported, in words."""
        total = self.supported.total() + self.unsupported.total()
        percent = 100 * self.supported.total() / total if total else 100
        return f"{self.supported.total()} of {total} uses ({percent:.0f} %)"


@dataclass
class UseCounter:
    """Counts the uses in the pages given to `read`."""

    # What rinx reported as unknown.
    unsupported_directives: Container[str] = ()
    unsupported_roles: Container[str] = ()
    # Directives that are not to be counted; what they hold is.
    uncounted: Container[str] = ()
    directives: Uses = field(default_factory=Uses)
    roles: Uses = field(default_factory=Uses)

    def read(self, text: str) -> None:
        """Counts the uses in `text`, one page. One inside an unknown directive is unsupported."""
        page = Fence("", Content.MARKDOWN, is_read=True)
        fences = [page]
        for line in text.splitlines():
            around = fences[-1]
            fence = FENCE.match(line)
            if around.content is Content.RST and not (
                fence and around.is_closed_by(fence["fence"], fence["info"])
            ):
                self._read_rst(line, around)
            elif fence is None:
                if around.content is Content.MARKDOWN:
                    self._count_roles(line, around)
            elif around is not page and around.is_closed_by(fence["fence"], fence["info"]):
                fences.pop()
            elif around.content is Content.MARKDOWN:
                fences.append(self._open(fence["fence"], fence["info"], around))

    def _open(self, marker: str, info: str, around: Fence) -> Fence:
        """The fence that `marker` and `info` open; counts the directive it is, if any."""
        directive = DIRECTIVE.match(info)
        if directive is None:
            content = Content.MARKDOWN if marker[0] == ":" else Content.LITERAL
            return Fence(marker, content, around.is_read)
        name = directive["name"]
        is_supported = around.is_read and name not in self.unsupported_directives
        if name not in self.uncounted:
            self.directives.add(name, is_supported=is_supported)
        if name in LITERAL:
            content = Content.LITERAL
        elif name == "eval-rst":
            content = Content.RST
        else:
            content = Content.MARKDOWN
        return Fence(marker, content, is_supported)

    def _count_roles(self, line: str, around: Fence) -> None:
        for found in CODE_OR_ROLE.finditer(line):
            if name := found["role"]:
                is_supported = around.is_read and name not in self.unsupported_roles
                self.roles.add(name, is_supported=is_supported)

    def _read_rst(self, line: str, around: Fence) -> None:
        if directive := RST_DIRECTIVE.match(line):
            name = directive["name"]
            is_supported = around.is_read and name not in self.unsupported_directives
            self.directives.add(name, is_supported=is_supported)
        for found in RST_ROLE.finditer(line):
            is_supported = around.is_read and found["role"] not in self.unsupported_roles
            self.roles.add(found["role"], is_supported=is_supported)
