use std::{fs, io, path::Path, sync::Arc};

use mailcal_bindings::AccountCredentialStore;
use oo7::{Keyring, Secret, dbus, zbus};
use tokio::runtime::Builder;

use super::{
    ACCOUNT_KIND, APPLICATION, ItemName, KeyringError, KeyringItems, SecretItems, block_on_runtime,
    is_no_keyring, may_hold_accounts_after,
};
use crate::secrets::{SecretSink, SecretStore};

#[path = "secret_kill_tests.rs"]
mod kill_tests;

/// A keyring path in a directory of the test's own, removed when the returned guard drops.
fn scratch_keyring() -> (tempfile::TempDir, std::path::PathBuf) {
    let directory = tempfile::tempdir().expect("create secure-store scratch directory");
    let path = directory.path().join("accounts.keyring");
    (directory, path)
}

fn file_items(path: &Path, key: &[u8], namespace: Option<&str>) -> KeyringItems {
    let runtime = crate::host_runtime::shared().expect("a host runtime");
    let keyring = runtime
        .block_on(Keyring::sandboxed_with_path(
            path,
            Secret::from(key.to_vec()),
        ))
        .expect("open encrypted file backend");
    KeyringItems {
        runtime,
        keyring,
        namespace: namespace.map(str::to_owned),
    }
}

fn file_store(path: &Path, key: &[u8]) -> SecretStore {
    SecretStore::over(file_items(path, key, None))
}

fn namespaced_file_store(path: &Path, key: &[u8], namespace: Option<&str>) -> SecretStore {
    SecretStore::over(file_items(path, key, namespace))
}

#[test]
fn account_items_are_scoped_by_application_kind_and_id() {
    let (_scratch, path) = scratch_keyring();
    let items = file_items(&path, b"attribute-key", None);
    let attributes = items.attributes(ItemName::Account("alice@example.test@imap.example.test"));

    assert_eq!(attributes["application"], APPLICATION);
    assert_eq!(attributes["kind"], ACCOUNT_KIND);
    assert_eq!(
        attributes["account"],
        "alice@example.test@imap.example.test"
    );
    assert!(!items.attributes(ItemName::Index).contains_key("account"));
}

/// The real store must keep writing and reading exactly the attributes it always has.
///
/// Every item already in a developer's or a user's keyring was written without a `namespace`,
/// so tagging the real store with one: even a default like `"default"`: would match none of
/// them on the next launch, and every account would appear to have vanished.
#[test]
fn the_real_store_tags_nothing_so_it_still_finds_what_is_already_stored() {
    let (_scratch, path) = scratch_keyring();
    let items = file_items(&path, b"real-key", None);

    assert!(
        !items
            .attributes(ItemName::Account("someone"))
            .contains_key("namespace")
    );
    assert!(!items.attributes(ItemName::Index).contains_key("namespace"));
}

/// A debug namespace and the real accounts cannot see each other, in either direction.
///
/// This is what lets a harness sign-in survive a relaunch: before it, those launches were
/// handed a store that refused every write, so signing in while testing never stuck.
///
/// Each step reopens the keyring rather than holding two stores at once; the file backend
/// refuses a write when the file changed under a handle it already had, which is an artefact
/// of testing without a Secret Service daemon rather than anything the app can hit.
#[test]
fn a_dev_namespace_and_the_real_accounts_never_see_each_other() {
    let (_scratch, path) = scratch_keyring();
    let key = b"shared-keyring-key";
    let real = "[allodia]\nemail = \"real@example.test\"\nrefresh_token = \"real\"\n";
    let harness = "[allodia]\nemail = \"harness@example.test\"\nrefresh_token = \"dev\"\n";

    file_store(&path, key)
        .save("allodia-account", real)
        .expect("write the real entry");
    namespaced_file_store(&path, key, Some("dev"))
        .save("allodia-account", harness)
        .expect("write the dev entry");

    // One account id, two items, each store seeing only its own.
    assert_eq!(
        file_store(&path, key).configs().expect("real configs"),
        vec![real.to_owned()]
    );
    assert_eq!(
        namespaced_file_store(&path, key, Some("dev"))
            .configs()
            .expect("dev configs"),
        vec![harness.to_owned()]
    );

    // And erasing one leaves the other alone, which a shared index would not.
    namespaced_file_store(&path, key, Some("dev"))
        .remove("allodia-account")
        .expect("remove the dev entry");
    assert_eq!(
        namespaced_file_store(&path, key, Some("dev"))
            .configs()
            .expect("dev configs"),
        [] as [String; 0]
    );
    assert_eq!(
        file_store(&path, key).configs().expect("real configs"),
        vec![real.to_owned()],
        "signing out of the harness must not touch the developer's own accounts"
    );
}

