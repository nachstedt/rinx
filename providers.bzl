"""
RinxInfo provider.

Carries the depset of compiled .ast files produced by rinx_library
and consumed by rinx_site for indexing and rendering.
"""

RinxInfo = provider(
    doc = "Carries compiled .ast files from a rinx_library target.",
    fields = {
        "ast_files": "A depset of compiled .ast File objects.",
        "diagram_ast_files": "A depset of the .ast File objects whose library set `diagrams = True` — a subset of `ast_files`. The site creates diagram actions for exactly these documents, which is what keeps a library that draws nothing free of the diagram pipeline's cost.",
        "direct_doc_names": "A list of the documents directly explicitly exported by just this library, each a string: its path from the source root, suffix included (`guide/intro.rst`).",
        "image_files": "A depset of authored image File objects, declared via rinx_library's `images` attribute. These are files the author wrote and referenced with `.. image::`/`.. figure::`, as opposed to the diagrams the site rule compiles, which never pass through a library at all.",
        "download_files": "A depset of the File objects this library's documents link with `:download:`, declared via rinx_library's `downloads` attribute. Copied into the site's `_downloads/` directory at their source-root-relative path and read by no other action, so editing one re-renders no page.",
        "embed_sidecars": "A depset of per-document .embeds.json File objects, mapping each `:loading: embed` image to its data: URI. Consumed by the render action of the document it belongs to.",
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
