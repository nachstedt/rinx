//! Catching up with what changed on the disk before the client watched it.
//!
//! The scan reads the workspace as soon as the server starts, while the
//! client may begin to report changes only later — and the protocol does not
//! say when. VS Code answers the registration at once, but serves it from its
//! own watcher of the workspace, which it starts in another process after the
//! window is restored; a change made before is never reported, and the index
//! would stay wrong until the same file changes again.
//!
//! The first report of any change proves that the client watches by now. Once
//! it has arrived and the scan is over, a thread of its own looks for what
//! changed since the scan started, and the loop handles that as if the client
//! had reported it. Reporting a file too many only reads it again, so every
//! doubt is decided that way.

use std::collections::BTreeSet;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use crossbeam_channel::Sender;
use lsp_types::{FileChangeType, FileEvent};

use super::state::ServerState;
use crate::project::{Project, ProjectSource, discover_projects};
use crate::uri::file_uri;

/// How much older than the change a file's time may be: file systems keep it
/// to as little as two seconds.
const TIME_GRANULARITY: Duration = Duration::from_secs(2);

/// Whether changes may have been missed since the scan started.
#[derive(Debug, Default)]
pub struct WatchStart {
    /// When the scan started, until what changed since has been looked for.
    scan_started: Option<SystemTime>,
    /// Whether the client has reported a change.
    reported: bool,
}

/// What to compare the disk with to find the changes the client missed.
#[derive(Debug)]
pub struct MissedChanges {
    since: SystemTime,
    /// The root of every workspace folder.
    roots: Vec<PathBuf>,
    /// Every file the projects were read from.
    known: BTreeSet<PathBuf>,
}

impl ServerState {
    /// Notes that the scan starts now.
    pub(super) fn note_scan_start(&mut self) {
        self.watch_start.scan_started = Some(SystemTime::now());
    }

    /// Notes that the client reported a change, so it watches the workspace.
    pub(super) fn note_watching(&mut self) {
        self.watch_start.reported = true;
    }

    /// What to look for missed changes with, once: as soon as the scan is
    /// over and the client is known to watch.
    pub fn take_missed_changes(&mut self) -> Option<MissedChanges> {
        if self.scan.is_some() || !self.watch_start.reported {
            return None;
        }
        let since = self.watch_start.scan_started.take()?;
        Some(MissedChanges {
            since,
            roots: self.folder_roots(),
            known: self.projects.values().flat_map(files_read).collect(),
        })
    }
}

impl MissedChanges {
    /// What changed on the disk, as the client would have reported it.
    #[must_use]
    pub fn find(&self) -> Vec<FileEvent> {
        let changed = self
            .known
            .iter()
            .filter_map(|path| Some((path.clone(), change_since(path, self.since)?)));
        let created = self
            .roots
            .iter()
            .flat_map(|root| files_found(root))
            .filter(|path| !self.known.contains(path))
            .map(|path| (path, FileChangeType::CREATED));
        changed
            .chain(created)
            .filter_map(|(path, typ)| Some(FileEvent::new(file_uri(&path)?, typ)))
            .collect()
    }
}

/// Finds `missed` on a thread of its own, sending the result to `events`.
pub fn spawn_missed_changes(missed: MissedChanges, events: Sender<Vec<FileEvent>>) {
    thread::spawn(move || {
        // A loop that is gone has no use for the result.
        let _ = events.send(missed.find());
    });
}

/// Every file `project` was read from: its documents and what they read, and
/// its configuration and inventories — a file missing so far among them.
fn files_read(project: &Project) -> BTreeSet<PathBuf> {
    project
        .indexed()
        .flat_map(|document| std::iter::once(&document.path).chain(&document.reads))
        .chain(&project.model().settings.config_files)
        .cloned()
        .chain(project.conf_path().map(Path::to_path_buf))
        .chain(project.inventory_files())
        .collect()
}

