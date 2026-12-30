"""A Sphinx project in MyST Markdown that `tests/test_init_from_sphinx.sh` migrates.

Its pages name a file in each way Markdown has for it, and its settings are
some that `rinx init --from-sphinx` carries over, one that rinx refuses, and a
title and a `setup()` that rinx does not have.
"""

project = "Markdown Fixture"
extensions = ["myst_parser", "sphinx.ext.intersphinx", "sphinx.ext.mathjax"]
exclude_patterns = ["_build", "README.md", "parts"]
intersphinx_mapping = {"python": ("https://docs.python.org/3", None)}
myst_enable_extensions = ["deflist", "substitution"]
myst_heading_anchors = 2
myst_substitutions = {"product": "the *Acme* press"}
myst_footnote_transition = False
html_title = "Markdown for Sphinx"


def setup(app: object) -> None:
    """Where Sphinx lets a project add to its site, which rinx never calls."""
