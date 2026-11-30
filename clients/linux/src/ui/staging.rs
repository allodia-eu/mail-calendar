//! Where a composer's staged files live and when they go (`docs/sending.md`, "What a forward
//! carries", rule 5).
//!
//! A composer stages the original's files under `composer-<pid>-<composition>`, and an Outbox edit
//! under `outbox-edit-<pid>-<op>`, in the app's directory under the user's cache. Discard deletes
//! the composer's own directory at once. Every other close leaves it, because a send or a save
//! reads the files after the composer has handed them over; the launch sweep deletes what no
//! process holds a lock on, before any composer can open. A queued send keeps its attachments'
//! bytes in the engine's store, never paths into these directories, so the sweep cannot break one.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

const PREFIXES: [&str; 2] = ["composer-", "outbox-edit-"];

/// The app's directory under the user's cache.
pub(super) fn root() -> PathBuf {
    gtk::glib::user_cache_dir().join("mailcal")
}

/// The staging directory this process names for a composer.
pub(super) fn composer_dir(composition: &str) -> PathBuf {
    root().join(format!("composer-{}-{composition}", std::process::id()))
}

/// The staging directory this process names for an Outbox edit.
pub(super) fn outbox_edit_dir(op: u64) -> PathBuf {
    root().join(format!("outbox-edit-{}-{op}", std::process::id()))
}

/// Marks `directory` as in use: an exclusive lock on a file beside it, held until it is discarded
/// or the process ends. A launch sweep, this build's or any other's sharing the cache, deletes
/// only what it can lock, so a live composer's files are safe and a recycled pid fails safe.
pub(super) fn claim(directory: &Path) {
    let lock = lock_path(directory);
    if let Some(parent) = lock.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Some(file) = locked(&lock) {
        HELD.lock().expect("staging locks").insert(lock, file);
    }
}

/// The locks this process holds, for as long as it runs.
static HELD: Mutex<BTreeMap<PathBuf, fs::File>> = Mutex::new(BTreeMap::new());

/// The lock file beside `directory`, which stays out of the directory the core writes into.
fn lock_path(directory: &Path) -> PathBuf {
    let mut name = directory.as_os_str().to_owned();
    name.push(".lock");
    PathBuf::from(name)
}

/// `path` created if need be and exclusively locked, or `None` when somebody else holds it.
fn locked(path: &Path) -> Option<fs::File> {
    let file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .ok()?;
    file.try_lock().ok()?;
    Some(file)
}

/// Deletes a discarded composer's staged files. Only the directory this process named for it.
pub(super) fn discard(composition: &str) {
    discard_in(&root(), composition);
}

fn discard_in(root: &Path, composition: &str) {
    let directory = root.join(format!("composer-{}-{composition}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    let lock = lock_path(&directory);
    HELD.lock().expect("staging locks").remove(&lock);
    let _ = fs::remove_file(lock);
}

/// Deletes the staging directories nobody holds, at launch.
pub(crate) fn sweep() {
    sweep_in(&root());
}

/// Only directories named the way the app names them are touched, and only those whose lock this
/// process can take: another process still using one holds it.
fn sweep_in(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let (directory, is_lock) = match name.strip_suffix(".lock") {
            Some(directory) => (directory, true),
            None => (name, false),
        };
        if staged_by(directory).is_none() || (is_lock && !entry.path().is_file()) {
            continue;
        }
        let lock = lock_path(&root.join(directory));
        let Some(_held) = locked(&lock) else {
            continue;
        };
        if !is_lock && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let _ = fs::remove_dir_all(entry.path());
        }
        if !root.join(directory).exists() {
            let _ = fs::remove_file(&lock);
        }
    }
}

/// The pid in a staging directory's name, or `None` for any other name.
fn staged_by(name: &str) -> Option<u32> {
    let rest = PREFIXES
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))?;
    let (pid, tail) = rest.split_once('-')?;
    (!tail.is_empty()).then(|| pid.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hold_in(directory: &Path) -> Option<fs::File> {
        locked(&lock_path(directory))
    }

    fn dir(root: &Path, name: &str) -> PathBuf {
        let path = root.join(name);
        fs::create_dir_all(&path).expect("a directory");
        fs::write(path.join("file.txt"), b"bytes").expect("a staged file");
        path
    }

    #[test]
    fn a_name_is_staged_only_in_the_apps_own_shape() {
        assert_eq!(staged_by("composer-42-composer-7"), Some(42));
        assert_eq!(staged_by("outbox-edit-42-9"), Some(42));
        for other in [
            "composer-",
            "composer-x-1",
            "composer-42",
            "composer-42-",
            "outbox-42-1",
            "drafts",
        ] {
            assert_eq!(staged_by(other), None, "{other}");
        }
    }

    #[test]
    fn the_launch_sweep_deletes_unheld_directories_and_nothing_else() {
        let root = tempfile::tempdir().expect("a root");
        let old_composer = dir(root.path(), "composer-1-composer-3");
        let old_edit = dir(root.path(), "outbox-edit-1-5");
        let foreign = dir(root.path(), "avatars");
        let lookalike = dir(root.path(), "composer-notes");
        fs::write(root.path().join("composer-1-file"), b"not a directory").expect("a file");

        sweep_in(root.path());

        assert!(!old_composer.exists() && !old_edit.exists());
        assert!(foreign.exists() && lookalike.exists());
        assert!(root.path().join("composer-1-file").exists());
    }

    /// A directory another running process (a second build sharing the cache, or this one's own
    /// composer) holds is never swept, whatever pid its name carries; once released it goes.
    #[test]
    fn a_held_directory_survives_the_sweep_until_it_is_released() {
        let root = tempfile::tempdir().expect("a root");
        let held = dir(root.path(), "composer-1-composer-3");
        let free = dir(root.path(), "composer-1-composer-4");
        let holder = hold_in(&held);

        sweep_in(root.path());
        assert!(held.exists(), "a held directory is not swept");
        assert!(!free.exists());

        drop(holder);
        sweep_in(root.path());
        assert!(!held.exists(), "a released one is");
        assert!(
            fs::read_dir(root.path()).expect("root").next().is_none(),
            "and no lock file is left behind"
        );
    }

    #[test]
    fn a_missing_root_sweeps_nothing() {
        sweep_in(Path::new("/nonexistent-mailcal-root"));
    }

    #[test]
    fn discard_deletes_this_composers_directory_alone() {
        let root = tempfile::tempdir().expect("a root");
        let pid = std::process::id();
        let ours = dir(root.path(), &format!("composer-{pid}-a"));
        let other = dir(root.path(), &format!("composer-{pid}-b"));
        discard_in(root.path(), "a");
        assert!(!ours.exists());
        assert!(other.exists());
        discard_in(root.path(), "b");
        assert!(!other.exists());
    }
}
