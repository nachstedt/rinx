//! The editor's diagnostics against the build's, over this repository's own
//! documents: ADR-038 promises they are the same, and this is where that is
//! checked.
//!
//! Both sides run as the processes they are — `rinx parse` as a Bazel action
//! runs it, `rinx lsp` as an editor does. Over the repository's documents
//! both use the defaults they assume without a project: the `py` domain, no
//! entity schema, no Jinja. Three small projects of their own check what only
//! a project reveals: a Sphinx one, whose whole index the build's `index`
//! and `render` actions and `rinx lsp --check` all read, one in Markdown that
//! is read by the `myst_*` settings of its `conf.py`, and a Bazel site, whose
//! undeclared toctree entries, diagrams, images and downloads fail the
//! build's actions and are the editor's errors under its manifest, and one of
//! whose libraries renders its document as a Jinja template, whose warnings
//! both place on the lines they were written on. A last check compares
//! pages rather than diagnostics: what `rinx/preview` draws for a document is
//! the page `rinx render` writes for it.
//!
//! The comparison is file by file: what the build warns about inside an
//! `.. include::`d fragment, the server must publish on that fragment.

mod bazel_site;
mod documents;
mod included_page;
mod markdown_project;
mod preview;
mod shown_page;
mod sphinx_project;
mod support;
