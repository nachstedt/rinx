"""A search bundle built by an action, the way `rinx_site` builds one."""

load("//rules:pagefind.bzl", "run_pagefind")

def _search_bundle_impl(ctx):
    output = ctx.actions.declare_directory(ctx.label.name)
    run_pagefind(
        ctx,
        pagefind = ctx.attr._pagefind[DefaultInfo].files_to_run,
        pages = [
            struct(search_file = target[DefaultInfo].files.to_list()[0], site_path = site_path)
            for target, site_path in ctx.attr.pages.items()
        ],
        output = output,
    )
    return [DefaultInfo(files = depset([output]))]

search_bundle = rule(
    implementation = _search_bundle_impl,
    attrs = {
        "pages": attr.label_keyed_string_dict(
            allow_files = True,
            doc = "Search files, each with the path of its page below the site root.",
        ),
        "_pagefind": attr.label(
            default = "//rules/pagefind",
            executable = True,
            cfg = "exec",
        ),
    },
)
