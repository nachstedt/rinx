//! The commands that rinx adds to those of `math-core`, as macros.

/// Commands that `MathJax` and `KaTeX` know and `math-core` does not, with what
/// each stands for.
///
/// The logos are those of `KaTeX`, in upright letters as LaTeX sets them in a text.
/// `\text` takes no `\kern`, so the letters stand in one each.
pub(super) const MACROS: [(&str, &str); 2] = [
    (
        "LaTeX",
        r"{\text{L}\kern-.36em\raisebox{.2em}{\scriptsize A}\kern-.15em\TeX}",
    ),
    (
        "TeX",
        r"{\text{T}\kern-.1667em\raisebox{-.5ex}{E}\kern-.125em\text{X}}",
    ),
];
