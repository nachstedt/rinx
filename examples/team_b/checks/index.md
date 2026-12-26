# Checks of the machines

{% include "examples/team_b/checks/_templates/head.md" %}

This page is a template: it is filled in before its Markdown is read. A list of
the names writes both checks below.

{% for machine, what in [("mail", "A mail arrives"), ("build", "A build ends")] %}

```{check} {{ what }}
:id: check-{{ machine }}
:machine: {{ machine }}

We look at `{{ machine }}` every morning.
```

{% endfor %}

A role leads to one of them, such as {check}`check-mail`, and a table shows all:

```{entity-table}
:columns: id, title, machine
```

## The order

```{uml}
:caption: One check after the other

Team -> Mail: test mail
Team -> Build: start a build
```

## The load

```{csv-table} What the numbers say
:file: limits.csv
:header-rows: 1
```

We work out the verdict like this:

```{literalinclude} load.py
:language: python
```

A test runs the next examples, so they cannot be wrong:

```{testsetup}
def verdict(load):
    return "too much" if load > 4 else "fine"
```

```{doctest}
>>> verdict(0.5)
'fine'
```

```{testcode}
print(verdict(7))
```

```{testoutput}
too much
```

```{include} on_call.md
```
