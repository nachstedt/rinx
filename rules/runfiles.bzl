"""Where a launcher script finds the files it runs."""

def runfiles_path(workspace_name, short_path):
    """The path of a file below a runfiles directory, given its `short_path`.

    Args:
      workspace_name: the main repository's name, `ctx.workspace_name`.
      short_path: the file's `short_path`, `../<repo>/...` for an external one.

    Returns:
      `<repo>/<path>`, the file's place below `<binary>.runfiles`.
    """
    if short_path.startswith("../"):
        return short_path[len("../"):]
    return workspace_name + "/" + short_path
