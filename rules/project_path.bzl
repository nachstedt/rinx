"""
The project path of a file: the one name every phase knows it by.

A document names a file by its path in the document's own repository. For a
site, and for what the parser writes, the files of several repositories need
names in one tree, so those of another module lie below `_external/<module>/`
there (ADR-057). Everything that names a file asks this module, and the worker
finds the repository's root again from the name alone
(`crates/ast/src/path_normalization.rs`).
"""

load("@rinx_main_module//:main_module.bzl", "MAIN_MODULE")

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

def _module_of_repository(repository):
    """The module whose own repository `repository` is, or "".

    The name is read from the canonical one, as a file's label tells nothing
    else of it: `<module>+` or `<module>+<version>`, and a repository that is no
    module, as one that an extension creates, has more.
    """
    if not repository:
        return MAIN_MODULE
    module, plus, version = repository.partition("+")
    return module if plus and "+" not in version else ""

def declare_file(label, project, file):
    """A file that a library declares, by the name its documents have for it.

    That is its path in its own repository, `/guide` or `extdocs:/guide`. A file
    of a repository that is no module has no such name. It gets the path Bazel
    has for it in the sandbox, as if the library's repository had it.

    Args:
      label: the library declaring the file, for the error.
      project: the library's `project_of`.
      file: the File.

    Returns:
      A struct of the `file`, the `project` it belongs to and its `path` from
      the root of that project's repository.
    """
    repository, path = "", file.short_path
    if path.startswith("../"):
        repository, _, path = path.removeprefix("../").partition("/")
    if repository != project.repository:
        module = _module_of_repository(repository)
        if not module:
            path = "external/%s/%s" % (repository or "_main", path)
            return struct(file = file, project = project, path = path)
        project = struct(repository = repository, module = module)
    if path.startswith(_EXTERNAL + "/"):
        fail(("%s: '%s' is in the top-level directory '%s', where a site has the pages of other " +
              "modules. Rename the directory.") % (label, path, _EXTERNAL))
    return struct(file = file, project = project, path = path)

def project_root(project):
    """Where the files of `project` are, for what does not know the site.

    An action of a library is shared by every site that has the library, so
    only the main repository has its files at the root here.

    Args:
      project: a `project_of`.

    Returns:
      "" or a path ending in `/`, to put before the `path` of a `declare_file`.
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
        fail(("%s has files of the main repository, whose MODULE.bazel states no name to " +
              "publish them below. Add `module(name = ...)` there.") % site)
    return _root_of_module(project)

def parsed_path(declared):
    """The path of a file for the parser: `project_root` and its `path`.

    Args:
      declared: a struct as `declare_file` returns it.

    Returns:
      The path.
    """
    return project_root(declared.project) + declared.path

def site_module_args(module):
    """The arguments telling the worker whose files are at the root.

    Args:
      module: the name of that module, "" where it has none.

    Returns:
      A list of strings.
    """
    return ["--site-module", module] if module else []

def main_module_args(project):
    """The `site_module_args` of a library, which every site shares.

    Bazel tells a library of the main repository the name itself.

    Args:
      project: the library's `project_of`.

    Returns:
      A list of strings.
    """
    return site_module_args(MAIN_MODULE if project.repository else project.module)

def module_of_site(site):
    """The module whose files are at the root of `site`.

    Args:
      site: the site's label.

    Returns:
      Its name, or "" where the repository is no module.
    """
    return _module_of_repository(site.repo_name)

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
      projects: the project of each library and of each file it declares.
    """
    repositories = {}
    for project in projects:
        if not project.module:
            continue
        other = repositories.setdefault(project.module, project.repository)
        if other != project.repository:
            fail(("%s has files of two versions of the module '%s', '@@%s' and '@@%s', which " +
                  "would have the same addresses. Have all of them use one version: a " +
                  "`multiple_version_override` in the main MODULE.bazel is what allows two.") %
                 (site, project.module, other, project.repository))

def relocated_files(files):
    """Where each file lies that is not at its project path.

    A source file of the main repository is at its project path in the sandbox;
    one a rule generated is below `bazel-out/`, and one of another module below
    `external/`.

    Args:
      files: a list of structs as `declare_file` returns them.

    Returns:
      A dictionary of each File by its project path.
    """
    return {
        parsed_path(declared): declared.file
        for declared in files
        if declared.file.path != parsed_path(declared)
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
