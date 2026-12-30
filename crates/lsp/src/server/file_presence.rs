//! Which files are there that documents name without reading them: those the
//! links of Markdown lead to, and the pictures embedded in a page.
//!
//! What a document reads — an `.. include::`, a table's `:file:` — is recorded
//! with its parse, missing files too, and a change to it parses the document
//! again. A file that is only named changes no parse. Its presence is looked up
//! when the project is folded or the page rendered, and once per report of the
//! client's watcher here. An event is not compared with the names in the
//! links: one names a directory for all the files in it, and the disk has a
//! file under other names than the one reported where case does not matter or
//! a directory is linked to.

use std::cell::LazyCell;
use std::path::Path;

use rinx_analyzer::required_declarations;
use rinx_ast::Document;

use super::state::ServerState;
use crate::project::{BundledFiles, Project};
use crate::render::images_on_disk;

impl ServerState {
    /// Looks up again which of the files that documents name are there, so
    /// that every page is due to be rendered that one came or went for.
    pub(super) fn look_for_named_files(&mut self) {
        for project in self.projects.values_mut() {
            project.look_for_linked_files();
        }
        for tracked in self.tracked.values_mut() {
            let project = tracked.project.and_then(|id| self.projects.get(&id));
            if let (Some(project), Some(rendered)) = (project, &mut tracked.rendered)
                && let Some(embedded) = &rendered.embedded
                && *embedded != embedded_on_disk(&tracked.parsed.document, project)
            {
                rendered.is_outdated = true;
            }
        }
    }
}

/// The pictures that `document` embeds and the disk has, in a `project` that no
/// build describes: it embeds what lies in its source tree.
pub(super) fn embedded_on_disk(document: &Document, project: &Project) -> BundledFiles {
    let above_root = LazyCell::new(|| {
        project
            .model()
            .files_above_root(&document.path, &required_declarations(document))
    });
    images_on_disk(document, &|path: &Path| {
        let file = project.root().join(path);
        file.is_file() || above_root.contains_key(&file)
    })
}
