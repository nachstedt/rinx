"""Counts what is in the log of the logins."""

from collections.abc import Iterable
from dataclasses import dataclass


@dataclass(frozen=True)
class Login:
    """One line of the log."""

    day: str
    name: str
    seconds: float


def read(lines: Iterable[str]) -> list[Login]:
    """The logins in the lines of a log, without the line of headings."""
    rows = (line.strip().split(",") for line in list(lines)[1:])
    return [Login(day, name, float(seconds)) for day, name, seconds in rows]


def people(logins: Iterable[Login], day: str) -> int:
    """How many people logged in on a day, however often each did."""
    return len({login.name for login in logins if login.day == day})


def slow(logins: Iterable[Login], limit: float = 1.0) -> float:
    """The share of the logins that took longer than the limit."""
    seconds = [login.seconds for login in logins]
    return sum(value > limit for value in seconds) / len(seconds)
