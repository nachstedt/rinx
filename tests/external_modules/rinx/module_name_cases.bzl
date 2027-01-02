"""Cases of `module_name_in`, checked as the package is loaded."""

load("//rules:main_module.bzl", "module_name_in")

_CASES = {
    "": "",
    "bazel_dep(name = \"other\")": "",
    "module()": "",
    "module(name = \"docs\")": "docs",
    "module(name = 'docs')": "docs",
    "module  (name = \"docs\")": "docs",
    "module\t(\tname = \"docs\")": "docs",
    "module(\r\n    version = \"1\",\r\n    name = \"docs\",\r\n)\r\n": "docs",
    "module(\n    # name = \"old\",\n    name = \"docs\",  # ours\n)": "docs",
    "# module(name = \"old\")\nmodule(name = \"docs\")": "docs",
    "\"\"\"A docstring.\n\nmodule(name = \"wrong\")\n\"\"\"\n\nmodule(name = \"docs\")": "docs",
    "module(version = \"1\")\nbazel_dep(name = \"other\")": "",
    "module(repo_name = \"other\", name = \"docs\")": "docs",
}

def check_module_names():
    """Fails where a case gives another name."""
    for text, name in _CASES.items():
        found = module_name_in(text)
        if found != name:
            fail("module_name_in(%r) is %r, not %r" % (text, found, name))
