"""
The project path of a file: the one name every phase knows it by.

A document names a file by its path in the document's own repository. For a
site, and for what the parser writes, the files of several repositories need
names in one tree, so those of another module lie below `_external/<module>/`
there (ADR-057). Everything that names a file asks this module, and the worker
finds the repository's root again from the name alone
(`crates/ast/src/path_normalization.rs`).
"""

# The directory at a site's root that holds the pages of other modules.
_EXTERNAL = "_external"

def own_module_name():
    """The name of the module whose own repository the package is in, or "".

    To be called while loading a package, where alone Bazel tells. In a
    repository that a module extension creates, `native.module_name()` is the
    module that has the extension. The repository of a module itself is called
    `<module>+` or `<module>+<version>`, and only a generated one has more.

    Returns:
      The module's name; "" for a repository that is none, and for a main
      repository whose `module()` states no name.
    """
    module = native.module_name() or ""
    repository = native.repo_name()
    if not repository or repository == module:
        return module
    prefix = module + "+"
    is_own = module and repository.startswith(prefix) and "+" not in repository.removeprefix(prefix)
    return module if is_own else ""

def project_of(label, module):
    """The project a library belongs to: its repository and module.

    Args:
      label: the library's label.
      module: its `own_module_name()`.

    Returns:
      A struct of the canonical name of the `repository`, "" for the main one,
      and the `module`.
    """
    if label.repo_name and not module:
        fail(("%s: the repository '%s' is no module of its own, and the pages of another " +
              "repository are published below the name of its module. Depend on the project with " +
              "`bazel_dep`, which with an `archive_override` or `git_override` also works for one " +
              "in no registry. Its MODULE.bazel has to state `module(name = ...)`.") %
             (label, label.repo_name))
    return struct(repository = label.repo_name, module = module)

def path_in_project(label, project, file):
    """The path by which the documents of `project` name `file`.

    That is its path in their repository. A file of another repository, which
    may be no module, has the path Bazel gives it in the sandbox.

    Args:
      label: the library declaring the file, for the error.
      project: the library's `project_of`.
      file: the File.

    Returns:
      The path from the root of the project's repository.
    """
    repository, path = "", file.short_path
    if path.startswith("../"):
        repository, _, path = path.removeprefix("../").partition("/")
    if repository != project.repository:
        return "external/%s/%s" % (repository or "_main", path)
    if path.startswith(_EXTERNAL + "/"):
        fail(("%s: '%s' is in the top-level directory '%s', where a site has the pages of other " +
              "modules. Rename the directory.") % (label, path, _EXTERNAL))
    return path

def project_root(project):
    """Where the files of `project` are, for what does not know the site.

    An action of a library is shared by every site that has the library, so
    only the main repository has its files at the root here.

    Args:
      project: a `project_of`.

    Returns:
      "" or a path ending in `/`, to put before a `path_in_project`.
    """
    return _root_of_module(project) if project.repository else ""

def project_root_in_site(site, project):
    """Where the files of `project` are in `site`, whose own are at the root.

    Args:
      site: the site's label.
      project: a `project_of`.

    Returns:
      As `project_root`.
    """
    if project.repository == site.repo_name:
        return ""
    if not project.module:
        fail(("%s has a library of the main repository, whose MODULE.bazel states no name to " +
              "publish its pages below. Add `module(name = ...)` there.") % site)
    return _root_of_module(project)

def _root_of_module(project):
    return "%s/%s/" % (_EXTERNAL, project.module)

def shown_path_args(ctx, roots):
    """The arguments telling the worker by what path messages show a file.

    That is Bazel's, which can be opened. A page is never called so, as the name
    of a repository there is not stable.

    Args:
      ctx: the rule's context.
      roots: a list of pairs: where the files of a project are for the worker,
        as `project_root` or `project_root_in_site` say, and the project.

    Returns:
      An Args object, empty where every file is at its project path.
    """
    args = ctx.actions.args()
    for root, project in roots:
        directory = "external/%s/" % project.repository if project.repository else ""
        if directory != root:
            args.add("--repository")
            args.add(root)
            args.add(directory)
    return args

def refuse_two_versions(site, projects):
    """Fails where two of `projects` are versions of one module.

    Their pages would have the same addresses.

    Args:
      site: the site's label.
      projects: the `project_of` of each library.
    """
    repositories = {}
    for project in projects:
        if not project.module:
            continue
        other = repositories.setdefault(project.module, project.repository)
        if other != project.repository:
            fail(("%s has libraries of two versions of the module '%s', '@@%s' and '@@%s', whose " +
                  "pages would have the same addresses. Have all of them use one version: a " +
                  "`multiple_version_override` in the main MODULE.bazel is what allows two.") %
                 (site, project.module, other, project.repository))

def relocated_files(root, files):
    """Where each file lies that is not at its project path.

    A source file of the main repository is at its project path in the sandbox;
    one a rule generated is below `bazel-out/`, and one of another module below
    `external/`.

    Args:
      root: the `project_root` of the library declaring the files.
      files: a list of structs of a `file` and its `path` in the project.

    Returns:
      A dictionary of each File by its project path.
    """
    return {
        root + declared.path: declared.file
        for declared in files
        if declared.file.path != root + declared.path
    }

def relocated_args(ctx, flag, relocated):
    """The arguments telling the worker of `relocated_files`.

    Args:
      ctx: the rule's context.
      flag: the flag to repeat for each file.
      relocated: the result of `relocated_files`.

    Returns:
      An Args object, to be shared by the actions of a library.
    """
    args = ctx.actions.args()
    for path, file in relocated.items():
        args.add(flag)
        args.add(path)
        # As a string, which a directory may be added as, too.
        args.add(file.path)
    return args
