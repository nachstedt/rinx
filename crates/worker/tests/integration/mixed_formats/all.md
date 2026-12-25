(lab)=

# Title

```{testsetup}

import math
```

A block:

```{eval-rst}
>>> 1 + 1
2
```

```{doctest} grp
:options: +ELLIPSIS

>>> print("x...")
x...
```

```{testcode}
print(3)
```

```{testoutput}
3
```

````{note}

```{testcode} other
print("in a note")
```
````

```{testcleanup} *
pass
```

```{image} p.svg
:loading: embed
:alt: A p
```

```{figure} p.svg
:name: fig

Cap
```

```{uml}
Alice -> Bob: hi
```

````{req} The press stops
:id: R1

Text of it.

```{uml}
A -> B
```
````

```{req} Second
:id: R2
:links: R1

Text.
```

```{include} part.md
:parser: myst
```

```{include} part.rst
:parser: rst
```

Behind them.

```{entity-flow}
```

```{entity-table}
:columns: id, title
```

```{needimport} needs.json
```

```{csv-table} T
:file: d.csv
```

```{literalinclude} c.py
:language: python
```

{download}`the file <d.csv>` and {ref}`lab`, {req}`R1`

{{ greeting }}, {% if greeting %}reader{% endif %}

````{py:function} f(x)
Doc.

```{eval-rst}
>>> f(1)
1
```
````
