---
title: What we count
description: The numbers that Team C collects.
# This page needs a value that the others do not.
myst:
  substitutions:
    kept: 7
    report: "[weekly report](report.md)"
---

# What we count

Every login leaves a line in a log. We read the log once a night, and what we find goes
into the {{ report }}. The figure shows a usual week:

```{figure} images/week.svg
:alt: Between 49 and 64 people a day, most of them on Thursday
:name: usual-week
:width: 400px
:align: center

People who logged in, *by day*

The maintenance of {doc}`Team B </examples/team_b/maintenance>` is on a Monday, which
is why the week starts low.
```

As {numref}`usual-week` shows, Friday is a good day to break things.
Saturday, in {numref}`usual-weekend`, is a better one.

```{figure-md} usual-weekend
:width: 220px
:class: quiet

<img src="images/week.svg" alt="Few people on Saturday and Sunday" width="200px">

The **same** picture for those who only look at its end
```

## The numbers

```{list-table} What we count, and from what
:name: what-we-count
:header-rows: 1
:widths: 25 45 30

* - Number
  - Meaning
  - Source
* - {term}`Active people <active person>`
  - Who logged in at least once on a day
  - The [log](#the-log)
* - {term}`Slow logins <slow login>`
  - The share of logins that took more than a second
  - The [log](#the-log)
* - Load
  - How busy a machine is
  - The [checks of Team B](../team_b/checks/index.md#the-load)
```

:::{admonition} One person, many logins
:class: tip dropdown

Someone who logs in five times is one active person. {c:func}`team_a:login` writes five lines
all the same, so do not count the lines of the log.
:::

(the-log)=
## The log

A line has the day, the name and the time that the login took:

:::{csv-table} The first days of March
:file: data/logins.csv
:header-rows: 1
:name: first-days
:::

Take {download}`the file <data/logins.csv>` home if you want to try something with it.
Its lines are kept for {{ kept }} days.

:::{warning}
A log may be cut off in the middle of a line. {py:func}`tally.read` fails then, and the
report has *no* number for that day rather than a wrong one.
:::

## What we do not count

```{include} snippets/privacy.rst
:parser: rst
```

```{seealso}
{ref}`team_a:before-you-call`, if a login fails instead of being slow.
```
