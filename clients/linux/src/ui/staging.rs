//! Where a composer's staged files live and when they go (`docs/sending.md`, "What a forward
//! carries", rule 5).
//!
//! A composer stages the original's files under `composer-<pid>-<composition>`, and an Outbox edit
//! under `outbox-edit-<pid>-<op>`, in the app's directory under the user's cache. Discard deletes
//! the composer's own directory at once. Every other close leaves it, because a send or a save
//! reads the files after the composer has handed them over; the launch sweep deletes what no
//! running process holds, before any composer can open. A queued send keeps its attachments'
//! bytes in the engine's store, never paths into these directories, so the sweep cannot break one.
//!
//! A process holds one lock, on `staging-<pid>.lock`, from its first staging directory until it
//! ends, whatever its composers do: one descriptor however many composers it opens.

use std::{
    fs,
    os::unix::fs::MetadataExt,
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

/// Marks this process's staging directories as in use, before it names one: an exclusive lock on
/// `staging-<pid>.lock`, held until the process ends. A launch sweep, this build's or any other's
/// sharing the cache, deletes a directory only when it can take the lock of the pid in its name,
/// so a live composer's files are safe and a recycled pid fails safe.
pub(super) fn claim() {
    claim_in(&root());
}

fn claim_in(root: &Path) {
    let mut held = HELD.lock().expect("the staging lock");
    if held.is_some() {
        return;
    }
    let _ = fs::create_dir_all(root);
    let lock = process_lock(root, std::process::id());
    // Another launch's sweep holds it only while it deletes what an earlier process of this pid
    // left, which takes moments; then the file is gone and a new one locks.
    for _ in 0..CLAIM_ATTEMPTS {
        *held = locked(&lock);
        if held.is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    log::warn!("staging: this process's lock could not be taken; trying again at the next claim");
}

/// About a second of attempts at a claim.
const CLAIM_ATTEMPTS: u32 = 40;

/// The lock this process holds, for as long as it runs. Taken again at the next claim if it could
/// not be the first time.
static HELD: Mutex<Option<fs::File>> = Mutex::new(None);

/// The lock file of the process `pid`, which stays out of every directory the core writes into.
fn process_lock(root: &Path, pid: u32) -> PathBuf {
    root.join(format!("staging-{pid}.lock"))
}

/// `path` created if need be and exclusively locked, or `None` when somebody else holds it. The
/// lock counts only if `path` still names the file locked: a sweep may have deleted it between
/// the open and the lock, and a lock on a deleted file protects nothing.
fn locked(path: &Path) -> Option<fs::File> {
    let file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .ok()?;
    file.try_lock().ok()?;
    still_named(&file, path).then_some(file)
}

/// Whether `path` still names the open `file`.
fn still_named(file: &fs::File, path: &Path) -> bool {
    match (file.metadata(), fs::metadata(path)) {
        (Ok(opened), Ok(named)) => opened.dev() == named.dev() && opened.ino() == named.ino(),
        _ => false,
    }
}

/// Deletes a discarded composer's staged files. Only the directory this process named for it.
pub(super) fn discard(composition: &str) {
    discard_in(&root(), composition);
}

fn discard_in(root: &Path, composition: &str) {
    let directory = root.join(format!("composer-{}-{composition}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
}

/// Deletes the staging directories nobody holds, at launch.
pub(crate) fn sweep() {
    sweep_in(&root());
}

/// Only directories named the way the app names them are touched, and only those whose process
/// lock this process can take: a process still running holds its own. A lock file goes once no
/// directory of its pid is left. This process's own pid is left alone, so its composers need not
/// wait for the sweep.
fn sweep_in(root: &Path) {
    sweep_except(root, std::process::id());
}

fn sweep_except(root: &Path, own: u32) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut pids = std::collections::BTreeSet::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if let Some(pid) = staged_by(name)
            && entry.file_type().is_ok_and(|kind| kind.is_dir())
        {
            pids.insert(pid);
        } else if let Some(pid) = lock_of(name) {
            pids.insert(pid);
        }
    }
    pids.remove(&own);
    for pid in pids {
        let lock = process_lock(root, pid);
        let Some(_held) = locked(&lock) else {
            continue;
        };
        let Ok(entries) = fs::read_dir(root) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_str().and_then(staged_by) == Some(pid)
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
            {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
        let _ = fs::remove_file(&lock);
    }
}

/// The pid of a process lock file's name, or `None` for any other name.
fn lock_of(name: &str) -> Option<u32> {
    name.strip_prefix("staging-")?
        .strip_suffix(".lock")?
        .parse()
        .ok()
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

    /// The claim tests share this process's one held lock, so they run one at a time, each from
    /// nothing held.
    fn alone() -> std::sync::MutexGuard<'static, ()> {
        static ALONE: Mutex<()> = Mutex::new(());
        let guard = ALONE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *HELD.lock().expect("the staging lock") = None;
        guard
    }

    fn hold(root: &Path, pid: u32) -> Option<fs::File> {
        locked(&process_lock(root, pid))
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
        assert_eq!(lock_of("staging-42.lock"), Some(42));
        for other in [
            "staging-.lock",
            "staging-x.lock",
            "staging-42",
            "composer-42.lock",
        ] {
            assert_eq!(lock_of(other), None, "{other}");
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
        fs::write(root.path().join("staging-9.lock"), b"").expect("a stale lock");

        sweep_in(root.path());

        assert!(!old_composer.exists() && !old_edit.exists());
        assert!(foreign.exists() && lookalike.exists());
        assert!(root.path().join("composer-1-file").exists());
        assert!(!root.path().join("staging-1.lock").exists());
        assert!(!root.path().join("staging-9.lock").exists());
    }

    /// Another running process (a second build sharing the cache, or a recycled pid) keeps every
    /// directory of its pid, and its lock file, whatever their names; once it ends they go.
    #[test]
    fn a_held_pid_survives_the_sweep_until_it_is_released() {
        let root = tempfile::tempdir().expect("a root");
        let held = dir(root.path(), "composer-1-composer-3");
        let held_edit = dir(root.path(), "outbox-edit-1-4");
        let free = dir(root.path(), "composer-2-composer-4");
        let holder = hold(root.path(), 1);

        sweep_in(root.path());
        assert!(
            held.exists() && held_edit.exists(),
            "a held pid is not swept"
        );
        assert!(root.path().join("staging-1.lock").exists());
        assert!(!free.exists());

        drop(holder);
        sweep_in(root.path());
        assert!(!held.exists() && !held_edit.exists(), "a released one is");
        assert!(
            fs::read_dir(root.path()).expect("root").next().is_none(),
            "and no lock file is left behind"
        );
    }

    /// One lock for the process, however many staging directories it names, and it stays taken.
    #[test]
    fn a_process_claims_one_lock_and_keeps_it() {
        let _alone = alone();
        let root = tempfile::tempdir().expect("a root");
        let pid = std::process::id();
        for _ in 0..3 {
            claim_in(root.path());
        }
        let lock = process_lock(root.path(), pid);
        assert!(lock.is_file());
        assert!(locked(&lock).is_none(), "the claim still holds it");
        let entries = fs::read_dir(root.path()).expect("root").count();
        assert_eq!(entries, 1, "one lock file, however many claims");
        *HELD.lock().expect("the staging lock") = None;
        assert!(locked(&lock).is_some(), "and it was this process's");
    }

    /// A lock taken on a file a sweep deleted in between protects nothing, so it does not count.
    #[test]
    fn a_lock_counts_only_while_its_path_names_the_file() {
        let root = tempfile::tempdir().expect("a root");
        let path = root.path().join("staging-7.lock");
        let file = locked(&path).expect("a lock");
        assert!(still_named(&file, &path));
        fs::remove_file(&path).expect("deleted");
        assert!(!still_named(&file, &path), "deleted");
        fs::File::create(&path).expect("a new file at the path");
        assert!(!still_named(&file, &path), "replaced");
        drop(file);
        assert!(locked(&path).is_some(), "the new file locks");
    }

    /// A claim made while a sweep holds the lock waits for it, and then holds its own.
    #[test]
    fn a_claim_outlasts_a_sweep_holding_its_lock() {
        let _alone = alone();
        let root = tempfile::tempdir().expect("a root");
        let lock = process_lock(root.path(), std::process::id());
        let sweeping = locked(&lock).expect("the sweep's hold");
        let sweep = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            fs::remove_file(&lock).expect("the sweep deletes the file");
            drop(sweeping);
        });
        claim_in(root.path());
        sweep.join().expect("the sweep");
        let mut held = HELD.lock().expect("the staging lock");
        let file = held.take().expect("the claim holds a lock");
        assert!(still_named(
            &file,
            &process_lock(root.path(), std::process::id())
        ));
    }

    #[test]
    fn the_sweep_leaves_this_processs_own_pid_alone() {
        let root = tempfile::tempdir().expect("a root");
        let own = dir(root.path(), "composer-5-a");
        let other = dir(root.path(), "composer-6-a");
        sweep_except(root.path(), 5);
        assert!(own.exists());
        assert!(!other.exists());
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
