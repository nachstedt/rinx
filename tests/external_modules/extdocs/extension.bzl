"""A module extension whose repository has documents."""

def _generated_docs_impl(repository_ctx):
    repository_ctx.file("index.rst", "Generated\n=========\n")
    repository_ctx.file("BUILD.bazel", """\
load("@rinx//:defs.bzl", "rinx_library")

rinx_library(
    name = "docs",
    srcs = ["index.rst"],
    visibility = ["//visibility:public"],
)
""")

_generated_docs = repository_rule(implementation = _generated_docs_impl)

def _generated_impl(_module_ctx):
    _generated_docs(name = "generated_docs")

generated = module_extension(implementation = _generated_impl)
