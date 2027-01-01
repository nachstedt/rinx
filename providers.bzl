"""
RinxInfo provider.

Carries the documents compiled by rinx_library
and consumed by rinx_site for indexing and rendering.
"""

RinxInfo = provider(
    doc = "Carries the compiled documents of a rinx_library target, and what a site needs with them.",
    fields = {
        "direct_projects": "A list of those of `projects` that this library itself and the files it declares belong to.",
        "projects": "A depset of the projects that the libraries in the transitive closure, and the files they declare, belong to, each a struct of its `repository`, \"\" for the main one, and its `module` (`rules/project_path.bzl`).",
        "documents": "A depset of structs, one per document: its `project`, its `path` from the root of that repository without the suffix (`guide/intro`), the compiled `ast` File, the `embeds` File mapping each `:loading: embed` image to its data: URI, and whether its library set `diagrams = True`. The site creates diagram actions for exactly those, which is what keeps a library that draws nothing free of the diagram pipeline's cost.",
        "direct_doc_names": "A list of the documents directly explicitly exported by just this library, each a string: the name the parser knows it by, suffix included (`guide/intro.rst`, `_external/extdocs/intro.rst`).",
        "images": "A depset of structs of each authored image declared via rinx_library's `images` attribute: the `project` it belongs to, its `path` from the root of that repository, and the `file`. These are files the author wrote and referenced with `.. image::`/`.. figure::`, as opposed to the diagrams the site rule compiles, which never pass through a library at all.",
        "downloads": "A depset of structs like those of `images`, of the files this library's documents link with `:download:`, declared via rinx_library's `downloads` attribute. Copied into the site's `_downloads/` directory and read by no other action, so editing one re-renders no page.",
        "parse_warnings": "A depset of per-document .parse_warnings.json File objects: the warnings parsing each document printed, as data. They hold line numbers, so they are an input of the action merging the site's `warnings` report and of no other.",
        "lsp_libraries": "A depset of JSON strings, one per rinx_library in the transitive closure, each describing that library's sources and parse settings for the language server. The site writes them into its `lsp_manifest` output group.",
        "lsp_inputs": "A depset of the File objects the language server reads for these libraries — sources, schema, prolog and epilog — so the site's `lsp_manifest` output group materializes any that are generated.",
    },
)

RinxInventoryInfo = provider(
    doc = "Carries one Sphinx inventory (`objects.inv`) a rinx_site links into, declared by rinx_inventory.",
    fields = {
        "name": "The name a document writes to pick this inventory out (`python` in :external+python:ref:`tut`) — Sphinx's `intersphinx_mapping` key.",
        "base_url": "Where the inventory's pages are published: an absolute URL, or a path relative to the consuming site's root for a sibling site deployed next to it.",
        "file": "The objects.inv File itself.",
    },
)
