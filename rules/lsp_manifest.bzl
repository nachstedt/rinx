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

def lsp_path(declared):
    """The path of a file, until a site tells where its repository is there.

    Args:
      declared: a struct as `declare_file` returns it.

    Returns:
      A dictionary of its `project` and `path`.
    """
    return {"path": declared.path, "project": declared.project}

def lsp_document(declared):
    """A file whose text names others, with the path these names start from.

    Args:
      declared: a struct as `declare_file` returns it.

    Returns:
      As `lsp_file`, with its `lsp_path`.
    """
    return lsp_file(declared.file) | lsp_path(declared)

def lsp_relocated_files(files):
    """Where the files are that the server cannot find from their path alone.

    A generated file exists only under the execution root, and one of another
    repository only below `external/` there.

    Args:
      files: structs as `lsp_document` takes them.

    Returns:
      A list of `lsp_document`s.
    """
    return [
        lsp_document(declared)
        for declared in files
        if not declared.file.is_source or declared.file.short_path.startswith("../")
    ]

def _place(document):
    """What `lsp_file` says of a decoded `lsp_document`."""
    return {name: value for name, value in document.items() if name not in ["path", "project"]}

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

    def path_of(declared):
        return root_of(struct(**declared["project"])) + declared["path"]

    def located(document):
        return _place(document) | {"path": path_of(document)}

    described = {}
    for library in libraries:
        described[library["label"]] = library | {
            "srcs": [located(src) for src in library["srcs"]],
            "parse_data": [path_of(data) for data in library["parse_data"]],
            "images": [path_of(image) for image in library["images"]],
            "downloads": [path_of(download) for download in library["downloads"]],
            "relocated": {path_of(file): _place(file) for file in library["relocated"]},
            "entity_schema": located(library["entity_schema"]) if library["entity_schema"] else None,
        }
    for library in described.values():
        owners = [library] + [described[dep] for dep in library["deps"]]
        library["allowed_docs"] = sorted({src["path"]: True for owner in owners for src in owner["srcs"]})
    return [described[label] for label in sorted(described)]