/// The two sets again, with the debug items written first: a search for the real ones finds the
/// debug ones too, so whichever the keyring returns first must not decide whose they are.
#[test]
fn a_debug_namespace_written_first_is_not_taken_for_the_real_accounts() {
    let (_scratch, path) = scratch_keyring();
    let key = b"debug-first-key";
    namespaced_file_store(&path, key, Some("dev"))
        .save("harness", "dev")
        .expect("write the dev entry");
    assert_eq!(
        file_items(&path, key, None).account_ids().expect("ids").ids,
        [] as [String; 0]
    );
    assert_eq!(
        file_store(&path, key).configs().expect("real configs"),
        [] as [String; 0]
    );

    file_store(&path, key)
        .save("real", "config")
        .expect("write the real entry");
    assert_eq!(
        file_store(&path, key).configs().expect("real configs"),
        ["config"]
    );
    assert_eq!(
        file_items(&path, key, Some("dev"))
            .account_ids()
            .expect("dev ids")
            .ids,
        ["harness"]
    );
}

/// The keyring lists the accounts it holds without the index, which is what lets a lost index be
/// completed from them.
#[test]
fn a_keyring_without_its_index_still_loads_every_account() {
    let (_scratch, path) = scratch_keyring();
    let key = b"lost-index-key";
    let store = file_store(&path, key);
    store.save("first", "config-1").expect("save");
    store.save("second", "config-2").expect("save");
    drop(store);
    file_items(&path, key, None)
        .delete(ItemName::Index)
        .expect("lose the index");

    let mut configs = file_store(&path, key).configs().expect("configs");
    // The file backend keeps whole seconds, so two accounts of one second have no order.
    configs.sort();
    assert_eq!(configs, ["config-1", "config-2"]);
}

/// Stores `accounts` and then `damaged` in the keyring file at `path`, and damages the last.
fn store_and_damage(path: &Path, key: &[u8], accounts: &[(&str, &str)], damaged: &str) {
    let store = file_store(path, key);
    for (id, config) in accounts {
        store.save(id, config).expect("save");
    }
    let before = fs::read(path).map_or(0, |bytes| bytes.len());
    let long = "x".repeat(4000 + 2 * before);
    store.save(damaged, &long).expect("save");
    drop(store);
    let mut bytes = fs::read(path).expect("keyring file");
    assert!(bytes.len() > before + long.len());
    // The longest item by far holds the middle of the file, wherever the others lie.
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    fs::write(path, bytes).expect("damage the keyring file");
}

/// The file backend opens every item it finds, so one it cannot open fails a whole search. The
/// others still load, and the one is told of.
#[test]
fn an_item_damaged_in_the_keyring_file_costs_that_account_alone() {
    let (_scratch, path) = scratch_keyring();
    let key = b"damaged-item-key";
    let others = [("first", "config-1"), ("third", "config-3")];
    store_and_damage(&path, key, &others, "second");
    assert_eq!(
        file_store(&path, key).configs().expect("configs"),
        ["config-1", "config-3", ""]
    );

    let store = file_store(&path, key);
    store.save("second", "again").expect("sign in again");
    let mut configs = file_store(&path, key).configs().expect("configs");
    configs.sort();
    assert_eq!(configs, ["again", "config-1", "config-3"]);
}

#[test]
fn an_item_damaged_in_the_keyring_file_can_be_removed() {
    let (_scratch, path) = scratch_keyring();
    let key = b"damaged-item-key";
    store_and_damage(&path, key, &[("first", "config-1")], "second");
    file_store(&path, key).remove("second").expect("remove");
    assert_eq!(
        file_store(&path, key).configs().expect("configs"),
        ["config-1"]
    );
}

/// The core still holds what it kept for the other one, which it purges once nothing tells of it.
#[test]
fn replacing_a_damaged_item_leaves_another_damaged_one_reported() {
    let (_scratch, path) = scratch_keyring();
    let key = b"damaged-items-key";
    let others = [("first", "config-1"), ("third", "config-3")];
    store_and_damage(&path, key, &others, "second");
    store_and_damage(&path, key, &[], "fourth");
    file_store(&path, key)
        .save("second", "again")
        .expect("save");
    let configs = file_store(&path, key).configs().expect("configs");
    assert_eq!(configs, ["config-1", "config-3", "again", ""]);
}

/// The keyring opened and gave up its content, so asking again mends nothing.
#[test]
fn an_only_account_damaged_in_the_keyring_file_is_no_refusal() {
    let (_scratch, path) = scratch_keyring();
    let key = b"only-damaged-key";
    store_and_damage(&path, key, &[], "only");
    assert_eq!(file_store(&path, key).configs().expect("an answer"), [""]);
}

