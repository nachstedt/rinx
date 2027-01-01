"""
Helpers for the language server's manifest (ADR-038 §2).

`rinx_library` and `rinx_site` each describe what they know as data the
server reads, through these two encodings, so both name a label and a file
the same way.
"""

def lsp_label(label):
    """A label as an author writes it: `//pkg:name` in the main repository.

    `str(label)` spells a main-repository label `@@//pkg:name` under bzlmod,
    which is no label anyone typed.
    """
    if not label.workspace_name:
        return "//%s:%s" % (label.package, label.name)
    return str(label)

def lsp_file(file):
    """A file the server reads, by where it is found.

    A source file is named by its path in its repository, which is where an
    author opens it; a generated one by its path under the execution root,
    the only place it exists.
    """
    if file.is_source:
        return {"source": file.short_path}
    return {"generated": file.path}

def lsp_document(declared):
    """A file whose text names others, with the path these names start from.

    Args:
      declared: a struct of the `file` and its `path` in its project.

    Returns:
      As `lsp_file`, with that `path`.
    """
    return lsp_file(declared.file) | {"path": declared.path}

def lsp_relocated_files(files):
    """Where the files are that the server cannot find from their path alone.

    A generated file exists only under the execution root, and one of another
    repository only below `external/` there.

    Args:
      files: structs as `lsp_document` takes them.

    Returns:
      A dictionary of each such file, as `lsp_file` names it, by its path.
    """
    return {
        declared.path: lsp_file(declared.file)
        for declared in files
        if not declared.file.is_source or declared.file.short_path.startswith("../")
    }

def lsp_libraries_in_site(libraries, root_of):
    """The libraries as the manifest of one site describes them.

    Args:
      libraries: what each library wrote of itself, decoded: `RinxInfo.lsp_libraries`.
      root_of: a function from a project to where its files are in the site.

    Returns:
      The same, sorted by label so that the bytes do not depend on the order of
      `deps`, with each path from the site's root, and `allowed_docs`: the
      documents that the toctrees of the library may name.
    """
    described = {}
    for library in libraries:
        root = root_of(struct(**library["project"]))

        def located(document):
            return document | {"path": root + document["path"]} if document else None

        fields = {name: value for name, value in library.items() if name != "project"}
        described[library["label"]] = fields | {
            "srcs": [located(src) for src in library["srcs"]],
            "parse_data": [root + path for path in library["parse_data"]],
            "images": [root + path for path in library["images"]],
            "downloads": [root + path for path in library["downloads"]],
            "relocated": {root + path: file for path, file in library["relocated"].items()},
            "entity_schema": located(library["entity_schema"]),
        }
    for library in described.values():
        owners = [library] + [described[dep] for dep in library["deps"]]
        library["allowed_docs"] = sorted({src["path"]: True for owner in owners for src in owner["srcs"]})
    return [described[label] for label in sorted(described)]
