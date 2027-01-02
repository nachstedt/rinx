---
title: Our metrics
---

# Our metrics

A *metric* is a number with a name, a reason and an owner. Each is declared once, on this
page, and can be linked to from anywhere:

```{metric} Active people
:id: metric-people
:unit: people a day
:state: counted

Tells how many would notice if everything stopped.
```

```{metric} Slow logins
:id: metric-slow
:unit: percent
:state: counted
:watches: check-mail

A login sends a mail, so a slow one is often a slow mail server.
```

```{metric} Coffee
:id: metric-coffee
:unit: cups a day
:state: wanted

Everybody asks for it, and nobody wants to count.
```

{metric}`metric-slow` watches a check of Team B: {check}`check-mail`. That page knows about
it without a word from its authors. A link works as well, and shows the title:
[](#metric-coffee).

## All of them

```{entity-table}
:filter: type == "metric"
:columns: title, unit, state, watches
:sort: title
:name: all-metrics
```

```{entity-pie} How far we are
:labels: Counted, Wanted
:colors: "#4c8bb8, #dd852c"
:legend:

type == "metric" and state == "counted"
type == "metric" and state == "wanted"
```

## Ask for a metric

:::::{dropdown} What to write
:open:

1. What you want to know, in one sentence.
2. What you will do differently once you know it.

   ::::{tip}
   Without an answer to the second question, you do not need the {index}`metric`.
   ::::
3. Which check of [Team B](#team_b:overview) it belongs to, if any.
:::::
