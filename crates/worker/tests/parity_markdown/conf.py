"""A project in MyST Markdown, its settings in every form a conf.py has."""

project = "Trees"

extensions = ["myst_parser"]
source_suffix = {".rst": "restructuredtext", ".md": "markdown"}
exclude_patterns = ["README.md", "drafts"]

myst_enable_extensions = {"attrs_inline", "deflist", "substitution"}
myst_heading_anchors = 2
myst_fence_as_directive = {"note"}
myst_url_schemes = {"https": None, "tree": {"url": "https://trees.example/{{path}}"}}
myst_substitutions = {"oak": "a *tall* tree", "years": 300, "nested": ("a", {"b": None})}
myst_sub_delimiters = ("[", "]")
