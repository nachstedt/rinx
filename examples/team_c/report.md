---
title: The weekly report
---

# The weekly report

```{index} single: report; weekly
```

The report is written on Monday morning, while nobody looks, and
kept for {{ kept }} days:

```{uml}
:name: report-flow
:caption: From the log to the report
:align: center

start
:Read the log;
if (Is it complete?) then (yes)
  :Count;
else (no)
  :Leave the day out;
endif
:Write the report;
stop
```

(make-the-report)=
## Make it yourself

You need {{ tally }} and [the log](data/logins.csv). One command does the first steps of
{ref}`report-flow`:

```{code-block} console
:caption: The report for one day
:name: report-command
:emphasize-lines: 2

$ cd /srv/logs
$ tally --day Monday logins.csv
people  2
slow    0 %
```

{option}`tally --day` can be left out. To run the command of
{numref}`report-command` every week, tell the scheduler:

:::{code-block} yaml
:caption: `schedule.yaml`
:lineno-start: 12

report:
  every: Monday
  at: "06:00"
  run: tally logins.csv
:::

## How it counts

Names are put into a set, so that each counts once:

```{literalinclude} tally.py
:language: python
:start-at: def people
:end-at: return
:caption: `tally.py`
```

The share of slow logins $s$ is what you expect. For $n$ logins that took $t_1$ to $t_n$
seconds, with a limit of $l$,

```{math}
:label: share-of-slow

s = \frac{|\{ i : t_i > l \}|}{n}
```

A single slow login changes {eq}`share-of-slow` by $1/n$, so do not worry on a quiet day.
Team B has [a formula as well](#team_b:parts-left).

Do you miss something?
: [Ask for a metric.](metrics.md#ask-for-a-metric)

Is a number wrong?
: Compare it with [the examples](tally.md#try-it), then tell us.

```{versionadded} 2.0
The share of slow logins. {ref}`Team A <team_a:overview>` asked for it.
```
