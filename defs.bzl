"""
Public API for the rinx Bazel rules.

Load this file to access rinx_library, rinx_site and
rinx_inventory.

Example:
    load("@rinx//:defs.bzl", "rinx_library", "rinx_site")
"""

load("//rules:doctest.bzl", _rinx_doctest_tests = "rinx_doctest_tests")
load("//rules:inventory.bzl", _rinx_inventory = "rinx_inventory")
load("//rules:library.bzl", _rinx_library = "rinx_library")
load("//rules:project_path.bzl", "own_module_name")
load("//rules:site.bzl", _rinx_site = "rinx_site")

rinx_site = _rinx_site
rinx_doctest_tests = _rinx_doctest_tests
rinx_inventory = _rinx_inventory

def rinx_library(name, **kwargs):
    """Parses a set of reStructuredText and MyST Markdown files.

    A macro around the rule of this name in `rules/library.bzl`, which documents
    the attributes: a rule cannot ask for the name of its module, below which
    the pages are published in a site of another one and which is the namespace of
    its names unless `namespace` is set (ADR-057).

    Args:
      name: the name of the target.
      **kwargs: the attributes of the rule, and those every rule has.
    """
    _rinx_library(
        name = name,
        module_name = own_module_name(),
        **kwargs
    )
