use serde_json::json;
use tempfile::TempDir;

use super::*;

fn account(name: &str) -> AccountId {
    AccountId::try_from(format!("{name}@example.com@imap.example.com").as_str()).expect("an id")
}

fn token(text: &str) -> Secret {
    Secret::new(text)
}

/// State with a member of its own per `at`, so that two are told apart.
fn sent(at: u64) -> RefreshState {
    let members = json!({ "sending": { "tries": 1, "last": at } });
    RefreshState::of(members.as_object().expect("an object"))
}

fn nothing() -> RefreshState {
    RefreshState::default()
}

/// The states of `dir`, as a new process finds them.
fn restarted(dir: &TempDir) -> RefreshStates {
    RefreshStates {
        path: file(dir),
        writers: Mutex::default(),
    }
}

fn file(dir: &TempDir) -> PathBuf {
    dir.path().join(FILE_NAME)
}

/// States in which `alice` is known to have sent the token `a`, and their directory.
fn one_known() -> (TempDir, RefreshStates, SignInNumber) {
    let dir = TempDir::new().expect("a directory");
    let states = restarted(&dir);
    let sign_in = SignInNumber::next();
    states.keep(&account("alice"), sign_in);
    states
        .store(&account("alice"), sign_in, &token("a"), sent(1))
        .expect("stored");
    (dir, states, sign_in)
}

#[test]
fn what_is_stored_is_known_after_a_restart() {
    let (dir, ..) = one_known();
    let states = restarted(&dir);
    assert_eq!(states.known(&account("alice"), &token("a")), sent(1));
    assert_eq!(states.known(&account("bob"), &token("a")), nothing());
}

#[test]
fn an_installation_without_the_file_knows_nothing_and_writes_none_to_find_out() {
    let dir = TempDir::new().expect("a directory");
    let states = restarted(&dir);
    assert_eq!(states.known(&account("alice"), &token("a")), nothing());
    states.forget(&account("alice")).expect("nothing to write");
    assert!(!file(&dir).exists());
}

#[test]
fn an_entry_says_nothing_about_another_token() {
    let (dir, states, sign_in) = one_known();
    assert_eq!(
        restarted(&dir).known(&account("alice"), &token("b")),
        nothing()
    );
    // And goes with the next write, one that has nothing to say included.
    states
        .store(&account("alice"), sign_in, &token("b"), nothing())
        .expect("stored");
    assert_eq!(states.known(&account("alice"), &token("a")), nothing());
}

#[test]
fn a_file_cut_short_or_damaged_says_nothing_and_is_replaced() {
    let (dir, states, sign_in) = one_known();
    let whole = fs::read_to_string(file(&dir)).expect("the file");
    for damaged in [&whole[..whole.len() / 2], "", "[]", "{\"\":1}"] {
        fs::write(file(&dir), damaged).expect("written");
        assert_eq!(states.known(&account("alice"), &token("a")), nothing());
    }
    states
        .store(&account("alice"), sign_in, &token("a"), sent(2))
        .expect("stored");
    assert_eq!(states.known(&account("alice"), &token("a")), sent(2));
}

/// A process killed between writing the new file and renaming it, at any length of that write.
#[test]
fn a_file_written_and_not_renamed_leaves_the_old_one_whole() {
    let (dir, states, sign_in) = one_known();
    let before = fs::read(file(&dir)).expect("the file");
    let mut beside = file(&dir).into_os_string();
    beside.push(".saving");
    for left in ["", "{\"alice", "{}"] {
        fs::write(&beside, left).expect("written");
        assert_eq!(fs::read(file(&dir)).expect("the file"), before);
        assert_eq!(
            restarted(&dir).known(&account("alice"), &token("a")),
            sent(1)
        );
    }
    states
        .store(&account("alice"), sign_in, &token("a"), sent(2))
        .expect("what was left behind is in nobody's way");
    assert_eq!(
        restarted(&dir).known(&account("alice"), &token("a")),
        sent(2)
    );
}

#[test]
fn a_write_that_fails_is_an_error() {
    let dir = TempDir::new().expect("a directory");
    // Nothing is renamed over a directory that holds something.
    fs::create_dir_all(file(&dir).join("in the way")).expect("a directory");
    let states = restarted(&dir);
    let sign_in = SignInNumber::next();
    states.keep(&account("alice"), sign_in);
    for state in [
        sent(1),
        RefreshState::of(json!({"notice": true}).as_object().unwrap()),
    ] {
        states
            .store(&account("alice"), sign_in, &token("a"), state)
            .expect_err("not stored");
    }
    assert_eq!(states.known(&account("alice"), &token("a")), nothing());
}

