"""
A repository that knows the name of the main module.

A library of another module may name a file of the one that builds the site,
`maindocs:/guide`, and its `.ast` has to say which module that is. In a package
Bazel tells only the name of its own module, and a module extension learns only
of the modules that use it, so this reads the main MODULE.bazel.
"""

def _code_of(text):
    """`text` without its docstrings and comments."""
    code = text.replace("\r", "").replace("\t", " ")
    for quotes in ['"""', "'''"]:
        # What is between two of them is every other part.
        code = "".join(code.split(quotes)[::2])

    # No name of a module has a `#`.
    return "\n".join([line.partition("#")[0] for line in code.split("\n")])

def module_name_in(text):
    """The name that a MODULE.bazel gives its module.

    Args:
      text: the file's text.

    Returns:
      The name, or "" where the file states none.
    """
    call = None
    for part in ("\n" + _code_of(text)).split("\nmodule")[1:]:
        # Not `module_name = ...`
        if call == None and part.strip().startswith("("):
            call = part.strip().removeprefix("(")
    for argument in (call or "").partition(")")[0].split(","):
        key, _, value = argument.partition("=")
        if key.strip() == "name":
            return value.strip().strip("\"'")
    return ""

def _main_module_impl(rctx):
    module_file = rctx.workspace_root.get_child("MODULE.bazel")
    name = module_name_in(rctx.read(module_file)) if module_file.exists else ""
    rctx.file("BUILD.bazel", "")
    rctx.file("main_module.bzl", "MAIN_MODULE = %s\n" % repr(name))

main_module = repository_rule(
    implementation = _main_module_impl,
    doc = "Writes `main_module.bzl`, whose `MAIN_MODULE` is the name of the main module, or \"\".",
)
