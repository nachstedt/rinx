"""
rinx_site rule.

Collects all .ast files from its deps (Phase 2: index) then renders each
one to HTML (Phase 3: render) using the rinx worker binary.
"""

load("//:providers.bzl", "RinxInfo", "RinxInventoryInfo")
load("//rules:lsp_manifest.bzl", "lsp_file", "lsp_label", "lsp_libraries_in_site")
load("//rules:pagefind.bzl", "run_pagefind")
load("//rules:project_path.bzl", "project_root", "project_root_in_site", "refuse_two_versions", "shown_path_args")

def _pagefind_label(search):
    """The default of `_pagefind`: none where it would be downloaded for nothing."""
    return Label("//rules/pagefind") if search else None

def _rename_document(ctx, document, root, root_in_site):
    """Gives a document the name it has in this site, which is not its `.ast`'s.

    A library's `.ast` is the same for every site, so it names a document as a
    site of the main repository does. Only one of another repository, whose own
    pages have no prefix while those of the main one do, renames them.

    Args:
      ctx: the site's context.
      document: a struct as `RinxInfo.documents` has them.
      root: where the document's repository is in the `.ast`.
      root_in_site: where it is in this site.

    Returns:
      The renamed `.ast` and sidecar of embedded images.
    """
    out = ctx.label.name + "_documents/" + root_in_site + document.path
    ast = ctx.actions.declare_file(out + ".ast")
    embeds = ctx.actions.declare_file(out + ".embeds.json")
    args = ctx.actions.args()
    args.add("rename_document")
    args.add("--input", document.ast)
    args.add("--embeds", document.embeds)
    args.add("--output", ast)
    args.add("--embeds-output", embeds)
    args.add("--from-root", root)
    args.add("--to-root", root_in_site)
    ctx.actions.run(
        executable = ctx.executable._worker,
        arguments = [args],
        inputs = [document.ast, document.embeds],
        outputs = [ast, embeds],
        mnemonic = "RinxRenameDocument",
        progress_message = "Placing %s in %s" % (document.ast.short_path, ctx.label),
    )
    return ast, embeds

def _documents_in_site(ctx, root_of):
    """Every document of the site, by where its page is.

    Args:
      ctx: the site's context.
      root_of: a function from a project to where its files are in this site.

    Returns:
      A list of structs: the `path` of the page without its suffix, the `ast`,
      the `embeds` sidecar, whether it may have `diagrams`, and the library
      (`owner`) it is from.
    """
    documents = depset(transitive = [dep[RinxInfo].documents for dep in ctx.attr.deps]).to_list()
    placed = []
    for document in documents:
        root, root_in_site = project_root(document.project), root_of(document.project)
        ast, embeds = document.ast, document.embeds
        if root != root_in_site:
            ast, embeds = _rename_document(ctx, document, root, root_in_site)
        placed.append(struct(
            path = root_in_site + document.path,
            ast = ast,
            embeds = embeds,
            diagrams = document.diagrams,
            owner = document.ast.owner,
        ))
    return placed

def _compile_diagrams(ctx, plantuml, puml_dir, doc_path):
    """Compiles one document's diagram sources to SVG, returning the SVG dir.

    Per document, and taking only that document's sources as input, so a
    diagram that did not change leaves this action's key untouched and no JVM
    starts. Wrapped in a shell to pass an absolute output path ($PWD/...) and
    to handle an opted-in document that happens to draw nothing; passing
    plantuml in `tools` lets Bazel aggregate its Java runfiles.

    `-Playout=elk` lays every diagram out with the Eclipse Layout Kernel
    inside the jar, never a Graphviz `dot` on the host: this action's key does
    not include one, so using it would let the same key yield a diagram on one
    machine and PlantUML's "Cannot find Graphviz" picture on another. Smetana,
    the jar's Graphviz port, was tried first and crashes on cyclic flowcharts
    (see ADR-012 §8).
    """
    svg_dir = ctx.actions.declare_directory(ctx.label.name + "_svgs/" + doc_path)
    command_script = """
set -e
shopt -s nullglob
files=("{puml_dir}/"*.puml)
mkdir -p "$PWD/{svg_dir}"
if [ ${{#files[@]}} -gt 0 ]; then
  "{plantuml}" -tsvg -nometadata -Playout=elk -o "$PWD/{svg_dir}" "${{files[@]}}"
fi
""".format(
        plantuml = plantuml.path,
        svg_dir = svg_dir.path,
        puml_dir = puml_dir.path,
    )
    ctx.actions.run_shell(
        tools = [plantuml],
        command = command_script,
        inputs = [puml_dir],
        outputs = [svg_dir],
        mnemonic = "PlantUMLCompile",
        progress_message = "Generating diagrams for %s" % doc_path,
    )
    return svg_dir

