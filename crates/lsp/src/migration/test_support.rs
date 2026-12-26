//! What the tests of whole migrations share.

use std::fs;
use std::path::{Path, PathBuf};

use super::plan::{MigrationPlan, PlannedContent, PlannedFile};

/// A fresh directory holding `files`, each a relative path and its text.
pub fn temp_tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("rinx_lsp_init_{name}"));
    let _ = fs::remove_dir_all(&root);
    for (file, text) in files {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
    }
    root
}

/// The text the plan creates at `file`, relative to `root`.
pub fn created<'a>(plan: &'a MigrationPlan, root: &Path, file: &str) -> &'a str {
    match plan
        .files
        .iter()
        .find(|planned| planned.path == root.join(file))
    {
        Some(PlannedFile {
            content: PlannedContent::Create(text),
            ..
        }) => text,
        other => panic!("{file} is not created: {other:?}"),
    }
}

/// The files the plan writes, relative to `root`.
pub fn written(plan: &MigrationPlan, root: &Path) -> Vec<String> {
    let mut names: Vec<String> = plan
        .files
        .iter()
        .map(|file| {
            file.path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}
