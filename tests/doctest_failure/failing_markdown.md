# Deliberately failing doctests in Markdown

As `failing.rst`: the expected output is wrong on purpose.

```{doctest}
>>> print("actual value")
another completely different value
```
