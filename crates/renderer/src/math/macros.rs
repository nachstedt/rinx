//! The commands that rinx adds to those of `math-core`, as macros.

use std::collections::BTreeSet;

/// The logo of TeX.
macro_rules! tex {
    () => {
        r"{\text{T}\kern-.1667em\raisebox{-.5ex}{E}\kern-.125em\text{X}}"
    };
}

/// The logo of LaTeX, which ends in `$tex`.
macro_rules! latex {
    ($tex:expr) => {
        concat!(
            r"{\text{L}\kern-.36em\raisebox{.2em}{\scriptsize A}\kern-.15em",
            $tex,
            "}"
        )
    };
}

/// Commands that `MathJax` and `KaTeX` know and `math-core` does not, with what
/// each stands for.
///
/// The logos are those of `KaTeX`, in upright letters as LaTeX sets them in a text.
/// `\text` takes no `\kern`, so the letters stand in one each.
///
/// `\mbox` and `\hbox` are `\text` that keeps the size of a text in a script. The
/// braces end the `\textstyle` with the box. `\textnormal` and `\textup` are
/// `\text` and `\textrm` by other names.
pub(super) const MACROS: [(&str, &str); 6] = [
    ("LaTeX", latex!(r"\TeX")),
    ("TeX", tex!()),
    ("mbox", r"{\textstyle\text{#1}}"),
    ("hbox", r"{\textstyle\text{#1}}"),
    ("textnormal", r"\text{#1}"),
    ("textup", r"\textrm{#1}"),
];

/// [`MACROS`] without those `left_out`, which a formula defines itself: the
/// macros that `math-core` is given for it, and that its nesting is checked with.
///
/// `math-core` refuses a `\newcommand` for a macro that it was given, and a
/// macro that uses one that it was not given.
pub(super) fn without(left_out: &BTreeSet<&str>) -> Vec<(&'static str, &'static str)> {
    let kept = MACROS
        .into_iter()
        .filter(|(name, _)| !left_out.contains(name));
    kept.map(|(name, latex)| match name {
        // The logo of LaTeX keeps that of TeX.
        "LaTeX" if left_out.contains("TeX") => (name, latex!(tex!())),
        _ => (name, latex),
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_without_nothing_gives_all_macros_as_they_are() {
        // Given
        let left_out = BTreeSet::new();

        // When
        let macros = without(&left_out);

        // Then
        assert_eq!(macros, MACROS);
    }

    #[test]
    fn test_without_leaves_no_use_of_a_macro_it_leaves_out() {
        // Given
        let left_out = BTreeSet::from(["TeX", "mbox"]);

        // When
        let macros = without(&left_out);

        // Then
        assert_eq!(macros.len(), MACROS.len() - 2);
        assert!(macros.iter().all(|(_, latex)| !latex.contains(r"\TeX")));
    }
}
