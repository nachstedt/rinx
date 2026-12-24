"""
pagefind_tool rule and the action running it.

A site's full-text search index is built by Pagefind, a prebuilt binary run as
a separate program (ADR 053). `pagefind_tool` wraps the binary in
`rules/pagefind/index_pages.sh.tpl`, which hands it the pages in a fixed order
in a clean directory, and `run_pagefind` declares the action.
"""

load(":runfiles.bzl", "runfiles_path")

# A platform without a binary fails when the tool runs, not while analyzing, so
# everything but the sites with a search can still be built there.
_UNSUPPORTED = """#!/usr/bin/env bash
echo "error: rinx cannot build a search index on this platform:" \\
  "Pagefind is available for Linux and macOS, on x86_64 and aarch64." \\
  "Set \\`search = False\\` on the rinx_site to build it without search." >&2
exit 1
"""

def _pagefind_tool_impl(ctx):
    executable = ctx.actions.declare_file(ctx.label.name)
    if ctx.file.binary:
        ctx.actions.expand_template(
            template = ctx.file._launcher,
            output = executable,
            substitutions = {
                "{answer_timeout}": str(ctx.attr.answer_timeout),
                "{licenses}": runfiles_path(ctx.workspace_name, ctx.file._licenses.short_path),
                "{pagefind}": runfiles_path(ctx.workspace_name, ctx.file.binary.short_path),
            },
            is_executable = True,
        )
    else:
        ctx.actions.write(executable, _UNSUPPORTED, is_executable = True)
    return [DefaultInfo(
        executable = executable,
        runfiles = ctx.runfiles(files = ctx.files.binary + [ctx.file._licenses]),
    )]

pagefind_tool = rule(
    implementation = _pagefind_tool_impl,
    doc = "Indexes rendered pages with a Pagefind binary; `run_pagefind` calls it.",
    executable = True,
    attrs = {
        "answer_timeout": attr.int(
            default = 600,
            doc = "Seconds to wait for each of Pagefind's answers. Only a test needs another value.",
        ),
        "binary": attr.label(
            allow_single_file = True,
            doc = "The Pagefind binary. Without one, the tool only reports that the platform is not supported.",
        ),
        "_launcher": attr.label(
            allow_single_file = True,
            default = "//rules/pagefind:index_pages.sh.tpl",
        ),
        "_licenses": attr.label(
            allow_single_file = True,
            default = "//rules/pagefind:LICENSES.txt",
        ),
    },
)

def _page_line(page):
    return page.search_file.path + "\t" + page.site_path

def run_pagefind(ctx, pagefind, pages, output):
    """Declares the action building a full-text search bundle.

    Args:
      ctx: the rule context.
      pagefind: the `FilesToRunProvider` of a `pagefind_tool`, from an
        attribute with `cfg = "exec"`.
      pages: a list of `struct(search_file, site_path)`: the `File` to index,
        which needs an outer `<html>` element, and the path below the site root
        (`library/json.html`) of the page its results lead to.
      output: the directory (`declare_directory`) to write the bundle to. It
        is valid, and finds nothing, when there is nothing to index.
    """
    output_args = ctx.actions.args()
    output_args.add_all([output], expand_directories = False)

    # A file of its own rather than a parameter file, which Bazel would put
    # beside the bundle: among the pages of the site, and published with them.
    page_args = ctx.actions.args()
    page_args.set_param_file_format("multiline")
    page_args.add_all(pages, map_each = _page_line)
    pages_file = ctx.actions.declare_file(ctx.label.name + ".pagefind_pages")
    ctx.actions.write(pages_file, page_args)

    ctx.actions.run(
        executable = pagefind,
        arguments = [output_args, pages_file.path],
        inputs = [pages_file] + [page.search_file for page in pages],
        outputs = [output],
        mnemonic = "RinxPagefind",
        progress_message = "Indexing the full text of %{label}",
        # For `PATH` only; Pagefind itself runs without any environment.
        use_default_shell_env = True,
    )