/// Only an answer that there is no keyring counts, never a keyring that failed to answer.
#[test]
fn a_keyring_that_is_not_there_is_told_from_one_that_does_not_open() {
    let bus = |error: zbus::fdo::Error| dbus::Error::from(error);
    let io = |kind: io::ErrorKind| {
        dbus::Error::ZBus(zbus::Error::InputOutput(Arc::new(io::Error::from(kind))))
    };
    for absent in [
        bus(zbus::fdo::Error::ServiceUnknown("no service".to_owned())),
        bus(zbus::fdo::Error::NameHasNoOwner("no owner".to_owned())),
        io(io::ErrorKind::NotFound),
        io(io::ErrorKind::ConnectionRefused),
        dbus::Error::Dismissed,
    ] {
        assert!(is_no_keyring(&oo7::Error::from(absent)));
    }
    for silent in [
        bus(zbus::fdo::Error::TimedOut("too long".to_owned())),
        bus(zbus::fdo::Error::SpawnFailed("crashed".to_owned())),
        bus(zbus::fdo::Error::AccessDenied("refused".to_owned())),
        io(io::ErrorKind::TimedOut),
        dbus::Error::Service(dbus::ServiceError::IsLocked("locked".to_owned())),
    ] {
        assert!(!is_no_keyring(&oo7::Error::from(silent)));
    }
    assert!(!is_no_keyring(&oo7::Error::from(
        oo7::file::Error::IncorrectSecret
    )));
}

/// The keyring's prompt is one answer of `oo7`'s; a locked keyring that raised none, one that is
/// not there and the portal's own refusals are others.
#[test]
fn only_a_dismissed_prompt_is_a_person_who_declined() {
    let dismissed = KeyringError::from(oo7::Error::from(dbus::Error::Dismissed));
    assert!(matches!(dismissed, KeyringError::Declined(reason) if reason.contains("dismissed")));

    let cancelled = ashpd::Error::Response(ashpd::desktop::ResponseError::Cancelled);
    for other in [
        dbus::Error::Service(dbus::ServiceError::IsLocked("locked".to_owned())).into(),
        dbus::Error::from(zbus::fdo::Error::ServiceUnknown("no service".to_owned())).into(),
        dbus::Error::from(zbus::fdo::Error::AccessDenied("refused".to_owned())).into(),
        dbus::Error::Deleted.into(),
        dbus::Error::NotFound("login".to_owned()).into(),
        oo7::file::Error::Locked.into(),
        oo7::file::Error::from(cancelled).into(),
    ] {
        let other: oo7::Error = other;
        let words = other.to_string();
        assert_eq!(KeyringError::from(other), KeyringError::Failed(words));
    }
}

/// Inside a sandbox the first write makes the file, so it says whether anything was stored,
/// whatever the desktop answers.
#[test]
fn inside_a_sandbox_the_keyring_file_says_whether_accounts_are_stored() {
    let dismissed = oo7::Error::from(dbus::Error::Dismissed);
    let no_portal = oo7::Error::from(dbus::Error::from(zbus::fdo::Error::ServiceUnknown(
        "no service".to_owned(),
    )));
    let refused = oo7::Error::from(oo7::file::Error::from(ashpd::Error::NoResponse));
    for error in [&dismissed, &no_portal, &refused] {
        assert!(may_hold_accounts_after(error, Some(true)), "{error}");
        assert!(!may_hold_accounts_after(error, Some(false)), "{error}");
    }
    assert!(!may_hold_accounts_after(&no_portal, None));
    assert!(may_hold_accounts_after(&refused, None));
}

#[test]
fn a_keyring_says_whether_it_may_hold_accounts() {
    let (_scratch, path) = scratch_keyring();
    let items = file_items(&path, b"empty-key", None);
    assert!(!items.may_hold_accounts());
    items
        .write(ItemName::Account("a"), b"config")
        .expect("write");
    assert!(items.may_hold_accounts());
}

#[test]
fn credential_rotation_can_persist_from_inside_the_core_runtime() {
    let secret_runtime = Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("secret runtime");
    let core_runtime = Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("core runtime");

    let persisted = core_runtime.block_on(async {
        block_on_runtime(&secret_runtime, async { "persisted" }).expect("nested block")
    });

    assert_eq!(persisted, "persisted");
}

#[test]
fn encrypted_store_replaces_then_deletes_the_account_credential_and_index() {
    let (_scratch, path) = scratch_keyring();
    let key = [0x5a; 64];
    let store = Arc::new(file_store(&path, &key));
    let sink = SecretSink::new(Arc::clone(&store));

    sink.persist("first".to_owned(), "secret-v1".to_owned())
        .expect("save first credential");
    sink.persist("second".to_owned(), "secret-two".to_owned())
        .expect("save second credential");
    sink.persist("first".to_owned(), "secret-v2".to_owned())
        .expect("replace first credential");
    assert_eq!(
        store.configs().expect("read account index"),
        ["secret-v2", "secret-two"],
        "replacement keeps one ordered index entry and exposes only the new secret",
    );
    let encrypted = fs::read(&path).expect("read encrypted keyring file");
    assert!(
        !encrypted
            .windows("secret-v2".len())
            .any(|bytes| bytes == b"secret-v2")
    );

    sink.delete("first".to_owned())
        .expect("delete first credential");
    assert_eq!(
        store.configs().expect("read index after delete"),
        ["secret-two"]
    );
    drop(sink);
    drop(store);

    let reopened = file_store(&path, &key);
    assert_eq!(
        reopened.configs().expect("reopen persisted keyring"),
        ["secret-two"],
        "the removed credential does not return on a cold open",
    );
}