#[test]
fn removing_an_account_removes_its_entry_for_good() {
    let (dir, states, sign_in) = one_known();
    states.forget(&account("alice")).expect("removed");
    // A renewal that was under way ends now.
    states
        .store(&account("alice"), sign_in, &token("a"), sent(2))
        .expect("ignored");
    let left = fs::read_to_string(file(&dir)).expect("the file");
    assert_eq!(left, "{}");
}

#[test]
fn a_new_sign_in_removes_the_entry_and_the_old_one_writes_no_more() {
    let (dir, states, old) = one_known();
    let new = SignInNumber::next();
    states.signed_in(&account("alice"), new).expect("removed");
    assert_eq!(states.known(&account("alice"), &token("a")), nothing());

    states
        .store(&account("alice"), new, &token("b"), sent(2))
        .expect("stored");
    states
        .store(&account("alice"), old, &token("a"), sent(3))
        .expect("ignored");
    assert_eq!(
        restarted(&dir).known(&account("alice"), &token("b")),
        sent(2)
    );
}

/// A sign-in that may still fail must not cost the one in use what is known about it.
#[test]
fn a_sign_in_that_is_only_tried_changes_nothing() {
    let (_dir, states, _) = one_known();
    states
        .store(
            &account("alice"),
            SignInNumber::next(),
            &token("b"),
            sent(2),
        )
        .expect("ignored");
    assert_eq!(states.known(&account("alice"), &token("a")), sent(1));
}

#[test]
fn only_what_describes_the_refresh_token_is_stored() {
    let record = json!({
        "v": 1, "generation": 2, "refresh_token": "s3cret", "access_token": "s3cret",
        "obtained_at": 1, "expires_at": 2, "access_refused": true, "host_data": "s3cret",
        "sending": { "tries": 1, "last": 3 }, "refusals": { "count": 1, "first": 4, "last": 4 },
        "recovered_at": 5, "not_before": 6, "failing_since": 7, "notice": true,
        "asked": true,
        "later": "s3cret",
    });
    let state = RefreshState::of(record.as_object().expect("an object"));
    let dir = TempDir::new().expect("a directory");
    let states = restarted(&dir);
    let sign_in = SignInNumber::next();
    states.keep(&account("alice"), sign_in);
    states
        .store(&account("alice"), sign_in, &token("s3cret"), state)
        .expect("stored");

    let text = fs::read_to_string(file(&dir)).expect("the file");
    assert!(!text.contains("s3cret"), "{text}");
    let stored: Value = serde_json::from_str(&text).expect("JSON");
    let entry = &stored[account("alice").as_str()];
    let mut names: Vec<_> = entry["state"].as_object().expect("state").keys().collect();
    // Another crate in the build may have a JSON object keep the order it was written in.
    names.sort_unstable();
    let mut expected = STORED.to_vec();
    expected.sort_unstable();
    assert_eq!(names, expected);
    assert_eq!(entry["token_sha256"].as_str().map(str::len), Some(64));
}

#[test]
fn every_core_over_one_directory_has_the_same_owner() {
    let dir = TempDir::new().expect("a directory");
    let inside = dir.path().join("not there yet");
    let first = RefreshStates::of(&inside);
    assert!(Arc::ptr_eq(&first, &RefreshStates::of(&inside.join("."))));
    assert!(!Arc::ptr_eq(&first, &RefreshStates::of(dir.path())));
}

#[test]
fn accounts_written_at_once_do_not_undo_each_other() {
    let dir = TempDir::new().expect("a directory");
    let names: Vec<String> = (0..8).map(|n| format!("alice{n}")).collect();
    std::thread::scope(|scope| {
        for name in &names {
            scope.spawn(|| {
                let states = RefreshStates::of(dir.path());
                let sign_in = SignInNumber::next();
                states.keep(&account(name), sign_in);
                for at in 1..=5 {
                    states
                        .store(&account(name), sign_in, &token(name), sent(at))
                        .expect("stored");
                }
            });
        }
    });
    for name in &names {
        assert_eq!(restarted(&dir).known(&account(name), &token(name)), sent(5));
    }
}
