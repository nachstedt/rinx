.. _math:

Math
====

Write formulas in LaTeX, in a sentence with ``:math:`` or on a line of their own
with ``.. math::``.

.. rst-example::

   An apple of radius :math:`r` has this volume:

   .. math::

      V = \frac{4}{3} \pi r^3

The build turns them into `MathML <https://www.w3.org/TR/mathml-core/>`__, which
browsers show without a script. LaTeX that it cannot read is a warning.

Options
-------

.. list-table::
   :header-rows: 1
   :widths: 25 75

   * - Option
     - Effect
   * - ``:label:``, ``:name:``
     - Numbers the equation, and lets you refer to it.
   * - ``:nowrap:``, ``:no-wrap:``
     - You write the environment around the equation yourself.
   * - ``:class:``
     - CSS classes for the equation.

Numbered equations
------------------

``:eq:`` links to an equation by its number, also from other pages. The numbers
start anew on each page:

.. rst-example::

   .. math::
      :label: baskets

      b = t \cdot \sum_{k=1}^{n} a_k

   With more trees :math:`t`, :eq:`baskets` gives more baskets.

Several lines
-------------

``\\`` starts a new line, and ``&`` marks what stands below each other. A blank
line starts another equation, aligned with the first:

.. rst-example::

   .. math::

      (a + p)^2 &= (a + p)(a + p) \\
                &= a^2 + 2ap + p^2

   .. math::

      c = 6b

      g = 4c

A short equation fits behind the directive:

.. rst-example::

   .. math:: 6 \cdot 12 = 72

Cases, matrices and other environments
--------------------------------------

.. rst-example::

   .. math::

      \operatorname{taste}(m) = \begin{cases}
        \text{sour}  & m < 10 \\
        \text{sweet} & m \geq 10
      \end{cases}

   .. math::

      \begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}

An equation with several lines gets the environment ``aligned`` around it.
``:nowrap:`` leaves that out, so that you can write another:

.. rst-example::

   .. math::
      :nowrap:

      \begin{align}
      x + y &= 10 \\
      x - y &= 2
      \end{align}

Without a ``:label:``, ``align`` numbers its lines itself, starting at 1 in each
directive. With one, the equation has a single number, the one ``:eq:`` shows.

Differences from Sphinx
-----------------------

- No script is loaded, neither MathJax nor another one. For brackets that grow
  with their content, the reader's computer needs a font for math.
- Several lines are wrapped in ``aligned``, not in ``split``. They look the
  same.
- An equation with ``:label:`` and ``:nowrap:`` shows its number. In Sphinx only
  ``:eq:`` does.
- ``math_number_all`` and ``math_numfig`` are not supported.
- ``:math:numref:`` is not supported. ``:eq:`` does the same.
- Two labels that differ only in punctuation, such as ``a_b`` and ``a b``, get
  different anchors.