/// Every document and `conf.py` the scan would find under `root` now.
fn files_found(root: &Path) -> Vec<PathBuf> {
    discover_projects(root)
        .into_iter()
        .flat_map(|project| {
            let conf = match project.model.source {
                ProjectSource::SphinxConf { conf } => Some(conf),
                ProjectSource::Folder | ProjectSource::Bazel { .. } => None,
            };
            project
                .sources
                .into_iter()
                .map(|(_, path)| path)
                .chain(conf)
        })
        .collect()
}

/// What happened to the file at `path` since `since`, if anything did. A
/// file that is gone was deleted since when the directory it was in changed.
fn change_since(path: &Path, since: SystemTime) -> Option<FileChangeType> {
    if let Ok(metadata) = path.metadata() {
        return is_changed_since(&metadata, since).then_some(FileChangeType::CHANGED);
    }
    let directory = path
        .ancestors()
        .skip(1)
        .find_map(|ancestor| ancestor.metadata().ok())?;
    is_changed_since(&directory, since).then_some(FileChangeType::DELETED)
}

/// Whether the file described by `metadata` was written, or put in its place,
/// at `since` or later.
fn is_changed_since(metadata: &Metadata, since: SystemTime) -> bool {
    [metadata.modified().ok(), placed(metadata)]
        .into_iter()
        .flatten()
        .any(|time| time + TIME_GRANULARITY >= since)
}

/// When the file came to be where it is: moving a file keeps the time it was
/// written, but not the time its entry changed.
#[cfg(unix)]
fn placed(metadata: &Metadata) -> Option<SystemTime> {
    use std::os::unix::fs::MetadataExt;
    let seconds = u64::try_from(metadata.ctime()).ok()?;
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
}