def _copy_to_site_root(ctx, file, name, mnemonic):
    """Copies `file` to the site's root as `name` and returns the copy."""
    copy = ctx.actions.declare_file(ctx.label.name + "_site_out/" + name)
    ctx.actions.run_shell(
        command = "cp \"$1\" \"$2\"",
        arguments = [file.path, copy.path],
        inputs = [file],
        outputs = [copy],
        mnemonic = mnemonic,
        progress_message = "Copying " + name,
    )
    return copy

# Copies (source, destination-relative-to-$OUT) argument pairs into $OUT, the
# tail both bundling actions share.
_COPY_PAIRS = """
while [ "$#" -gt 0 ]; do
  DEST="$OUT/$2"
  mkdir -p "$(dirname "$DEST")"
  cp "$1" "$DEST"
  shift 2
done
"""

# The domain index pages a site may enable through `domain_indices`, spelled
# as Sphinx's `html_domain_indices` spells them. The worker refuses any other
# name too; checking here fails the build while analyzing, naming the target.
_DOMAIN_INDICES = ["py-modindex"]

def _rinx_site_impl(ctx):
    worker = ctx.executable._worker

    # Opt-in, not derived from the documents: Bazel declares every output
    # before any document is read, and a site without Python has no use for a
    # Python Module Index (ADR-032). Only the index action is told; it stores
    # the setting in the project index, which is where every page learns to
    # link it, `:ref:` to resolve it, and objects.inv to list it.
    for name in ctx.attr.domain_indices:
        if name not in _DOMAIN_INDICES:
            fail("%s's `domain_indices` names '%s'; this build writes: %s" % (ctx.label, name, ", ".join(_DOMAIN_INDICES)))
    domain_index_args = []
    for name in ctx.attr.domain_indices:
        domain_index_args.extend(["--domain-index", name])

    # ── Phase 2: index ────────────────────────────────────────────────────────
    # Collect every document transitively from all deps, each under the name it
    # has in this site. From here on, only that name is used.
    projects = depset(transitive = [dep[RinxInfo].projects for dep in ctx.attr.deps]).to_list()
    refuse_two_versions(ctx.label, projects)

    def root_of(project):
        return project_root_in_site(ctx.label, project)

    shown_args = shown_path_args(ctx, [(root_of(project), project) for project in projects])

    documents = _documents_in_site(ctx, root_of)
    ast_list = [document.ast for document in documents]

    # A document owns its page's name. Refused here because Bazel's own
    # message, two actions writing one file, would name neither the document
    # nor the way out.
    if ctx.attr.search:
        # Without the search, a site may have one file from two libraries.
        owners = {}
        for document in documents:
            if document.path in owners:
                fail(("%s: %s and %s both have a document '%s', which would be one page. A `.rst` and " +
                      "a `.md` document of one name are that, too. Rename or remove one of them.") %
                     (ctx.label, owners[document.path], document.owner, document.path))
            owners[document.path] = document.owner
            if document.path == "search":
                fail(("%s: the document 'search' in the workspace's root is written to search.html, " +
                      "where the site's search page goes. Rename the document, or set `search = False` " +
                      "on the rinx_site.") % ctx.label)
            if document.path.startswith("_search/"):
                fail(("%s: the document '%s' is written into _search/, which holds the site's search " +
                      "index. Move the document, or set `search = False` on the rinx_site.") %
                     (ctx.label, document.path))

    template_file = ctx.file.template
    config_file = ctx.file.config

    # The same schema the libraries were parsed against. The index action needs
    # the relations to derive back-links, and each render action needs the
    # labels and the relation vocabulary its presentation reads.
    entity_schema = ctx.file.entity_schema
    schema_inputs = [entity_schema] if entity_schema else []

    # Per-type presentation. The *name* a schema refers to is the file's
    # basename; the path stays on the command line, because a sandboxed build
    # relocates files and a path baked into config would break (ADR-001).
    entity_templates = ctx.files.entity_templates
    css_file = ctx.file.css

    index_out = ctx.actions.declare_file(ctx.label.name + ".project.index")
    index_args = ctx.actions.args()
    index_args.add("index")
    index_args.add("--output", index_out.path)

    # What each phase prints as a warning, for the `warnings` report below.
    # Declared outside _site_out/, which is published, and never an input of
    # anything but the merge: every line number is in them.
    index_warnings = ctx.actions.declare_file(ctx.label.name + ".index_warnings.json")
    index_args.add("--warnings-sidecar", index_warnings.path)
    site_warnings = [index_warnings]

    # The index action reads the config for `root_doc`, which decides where
    # navigation, page order and section numbering start. `--inputs` is
    # variadic, so every other flag has to precede it.
    index_args.add("--config", config_file.path)
    index_args.add_all(domain_index_args)
    if ctx.attr.search:
        index_args.add("--search")
    if entity_schema:
        index_args.add("--entity-schema", entity_schema.path)

    # Other sites' inventories, in declaration order — the order a reference
    # naming no inventory searches them in. A repeated name is refused here,
    # while analyzing, since no document could be blamed for it; the worker
    # refuses it too, for a caller that is not this rule.
    inventories = [dep[RinxInventoryInfo] for dep in ctx.attr.inventories]
    seen_inventory_names = {}
    for inventory in inventories:
        if inventory.name in seen_inventory_names:
            fail("inventory name '%s' is declared twice in %s's `inventories`" % (inventory.name, ctx.label))
        seen_inventory_names[inventory.name] = True
        index_args.add("--inventory")
        index_args.add(inventory.name)
        index_args.add(inventory.base_url)
        index_args.add(inventory.file.path)

    # The paths a link in Markdown may name a file by. The files themselves are
    # no input, so editing one does not index the site again.
    def files_in_site(files):
        """Each declared file, by where a page of this site looks for it."""
        return {root_of(declared.project) + declared.path: declared.file for declared in files.to_list()}

    all_downloads = files_in_site(depset(transitive = [dep[RinxInfo].downloads for dep in ctx.attr.deps]))
    for path in all_downloads:
        index_args.add("--download", path)
    index_args.add("--inputs")
    index_args.add_all(ast_list)

    ctx.actions.run(
        executable = worker,
        arguments = [index_args, shown_args],
        inputs = ast_list + [config_file] + schema_inputs + [inventory.file for inventory in inventories],
        outputs = [index_out, index_warnings],
        mnemonic = "RinxIndex",
        progress_message = "Indexing %s docs" % len(ast_list),
    )

    # ── Phase 2.5: genindex ──────────────────────────────────────────────────
    # Always generated (matches Sphinx's on-by-default genindex.html), so the
    # sidebar's "Index" link is never dangling. Only needs the project-wide
    # index, not any per-doc .ast file.
    genindex_out = ctx.actions.declare_file(ctx.label.name + "_site_out/genindex.html")
    genindex_args = ctx.actions.args()
    genindex_args.add("genindex")
    genindex_args.add("--index", index_out.path)
    genindex_args.add("--output", genindex_out.path)
    genindex_args.add("--config", config_file.path)
    genindex_args.add("--template", template_file.path)

    ctx.actions.run(
        executable = worker,
        arguments = [genindex_args],
        inputs = [index_out, template_file, config_file],
        outputs = [genindex_out],
        mnemonic = "RinxGenIndex",
        progress_message = "Generating genindex.html for %s" % ctx.label.name,
    )

    # ── Phase 2.5b: py-modindex ──────────────────────────────────────────────
    # Only for a site that enabled it. Like genindex it needs only the project
    # index; a site that enabled it but documents no module still gets the
    # (empty) page, since it was declared here, and a warning saying so.
    index_pages = [genindex_out]
    if "py-modindex" in ctx.attr.domain_indices:
        modindex_out = ctx.actions.declare_file(ctx.label.name + "_site_out/py-modindex.html")
        modindex_args = ctx.actions.args()
        modindex_args.add("modindex")
        modindex_args.add("--index", index_out.path)
        modindex_args.add("--output", modindex_out.path)
        modindex_args.add("--config", config_file.path)
        modindex_args.add("--template", template_file.path)
        modindex_warnings = ctx.actions.declare_file(ctx.label.name + ".modindex_warnings.json")
        modindex_args.add("--warnings-sidecar", modindex_warnings.path)
        site_warnings.append(modindex_warnings)
        ctx.actions.run(
            executable = worker,
            arguments = [modindex_args],
            inputs = [index_out, template_file, config_file],
            outputs = [modindex_out, modindex_warnings],
            mnemonic = "RinxModIndex",
            progress_message = "Generating py-modindex.html for %s" % ctx.label.name,
        )
        index_pages.append(modindex_out)

    # ── Phase 2.5c: search ───────────────────────────────────────────────────
    # The names and titles the search matches, and the page listing every
    # result (ADR-053). Both are cheap projections of the project index; the
    # entity schema is there for the labels its types are shown with.
    search_outputs = []
    if ctx.attr.search:
        symbols_out = ctx.actions.declare_file(ctx.label.name + "_site_out/search_symbols.js")
        symbols_args = ctx.actions.args()
        symbols_args.add("search_symbols")
        symbols_args.add("--index", index_out.path)
        symbols_args.add("--output", symbols_out.path)
        if entity_schema:
            symbols_args.add("--entity-schema", entity_schema.path)
        ctx.actions.run(
            executable = worker,
            arguments = [symbols_args],
            inputs = [index_out] + schema_inputs,
            outputs = [symbols_out],
            mnemonic = "RinxSearchSymbols",
            progress_message = "Writing search_symbols.js for %s" % ctx.label.name,
        )
        search_outputs.append(symbols_out)

        search_page_out = ctx.actions.declare_file(ctx.label.name + "_site_out/search.html")
        search_page_args = ctx.actions.args()
        search_page_args.add("search_page")
        search_page_args.add("--index", index_out.path)
        search_page_args.add("--output", search_page_out.path)
        search_page_args.add("--config", config_file.path)
        search_page_args.add("--template", template_file.path)
        ctx.actions.run(
            executable = worker,
            arguments = [search_page_args],
            inputs = [index_out, template_file, config_file],
            outputs = [search_page_out],
            mnemonic = "RinxSearchPage",
            progress_message = "Generating search.html for %s" % ctx.label.name,
        )
        search_outputs.append(search_page_out)

    # ── Phase 2.6: objects.inv ───────────────────────────────────────────────
    # The site's Sphinx inventory, so other documentation — Sphinx projects
    # through intersphinx, other rinx_site targets through
    # rinx_inventory — can link into it. Always written, as Sphinx
    # always writes one, and like genindex it needs only the project index.
    inventory_out = ctx.actions.declare_file(ctx.label.name + "_site_out/objects.inv")
    inventory_args = ctx.actions.args()
    inventory_args.add("inventory")
    inventory_args.add("--index", index_out.path)
    inventory_args.add("--output", inventory_out.path)
    inventory_args.add("--config", config_file.path)

    ctx.actions.run(
        executable = worker,
        arguments = [inventory_args],
        inputs = [index_out, config_file],
        outputs = [inventory_out],
        mnemonic = "RinxInventory",
        progress_message = "Writing objects.inv for %s" % ctx.label.name,
    )

    # Documents whose library set `diagrams = True`. Only these get a diagram
    # output and a compile action; every other document renders exactly as it
    # would in a project that had never heard of diagrams. That is the whole of
    # "pay only for what you use" here, because Bazel cannot know before
    # reading a document whether it holds a diagram — the library has to say.
    plantuml = ctx.executable._plantuml
    svg_dirs = []
    puml_dirs = []

    # ── Phase 3: render ───────────────────────────────────────────────────────
    # Each page takes only its own document's embedded-asset sidecar, never the
    # site's images — that is what keeps an image edit from re-rendering every
    # page (see rules/library.bzl's embed action).
    html_files = []
    warnings_files = []
    search_pages = []
    for document in documents:
        ast_file = document.ast
        doc_path = document.path
        html_out = ctx.actions.declare_file(
            ctx.label.name + "_site_out/" + doc_path + ".html",
        )

        # Structured domain-object warnings sidecar. Declared outside
        # _site_out/ so it never lands in the published site bundle, and kept
        # out of the default outputs (see OutputGroupInfo below) — it exists
        # purely for the developer-only whitelist tooling in
        # scripts/benchmark.py.
        warnings_out = ctx.actions.declare_file(
            ctx.label.name + "_warnings/" + doc_path + ".warnings.json",
        )

        # Every warning of this render, not only those about domain objects.
        # Its name must not end in `.warnings.json`, which the benchmark script
        # takes for the file above.
        render_warnings = ctx.actions.declare_file(
            ctx.label.name + ".render_warnings/" + doc_path + ".json",
        )
        site_warnings.append(render_warnings)

        render_args = [
            "render",
            "--input", ast_file.path,
            "--index", index_out.path,
            "--doc-path", doc_path,
            "--output", html_out.path,
            "--config", config_file.path,
        ] + ([
            "--entity-schema", entity_schema.path,
        ] if entity_schema else []) + [
            "--template", template_file.path,
            "--warnings-output", warnings_out.path,
            "--warnings-sidecar", render_warnings.path,
        ]
        if ctx.attr.strict_links:
            render_args.append("--strict-links")

        render_inputs = [ast_file, index_out, template_file, config_file] + schema_inputs + entity_templates
        render_outputs = [html_out, warnings_out, render_warnings]

        # The render writes each diagram's PlantUML text itself: it already
        # expands every diagram to get the hash its `<img>` names, so a
        # separate expansion action would only repeat that work. The page and
        # the file it names therefore come from one process.
        #
        # The cache firewall is this directory. Any edit anywhere re-runs every
        # render — the index is an input — but for a document whose diagrams
        # did not change the .puml bytes are identical, so the compile below
        # keeps its action key and no JVM starts.
        puml_dir = None
        if document.diagrams:
            puml_dir = ctx.actions.declare_directory(ctx.label.name + "_puml/" + doc_path)
            render_args.extend(["--diagram-outdir", puml_dir.path])
            render_outputs.append(puml_dir)

        # What the full-text search reads of the document: its body, without
        # the template or anything the navigation decides. The cache firewall
        # in front of Pagefind, as the directory above is in front of the JVM,
        # and declared beside the site for the same reason.
        if ctx.attr.search:
            search_file = ctx.actions.declare_file(ctx.label.name + ".search/" + doc_path + ".html")
            render_args.extend(["--search-output", search_file.path])
            render_outputs.append(search_file)
            search_pages.append(struct(search_file = search_file, site_path = doc_path + ".html"))
        render_args.extend(["--embeds", document.embeds.path])
        render_inputs.append(document.embeds)

        # Only another flag may follow: this one is variadic.
        if entity_templates:
            render_args.append("--entity-templates")
            render_args.extend([t.path for t in entity_templates])

        ctx.actions.run(
            executable = worker,
            arguments = render_args + [shown_args],
            inputs = render_inputs,
            outputs = render_outputs,
            mnemonic = "RinxRender",
            progress_message = "Rendering %s" % ast_file.short_path,
        )
        html_files.append(html_out)
        warnings_files.append(warnings_out)

        if puml_dir:
            puml_dirs.append(puml_dir)
            svg_dirs.append(_compile_diagrams(ctx, plantuml, puml_dir, doc_path))

    # ── Phase 3.5: full-text search ───────────────────────────────────────────
    # One action over every document, since what a word is worth on one page
    # depends on all the others.
    if ctx.attr.search:
        bundle = ctx.actions.declare_directory(ctx.label.name + "_site_out/_search")
        run_pagefind(
            ctx,
            pagefind = ctx.attr._pagefind[DefaultInfo].files_to_run,
            pages = search_pages,
            output = bundle,
        )
        search_outputs.append(bundle)

    # ── Phase 4: Bundle Images ────────────────────────────────────────────────
    # The diagrams this site just compiled, plus the pictures its authors wrote.
    all_svg_dirs = svg_dirs

    # Pictures the authors wrote, as opposed to the diagrams above that this
    # build generated. Both are served from the one `_images/` directory, and
    # an authored image keeps its source-root-relative path inside it
    # (`team_a/logo.svg`, not `logo.svg`). Sphinx instead flattens every image
    # to its basename and renames collisions with a global counter, which is
    # order-dependent across libraries and hostile to per-action caching;
    # keeping the path makes collisions impossible without any global pass.
    # See docs/decisions/007-image-assets.md.
    all_images = files_in_site(depset(transitive = [dep[RinxInfo].images for dep in ctx.attr.deps]))

    final_outputs = html_files + index_pages + search_outputs + [inventory_out]

    images_out = None
    if all_svg_dirs or all_images:
        images_out = ctx.actions.declare_directory(ctx.label.name + "_site_out/_images")

        args = ctx.actions.args()
        args.add(images_out.path)
        args.add(str(len(all_svg_dirs)))
        for svg_dir in all_svg_dirs:
            args.add(svg_dir.path)
        for path, image in all_images.items():
            # Both halves: where to read it from now, and where it must land
            # inside `_images/`.
            args.add(image.path)
            args.add(path)

        # $1 is images_out and $2 the number of diagram directories that
        # follow; the rest are (source, site-relative destination) pairs.
        ctx.actions.run_shell(
            command = """
set -euo pipefail
OUT="$1"; shift
DIR_COUNT="$1"; shift
mkdir -p "$OUT"
while [ "$DIR_COUNT" -gt 0 ]; do
  cp -R "$1"/* "$OUT"/ 2>/dev/null || true
  shift
  DIR_COUNT=$((DIR_COUNT - 1))
done
""" + _COPY_PAIRS,
            arguments = [args],
            inputs = all_svg_dirs + all_images.values(),
            outputs = [images_out],
            mnemonic = "RinxBundleImages",
            progress_message = "Bundling Site Images",
        )
        final_outputs.append(images_out)

    # ── Phase 4.25: Bundle Downloads ──────────────────────────────────────────
    # The files `:download:` and links in Markdown name, each at its
    # source-root-relative path inside `_downloads/` — the `_images/` layout,
    # for the same reason (see
    # docs/decisions/027-download-role.md). No render action takes these as
    # inputs: a page's href follows from the path alone, so editing a
    # downloadable file re-runs only this copy.
    downloads_out = None
    if all_downloads:
        downloads_out = ctx.actions.declare_directory(ctx.label.name + "_site_out/_downloads")
        args = ctx.actions.args()
        args.add(downloads_out.path)
        for path, download in all_downloads.items():
            args.add(download.path)
            args.add(path)
        ctx.actions.run_shell(
            command = """
set -euo pipefail
OUT="$1"; shift
mkdir -p "$OUT"
""" + _COPY_PAIRS,
            arguments = [args],
            inputs = all_downloads.values(),
            outputs = [downloads_out],
            mnemonic = "RinxBundleDownloads",
            progress_message = "Bundling Site Downloads",
        )
        final_outputs.append(downloads_out)

    # ── Phase 4.5: Validate Assets ────────────────────────────────────────────
    # Checks that every file the documents show or link actually reached its
    # bundle: a PlantUML diagram that failed to compile, an authored image
    # left out of its library's `images` attribute, and a `:download:` left
    # out of `downloads` alike. Each would otherwise ship as a page that looks
    # finished and links to nothing.
    #
    # Runs even when a site bundled nothing: a document naming an image or a
    # download in a site that declared none must fail too, and only reading
    # the documents can tell. A missing bundle is passed as no flag at all
    # and treated as empty.
    validation_sentinel = ctx.actions.declare_file(ctx.label.name + ".assets.validated")
    val_args = ctx.actions.args()
    val_args.add("validate_assets")
    val_args.add("--output", validation_sentinel.path)
    val_inputs = list(ast_list) + puml_dirs
    if images_out:
        val_args.add("--image-dir", images_out.path)
        val_inputs.append(images_out)
    if downloads_out:
        val_args.add("--download-dir", downloads_out.path)
        val_inputs.append(downloads_out)

    # Each diagram source a render wrote must have its compiled SVG. The
    # render already expanded every template, so nothing is re-derived
    # here: the files are the record of what the pages name.
    if puml_dirs:
        val_args.add("--diagram-dirs")
        val_args.add_all(puml_dirs, expand_directories = False)

    # Last: this flag is variadic, so anything after it would be swallowed
    # as another .ast path.
    val_args.add("--inputs")
    val_args.add_all(ast_list)

    ctx.actions.run(
        executable = worker,
        arguments = [val_args, shown_args],
        inputs = val_inputs,
        outputs = [validation_sentinel],
        mnemonic = "RinxValidateAssets",
        progress_message = "Validating images and downloads for %s" % ctx.label.name,
    )
    final_outputs.append(validation_sentinel)

    # ── Phase 5: Copy CSS ─────────────────────────────────────────────────────
    final_outputs.append(_copy_to_site_root(ctx, css_file, "default.css", "RinxCopyCSS"))

    # The default template's version switcher and the script for its tabs, beside
    # the stylesheet. Copied whether or not a page needs them: the rule can read
    # neither the config nor a page, and a page that does not load one never
    # fetches it.
    final_outputs += [
        _copy_to_site_root(ctx, ctx.file._version_switcher_js, "version_switcher.js", "RinxCopyVersionSwitcher"),
        _copy_to_site_root(ctx, ctx.file._tabs_js, "tabs.js", "RinxCopyTabs"),
    ]

    if ctx.attr.search:
        final_outputs.append(_copy_to_site_root(ctx, ctx.file._search_js, "search.js", "RinxCopySearch"))

    # ── The report of all warnings ────────────────────────────────────────────
    # Bazel shows what an action printed only when it runs, so a build with
    # nothing to do shows no warning. This file has them all, whatever was
    # cached (ADR-056). In a non-default group, so building the site never
    # merges it.
    warnings_report = ctx.actions.declare_file(ctx.label.name + ".warnings.txt")
    all_warnings = depset(
        site_warnings,
        transitive = [dep[RinxInfo].parse_warnings for dep in ctx.attr.deps],
    )
    merge_args = ctx.actions.args()
    merge_args.add("merge_warnings")
    merge_args.add("--output", warnings_report)
    merge_args.add_all("--inputs", all_warnings)
    ctx.actions.run(
        executable = worker,
        arguments = [merge_args],
        inputs = all_warnings,
        outputs = [warnings_report],
        mnemonic = "RinxMergeWarnings",
        progress_message = "Collecting the warnings of %s" % ctx.label.name,
    )

    # ── The language server's manifest ───────────────────────────────────────
    # Everything the server needs to read this site's documents as the build
    # does: each library's sources and parse settings, the site's config,
    # schema and inventories (ADR-038 §2). Pure Starlark, written while
    # analyzing, and in a non-default group, so building the site never
    # writes it; the editor asks with `--output_groups=lsp_manifest`.
    lsp_libraries = lsp_libraries_in_site(
        [
            json.decode(library)
            for library in depset(
                transitive = [dep[RinxInfo].lsp_libraries for dep in ctx.attr.deps],
            ).to_list()
        ],
        root_of,
    )
    lsp_manifest = ctx.actions.declare_file(ctx.label.name + ".lsp_manifest.json")
    ctx.actions.write(lsp_manifest, json.encode_indent(struct(
        version = 3,
        site = struct(
            label = lsp_label(ctx.label),
            config = lsp_file(config_file),
            template = lsp_file(template_file),
            css = lsp_file(css_file),
            entity_schema = lsp_file(entity_schema) if entity_schema else None,
            entity_templates = [lsp_file(t) for t in entity_templates],
            strict_links = ctx.attr.strict_links,
            domain_indices = ctx.attr.domain_indices,
            search = ctx.attr.search,
        ),
        inventories = [
            struct(name = inventory.name, base_url = inventory.base_url, file = lsp_file(inventory.file))
            for inventory in inventories
        ],
        libraries = lsp_libraries,
    )) + "\n")

    # The manifest, and every file it names, so one build materializes all
    # the server reads — an inventory another site writes, above all.
    lsp_manifest_files = depset(
        [lsp_manifest, config_file, template_file, css_file] + schema_inputs + entity_templates +
        [inventory.file for inventory in inventories],
        transitive = [dep[RinxInfo].lsp_inputs for dep in ctx.attr.deps],
    )

    return [
        DefaultInfo(files = depset(final_outputs)),
        OutputGroupInfo(
            domain_warnings = depset(warnings_files),
            # Every warning of the site, in one text file:
            # `--output_groups=+warnings`.
            warnings = depset([warnings_report]),
            # The expanded PlantUML source of every diagram, one directory per
            # document — sphinx-needs' `needs_build_needumls`, as an output
            # group rather than a config flag.
            #
            # A non-default group, so building a site never materializes them;
            # ask with `--output_groups=diagram_sources`. This is also the
            # answer to `:save:`, which cannot work as sphinx-needs spells it:
            # a sandboxed action may only write files declared at analysis
            # time, and the path in a `:save:` is written inside the document.
            diagram_sources = depset(puml_dirs),
            # The site's objects.inv on its own, so another site can declare
            # it as a `rinx_inventory` source without depending on
            # every page: a filegroup with `output_group = "inventory"`.
            inventory = depset([inventory_out]),
            # The language server's description of this site, with the
            # files it names: `--output_groups=lsp_manifest`.
            lsp_manifest = lsp_manifest_files,
        ),
    ]

