"""A tool that is there already, as an executable target."""

def _prebuilt_tool_impl(ctx):
    executable = ctx.actions.declare_file(ctx.label.name + "_tool")
    ctx.actions.symlink(output = executable, target_file = ctx.file.src, is_executable = True)
    return [DefaultInfo(executable = executable)]

prebuilt_tool = rule(
    implementation = _prebuilt_tool_impl,
    attrs = {"src": attr.label(allow_single_file = True)},
    executable = True,
)
