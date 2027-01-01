//! A stored record and a process that is killed while it writes one (docs/credential-record.md,
//! "What a host provides"), on the keyring file a Flatpak or Snap keeps. Only the key differs from
//! theirs, which is derived from what the portal hands out. Elsewhere the desktop's keyring does
//! the writing.

use std::{
    env, fs,
    io::{Read, Write},
    os::unix::process::ExitStatusExt,
    path::Path,
    process::{Command, Stdio},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use oo7::{
    Key, Keyring, Secret,
    file::{Keyring as FileKeyring, UnlockedKeyring},
};
use tokio::sync::RwLock;

use super::KeyringItems;
use crate::secrets::SecretStore;

const RUNS: u32 = 5;
const KILLS: u32 = 12;
/// The longest a child may live, whatever the keyring does.
const CHILD_LIMIT: Duration = Duration::from_secs(20);
/// Set for a child only: the keyring file, and the number of its first write.
const CHILD_FILE: &str = "MAILCAL_TEST_KILL_FILE";
const CHILD_NEXT: &str = "MAILCAL_TEST_KILL_NEXT";

/// A different value for every write, at the size of a record with a long access token.
fn value(write: u32) -> String {
    format!("{write:08}").repeat(512)
}

/// The store on the keyring file at `path`. Its key is given, since an unoptimised build takes over
/// a second to derive one, at every opening.
fn store_at(path: &Path) -> SecretStore {
    let runtime = crate::host_runtime::shared().expect("a host runtime");
    let file = runtime
        .block_on(UnlockedKeyring::load_with_key(path, Key::new(vec![7; 16])))
        .expect("open the keyring file");
    let file = Arc::new(RwLock::new(Some(FileKeyring::Unlocked(file))));
    SecretStore::over(KeyringItems {
        runtime,
        keyring: Keyring::File(file, Secret::blob("unused")),
        namespace: None,
    })
}

/// Runs 0 to 3 replace a stored record beside another account's, until they are killed; run 4
/// saves the first one of all. Each has a keyring file of its own, so they go side by side.
#[test]
fn a_kill_during_a_write_leaves_a_whole_record() {
    if let Some(path) = env::var_os(CHILD_FILE) {
        write_until_killed(Path::new(&path));
    }
    let reached_the_file: usize = thread::scope(|scope| {
        let runs: Vec<_> = (0..RUNS)
            .map(|run| scope.spawn(move || kill_writers(run)))
            .collect();
        let reached = runs.into_iter().map(|run| run.join().expect("a run"));
        reached.sum()
    });
    assert!(
        reached_the_file > 0,
        "no kill landed while the file was written"
    );
}

/// The child: one mark on stderr before each write and one after it.
fn write_until_killed(path: &Path) -> ! {
    thread::spawn(|| {
        thread::sleep(CHILD_LIMIT);
        std::process::exit(1);
    });
    let mark = |mark: &[u8]| std::io::stderr().write_all(mark).expect("mark a write");
    let next = env::var(CHILD_NEXT).expect("a first write");
    let mut write = next.parse().expect("a number");
    let first_save = !path.exists();
    let store = store_at(path);
    loop {
        mark(b"<");
        store.save("record", &value(write)).expect("save");
        mark(b">");
        if first_save {
            thread::sleep(2 * CHILD_LIMIT);
        }
        write += 1;
    }
}

/// Starts a child, kills it `delay` after its first write began, and returns its marks.
fn kill_a_writer(path: &Path, next: u32, delay: Duration) -> Vec<u8> {
    let (_, module) = module_path!().split_once("::").expect("a crate name");
    let mut child = Command::new(env::current_exe().expect("this test binary"))
        .args(["--exact", "--nocapture"])
        .arg(format!(
            "{module}::a_kill_during_a_write_leaves_a_whole_record"
        ))
        .env(CHILD_FILE, path)
        .env(CHILD_NEXT, next.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start a writer");
    let mut pipe = child.stderr.take().expect("its marks");
    let mut marks = vec![0];
    // Ends at the latest when the child does, which closes the pipe.
    pipe.read_exact(&mut marks).expect("a write that began");
    thread::sleep(delay);
    child.kill().expect("kill the writer");
    pipe.read_to_end(&mut marks).expect("the other marks");
    let status = child.wait().expect("the writer's end");
    assert!(
        status.signal() == Some(libc::SIGKILL) && marks.iter().all(|mark| b"<>".contains(mark)),
        "the writer ended by itself, {status}: {}",
        String::from_utf8_lossy(&marks)
    );
    marks
}

/// Returns how many kills landed while the file was being written or just after.
fn kill_writers(run: u32) -> usize {
    let first_save = run == RUNS - 1;
    // Beside this binary, so on a disk: in memory the file's part of a write is over at once.
    let binary = env::current_exe().expect("this test binary");
    let scratch = tempfile::tempdir_in(binary.parent().expect("its directory")).expect("a scratch");
    let path = scratch.path().join("default.keyring");
    let store = store_at(&path);
    if !first_save {
        store.save("other", "other").expect("save the other one");
    }
    store.save("record", &value(0)).expect("save the record");
    let begun = Instant::now();
    store.save("record", &value(0)).expect("save it again");
    let one_save = begun.elapsed();
    drop(store);
    let stored_after = |write: Option<u32>| -> Vec<String> {
        let other = (!first_save).then(|| "other".to_owned());
        other.into_iter().chain(write.map(value)).collect()
    };
    let (mut next, mut old, mut new, mut between) = (1, 0, 0, 0);

    for kill in 0..KILLS {
        if first_save && path.exists() {
            fs::remove_file(&path).expect("start without a keyring");
        }
        let delay = one_save * (kill * RUNS + run) * 3 / (KILLS * RUNS * 2);
        let marks = kill_a_writer(&path, next, delay);

        // An odd count is a kill inside a write.
        let writes = u32::try_from(marks.len().div_ceil(2)).expect("a small count");
        let last = next + writes - 1;
        let before = stored_after((!first_save).then(|| last - 1));
        let after = stored_after(Some(last));
        let stored = store_at(&path).load().expect("a readable keyring");
        assert_eq!(stored.problems, [] as [String; 0], "run {run}, kill {kill}");
        let is_new = stored.configs == after;
        // No `assert_eq`: it would print kilobytes.
        if marks.len().is_multiple_of(2) {
            assert!(is_new, "run {run}, kill {kill}: a finished write is lost");
            between += 1;
        } else {
            let whole = is_new || stored.configs == before;
            assert!(whole, "run {run}, kill {kill}: neither the old nor the new");
            *(if is_new { &mut new } else { &mut old }) += 1;
        }
        next = if is_new { last + 1 } else { last };
    }
    // A write cut off before its rename leaves its temporary file.
    let files = fs::read_dir(scratch.path()).expect("the directory");
    let cut_off = files.count() - usize::from(path.exists());
    println!(
        "{KILLS} kills, a save takes {one_save:?}, first save {first_save}: inside a write \
         {old} old, {new} new ({cut_off} before the rename); between writes {between}"
    );
    cut_off + new
}