rinx_site = rule(
    implementation = _rinx_site_impl,
    attrs = {
        "deps": attr.label_list(
            providers = [RinxInfo],
            doc = "rinx_library targets to include in this site.",
        ),
        "template": attr.label(
            allow_single_file = [".html"],
            default = Label("//:templates/default.html"),
            doc = "The HTML template file used for page rendering. Passed as --template to the render action.",
        ),
        "entity_templates": attr.label_list(
            allow_files = [".html"],
            doc = "Per-type entity presentation templates, rendered with MiniJinja. A schema's `template = \"name.html\"` refers to a file by its basename; listing it here is what puts it in the render action's sandbox. Omit for the built-in rendering, which every type gets without configuring anything. A template a type names but that is absent here fails the build rather than silently falling back.",
        ),
        "entity_schema": attr.label(
            allow_single_file = [".toml"],
            doc = "The project's entity meta-model. Must be the same file every `rinx_library` in `deps` names, since the documents were parsed against it; a mismatch is reported as `entity.schema-mismatch` while the index is built. Read here by the index action, which derives back-links from the declared relations, and by each render action, which reads the labels and presentation.",
        ),
        "config": attr.label(
            allow_single_file = [".toml"],
            default = Label("//:templates/default_config.toml"),
            doc = "The rinx.toml configuration file for the site.",
        ),
        "css": attr.label(
            allow_single_file = [".css"],
            default = Label("//:assets/default.css"),
            doc = "The CSS stylesheet to include in the site output.",
        ),
        "inventories": attr.label_list(
            providers = [RinxInventoryInfo],
            doc = "rinx_inventory targets: other sites' objects.inv files this site links into (Sphinx's intersphinx). A reference no document defines is resolved against them, in the order listed; `:external+name:` and a `name:` prefix pick one out. Read by the index action alone, so editing one re-runs the index and every render, as any index input does.",
        ),
        "domain_indices": attr.string_list(
            default = [],
            doc = "The domain index pages this site writes, as Sphinx's `html_domain_indices` names them. " +
                  "Only `py-modindex` exists: the Python Module Index, listing every `.. py:module::` " +
                  "with its synopsis, platform and deprecation, and linked from every page's sidebar. " +
                  "Off by default, unlike Sphinx, because Bazel declares a page before any document is " +
                  "read and a site without Python has no use for one (ADR-032).",
        ),
        "search": attr.bool(
            default = True,
            doc = "Whether the site has a search: `search_symbols.js`, the names and titles it " +
                  "finds, `_search/`, the full text of every document as Pagefind indexes it, and " +
                  "`search.html`, the page listing every result, which `:ref:` links as `search`. " +
                  "On by default, as in Sphinx. A document named `search` in the " +
                  "workspace's root would be written to the same page, and one in a directory `_search` " +
                  "there into the index: both need this off (ADR-053).",
        ),
        "strict_links": attr.bool(
            default = False,
            doc = "If True, a broken cross-reference (:ref:, hyperlink, :term:, or domain-object " +
                  "role) fails the render action for that page instead of only printing a " +
                  "warning. Off by default so existing sites are unaffected.",
        ),
        "_search_js": attr.label(
            allow_single_file = [".js"],
            default = Label("//:assets/search.js"),
        ),
        "_tabs_js": attr.label(
            allow_single_file = [".js"],
            default = Label("//:assets/tabs.js"),
        ),
        "_version_switcher_js": attr.label(
            allow_single_file = [".js"],
            default = Label("//:assets/version_switcher.js"),
        ),
        "_worker": attr.label(
            default = Label("//:rinx"),
            executable = True,
            cfg = "exec",
            doc = "The rinx binary.",
        ),
        "_pagefind": attr.label(
            default = _pagefind_label,
            executable = True,
            cfg = "exec",
            doc = "The tool building the full-text search index. None with `search = False`.",
        ),
        "_plantuml": attr.label(
            default = Label("//:plantuml_tool"),
            executable = True,
            cfg = "exec",
            doc = "The PlantUML executable or wrapper. On the site rather than on rinx_library, because a diagram's text is not known until the project index exists.",
        ),
    },
    doc = """
Assembles a complete documentation site from rinx_library deps.

Performs Phase 2 (global index, one action) and Phase 3 (per-file HTML
render, one action per .ast file).  All actions are individually cacheable
by Bazel.

The non-default `warnings` output group writes `<name>.warnings.txt`: every
warning about the site, also those of actions Bazel did not run again and
therefore printed nothing for.

The non-default `lsp_manifest` output group writes `<name>.lsp_manifest.json`,
which tells the language server every library's sources and parse settings,
and the site's config, schema and inventories, so the editor reads each
document as the build does. Building the site never writes it.
""",
)
