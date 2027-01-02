---
title: The tally module
---

# The tally module

The [report](report.md) is made by a small module in Python and a command of the same
name.

```{py:module} tally
:synopsis: Counts what is in the log of the logins.
```

## Functions

````{py:function} read(lines: Iterable[str]) -> list[Login]

Reads a log.

```{versionchanged} 2.0
The first line has to hold the headings.
```
````

```{py:function} people(logins: Iterable[Login], day: str) -> int

How many {term}`active people <active person>` there were on a day.
```

```{py:function} slow(logins: Iterable[Login], limit: float = 1.0) -> float

The share of the logins that are {term}`slow <slow login>`, see {eq}`share-of-slow`.
```

`````{py:class} Login

One line of the log, as {py:func}`read` returns it.

```{py:attribute} day
:type: str
```

```{py:attribute} name
:type: str

Whoever called {c:func}`team_a:login`.
```

```{py:attribute} seconds
:type: float
```
`````

## Try it

These examples run as a test, so they show what the module really does:

```{testsetup}
from tally import people, read, slow

log = """day,name,seconds
Monday,ada,0.4
Monday,ben,0.7
Monday,ada,0.5
Tuesday,ben,1.9
Tuesday,cleo,0.6
""".splitlines()
```

```{doctest}
>>> logins = read(log)
>>> logins[0]
Login(day='Monday', name='ada', seconds=0.4)
>>> people(logins, "Monday")
2
>>> slow(logins)
0.2
```

A stricter {py:func}`limit <tally.slow>` finds more:

```{testcode}
print(f"{slow(read(log), limit=0.5):.0%}")
```

```{testoutput}
60%
```

## The command

```{program} tally
```

```{option} --day <day>

Counts this day only. Without it, the whole log counts.
```

```{option} -l <seconds>, --limit <seconds>

From how many seconds on a login is slow, one unless you say so. Goes together with
{option}`--day`.
```

What it prints is meant for people. For programs, there is an older interface in C, which
[Team A](#team_a:overview) still uses:

```{eval-rst}
.. c:function:: int tally_people(const char *path)

   Returns the number of people in the log at *path*, or -1.

   .. deprecated:: 2.0
      Use :py:func:`tally.people`.
```

:::{c:macro} TALLY_MAX_PEOPLE
The most that {c:func}`tally_people` can count.
:::
