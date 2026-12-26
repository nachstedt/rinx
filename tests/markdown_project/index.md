---
myst:
  enable_extensions: [html_image]
---

# Markdown Fixture

```{toctree}
guide
api
```

Read [the notes](notes.txt), [the data](path:data/a.csv)
and [the setup](guide.md#setup).

![Logo](_static/logo.svg) and <img src="_static/other.svg" alt="Other">

```{include} parts/part.md
```

```{literalinclude} code.py
```

```{csv-table} Numbers
:file: data/a.csv
```
