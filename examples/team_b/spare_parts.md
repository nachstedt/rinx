---
title: How many spare parts we keep
# Formulas between dollar signs, for this page only.
myst:
  title_to_header: true
  enable_extensions: [amsmath, dollarmath]
  dmath_allow_digits: false   # No $ next to a digit, and
  dmath_allow_space: false    # none next to a space: $5 and $10 are money.
  dmath_double_inline: true   # Two dollar signs work within a sentence.
---

A part costs between $5 and $10, and half of all parts last for a time $T$.
Of $n$ parts, as many as this are left after a time $t$:

$$
n(t) = n \cdot 2^{-t / T}
$$ (parts-left)

That is $$\frac{n}{2}$$ of them for $t = T$.

With {eq}`parts-left`, we know how many break in a month $m$. A name behind the
formula gives it a number, and the number leads back to it, as in [](#parts-left)
or in [the formula above](#parts-left). Lines are set below each other at their
`&`, and need no dollar signs:

\begin{align}
b &= n(0) - n(m) \\
  &= n \cdot (1 - 2^{-m / T})
\end{align}

That has a number too, but no name. With a star it has neither:

\begin{gather*}
T = 24 \, m \\
n = 100
\end{gather*}

> The directive does the same, and has options:
>
> ```{math}
> :label: parts-to-buy
> :class: result
>
> b = 100 \cdot (1 - 2^{-1 / 24}) \approx 3
> ```

So {eq}`parts-to-buy` says to buy three parts a month, for \$30 at most.