/// When the file came to be where it is, as far as this platform tells.
#[cfg(not(unix))]
fn placed(metadata: &Metadata) -> Option<SystemTime> {
    metadata.created().ok()
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;

    /// Long enough ago that nothing the tests write is older.
    fn past() -> SystemTime {
        SystemTime::now() - Duration::from_secs(3600)
    }

    /// Late enough that everything the tests write is older.
    fn future() -> SystemTime {
        SystemTime::now() + Duration::from_secs(3600)
    }

    /// The changes `missed` finds in `workspace`, by the file's name.
    fn found(workspace: &Workspace, missed: &MissedChanges) -> Vec<(String, FileChangeType)> {
        missed
            .find()
            .into_iter()
            .map(|event| {
                let path = crate::uri::file_path(&event.uri).expect("a path");
                let name = path.strip_prefix(&workspace.root).expect("in the folder");
                (name.to_string_lossy().into_owned(), event.typ)
            })
            .collect()
    }

    #[test]
    fn test_take_missed_changes_waits_for_the_scan_and_for_a_report() {
        // Given
        let workspace = Workspace::new("missed_take", &[("index.rst", "Home\n")]);
        let (mut state, _) = workspace.server(false);

        // When / Then — the client reports a change while the scan runs
        assert!(state.take_missed_changes().is_none());
        state.on_watched_files(&[]);
        assert!(state.take_missed_changes().is_none());
        state.on_scan_event(workspace.scanned());
        assert!(state.take_missed_changes().is_some());

        // Then — looked for once only
        state.on_watched_files(&[]);
        assert!(state.take_missed_changes().is_none());
    }

    #[test]
    fn test_take_missed_changes_waits_for_a_report_after_the_scan() {
        // Given
        let (_, mut state) = scanned("missed_unreported", &[("index.rst", "Home\n")]);

        // When / Then
        assert!(state.take_missed_changes().is_none());
    }

    #[test]
    fn test_take_missed_changes_knows_every_file_a_project_was_read_from() {
        // Given
        let (workspace, mut state) = scanned(
            "missed_known",
            &[
                (
                    "conf.py",
                    "extensions = ['sphinx.ext.intersphinx']\n\
                     intersphinx_mapping = {'a': ('https://a.org', 'a.inv')}\n",
                ),
                ("index.rst", ".. include:: part.inc\n"),
                ("part.inc", "Part\n"),
            ],
        );
        state.on_watched_files(&[]);

        // When
        let missed = state.take_missed_changes().expect("a scan to compare with");

        // Then
        for file in [
            "conf.py",
            "index.rst",
            "part.inc",
            "rinx_parser.toml",
            "a.inv",
        ] {
            assert!(missed.known.contains(&workspace.root.join(file)), "{file}");
        }
    }

    #[test]
    fn test_find_names_what_was_changed_created_and_deleted() {
        // Given — `gone.rst` was known, `new.rst` and `sub/conf.py` were not
        let workspace = Workspace::new(
            "missed_find",
            &[
                ("changed.rst", "Text\n"),
                ("new.rst", "Text\n"),
                ("sub/conf.py", ""),
                ("notes.txt", "no document\n"),
            ],
        );
        let missed = MissedChanges {
            since: past(),
            roots: vec![workspace.root.clone()],
            known: ["changed.rst", "gone.rst"]
                .map(|file| workspace.root.join(file))
                .into(),
        };

        // When / Then
        assert_eq!(
            found(&workspace, &missed),
            [
                ("changed.rst".to_string(), FileChangeType::CHANGED),
                ("gone.rst".to_string(), FileChangeType::DELETED),
                ("new.rst".to_string(), FileChangeType::CREATED),
                ("sub/conf.py".to_string(), FileChangeType::CREATED),
            ]
        );
    }

    #[test]
    fn test_find_names_nothing_of_a_disk_unchanged_since() {
        // Given — a file missing all along among the known ones
        let workspace = Workspace::new("missed_nothing", &[("index.rst", "Home\n")]);
        let missed = MissedChanges {
            since: future(),
            roots: vec![workspace.root.clone()],
            known: ["index.rst", "rinx_parser.toml"]
                .map(|file| workspace.root.join(file))
                .into(),
        };

        // When / Then
        assert_eq!(missed.find(), Vec::new());
    }

    #[test]
    fn test_change_since_looks_above_a_directory_deleted_whole() {
        // Given
        let workspace = Workspace::new("missed_directory", &[("index.rst", "Home\n")]);
        let path = workspace.root.join("gone/deep/a.rst");

        // When / Then
        assert_eq!(change_since(&path, past()), Some(FileChangeType::DELETED));
        assert_eq!(change_since(&path, future()), None);
    }

    /// Setting a file's time back changes when it was written, not when it
    /// was put there, as moving an old file into the workspace does.
    #[cfg(unix)]
    #[test]
    fn test_is_changed_since_sees_an_old_file_moved_into_place() {
        // Given
        let workspace = Workspace::new("missed_moved", &[("old.rst", "Old\n")]);
        let file = std::fs::File::options()
            .write(true)
            .open(workspace.root.join("old.rst"))
            .expect("open");
        file.set_modified(SystemTime::UNIX_EPOCH).expect("set time");
        let metadata = file.metadata().expect("metadata");

        // When / Then
        assert!(is_changed_since(&metadata, past()));
        assert!(!is_changed_since(&metadata, future()));
    }

    #[test]
    fn test_files_found_names_documents_and_configurations() {
        // Given
        let workspace = Workspace::new(
            "missed_files_found",
            &[("a.rst", ""), ("docs/conf.py", ""), ("docs/b.rst", "")],
        );

        // When
        let found: BTreeSet<PathBuf> = files_found(&workspace.root).into_iter().collect();

        // Then
        assert_eq!(
            found,
            ["a.rst", "docs/b.rst", "docs/conf.py"]
                .map(|file| workspace.root.join(file))
                .into()
        );
    }

    #[test]
    fn test_spawn_missed_changes_sends_what_it_finds() {
        // Given
        let workspace = Workspace::new("missed_spawn", &[("new.rst", "Text\n")]);
        let missed = MissedChanges {
            since: past(),
            roots: vec![workspace.root.clone()],
            known: BTreeSet::new(),
        };
        let (sender, receiver) = crossbeam_channel::unbounded();

        // When
        spawn_missed_changes(missed, sender);

        // Then
        let events = receiver
            .recv_timeout(Duration::from_secs(10))
            .expect("the changes");
        assert_eq!(events.len(), 1);
    }
}
