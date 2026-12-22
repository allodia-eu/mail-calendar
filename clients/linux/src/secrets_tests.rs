use std::sync::{Arc, Mutex};

use super::{ItemName, SecretItems, SecretStore};
use crate::secret_encoding;

/// One call a fake keyring can be made to refuse, as a locked or crashed one does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Call {
    ReadIndex,
    ReadAccount(&'static str),
    WriteIndex,
    WriteAccount,
    List,
}

#[derive(Default)]
struct State {
    /// In the order they were made, the index as `None`.
    items: Vec<(Option<String>, Vec<u8>)>,
    refused: Vec<Call>,
}

/// A keyring in memory, shared with the store over it.
#[derive(Clone, Default)]
struct FakeItems(Arc<Mutex<State>>);

fn key(name: ItemName<'_>) -> Option<String> {
    match name {
        ItemName::Index => None,
        ItemName::Account(id) => Some(id.to_owned()),
    }
}

impl FakeItems {
    fn refuse(&self, calls: &[Call]) {
        self.0.lock().expect("state").refused = calls.to_vec();
    }

    fn put(&self, name: ItemName<'_>, value: &[u8]) {
        let mut state = self.0.lock().expect("state");
        let name = key(name);
        match state.items.iter_mut().find(|(stored, _)| *stored == name) {
            Some((_, stored)) => *stored = value.to_vec(),
            None => state.items.push((name, value.to_vec())),
        }
    }

    fn lose(&self, name: ItemName<'_>) {
        let name = key(name);
        let mut state = self.0.lock().expect("state");
        state.items.retain(|(stored, _)| *stored != name);
    }

    fn raw(&self, name: ItemName<'_>) -> Option<Vec<u8>> {
        let name = key(name);
        let state = self.0.lock().expect("state");
        state
            .items
            .iter()
            .find(|(stored, _)| *stored == name)
            .map(|(_, value)| value.clone())
    }

    fn index(&self) -> Vec<String> {
        super::decode_index(self.raw(ItemName::Index).expect("an index")).expect("a list")
    }

    fn answers(&self, call: impl Fn(&Call) -> bool) -> Result<(), String> {
        let refused = self.0.lock().expect("state").refused.iter().any(call);
        if refused {
            Err(LOCKED.to_owned())
        } else {
            Ok(())
        }
    }
}

const LOCKED: &str = "the keyring is locked";

impl SecretItems for FakeItems {
    fn read(&self, name: ItemName<'_>) -> Result<Option<Vec<u8>>, String> {
        self.answers(|call| match (call, name) {
            (Call::ReadIndex, ItemName::Index) => true,
            (Call::ReadAccount(refused), ItemName::Account(id)) => *refused == id,
            _ => false,
        })?;
        Ok(self.raw(name))
    }

    fn write(&self, name: ItemName<'_>, value: &[u8]) -> Result<(), String> {
        self.answers(|call| match name {
            ItemName::Index => *call == Call::WriteIndex,
            ItemName::Account(_) => *call == Call::WriteAccount,
        })?;
        self.put(name, value);
        Ok(())
    }

    fn delete(&self, name: ItemName<'_>) -> Result<(), String> {
        self.lose(name);
        Ok(())
    }

    fn account_ids(&self) -> Result<Vec<String>, String> {
        self.answers(|call| *call == Call::List)?;
        let state = self.0.lock().expect("state");
        Ok(state
            .items
            .iter()
            .filter_map(|(name, _)| name.clone())
            .collect())
    }
}

/// Three accounts, added in the order `a`, `b`, `c`.
fn three() -> (FakeItems, SecretStore) {
    let items = FakeItems::default();
    let store = SecretStore::over(items.clone());
    for id in ["a", "b", "c"] {
        store.save(id, &format!("config-{id}")).expect("save");
    }
    (items, store)
}

const ALL: [&str; 3] = ["config-a", "config-b", "config-c"];
const NONE: [String; 0] = [];
const GRANT: &str = "[allodia]\nemail = \"a@example.test\"\nrefresh_token = \"t\"\n";

#[test]
fn nothing_stored_is_an_empty_list() {
    let stored = SecretStore::over(FakeItems::default())
        .load()
        .expect("an empty keyring answers");
    assert_eq!(stored.configs, NONE);
    assert!(!stored.keeps_unread);
}

/// The core purges what it holds for an account it is not given, unless it is told that one could
/// not be read. The index may name fewer accounts than there are, so one is always told of.
#[test]
fn a_keyring_that_cannot_list_its_accounts_gives_those_the_index_names_and_one_unread() {
    let (items, store) = three();
    items.refuse(&[Call::List]);
    let stored = store.load().expect("the accounts themselves can be read");
    assert_eq!(stored.configs, ["config-a", "config-b", "config-c", ""]);
    assert!(stored.keeps_unread);
    assert_eq!(stored.problems.len(), 1, "the log says what happened");

    // The refused one is the reason the list failed, and is told of once.
    items.refuse(&[Call::List, Call::ReadAccount("b")]);
    let stored = store.load().expect("the others can be read");
    assert_eq!(stored.configs, ["config-a", "", "config-c"]);
}

#[test]
fn a_keyring_that_cannot_list_its_accounts_and_gives_none_is_an_error() {
    let (items, store) = three();
    items.refuse(&[Call::List, Call::ReadIndex]);
    assert_eq!(store.load().expect_err("not an answer"), LOCKED);
    items.refuse(&[Call::List]);
    items.lose(ItemName::Index);
    assert_eq!(store.load().expect_err("not an answer"), LOCKED);

    // What is not listed may be a mail account, so what the core keeps for itself is no answer.
    let items = FakeItems::default();
    let store = SecretStore::over(items.clone());
    store.save("allodia-account", GRANT).expect("save");
    items.refuse(&[Call::List]);
    assert_eq!(store.load().expect_err("not an answer"), LOCKED);
}

#[test]
fn an_index_that_cannot_be_read_costs_the_order_and_no_account() {
    let (items, store) = three();
    items.refuse(&[Call::ReadIndex]);
    let stored = store.load().expect("the accounts are all there");
    assert_eq!(stored.configs, ALL);
    assert_eq!(stored.problems.len(), 1, "the log says what happened");
}

#[test]
fn a_damaged_index_costs_the_order_and_no_account() {
    let (items, store) = three();
    for damaged in [&b"base64:not base64!"[..], b"not json", b"\xff"] {
        items.put(ItemName::Index, damaged);
        let stored = store.load().expect("the accounts are all there");
        assert_eq!(stored.configs, ALL);
        assert_eq!(stored.problems.len(), 1, "the log says what happened");
    }
}

#[test]
fn a_lost_index_loses_no_account() {
    let (items, store) = three();
    items.lose(ItemName::Index);
    assert_eq!(store.configs().expect("configs"), ALL);

    // Nor does the next account added, which writes the index anew.
    store.save("d", "config-d").expect("save");
    assert_eq!(items.index(), ["a", "b", "c", "d"]);
}

#[test]
fn an_index_cut_short_is_completed_from_the_items() {
    let (items, store) = three();
    items.put(ItemName::Index, br#"["c"]"#);
    assert_eq!(
        store.configs().expect("configs"),
        ["config-c", "config-a", "config-b"]
    );
}

/// A rotated token must land whatever the index does: the one it replaces is already spent.
#[test]
fn a_rotation_while_the_index_cannot_be_read_keeps_the_token_and_every_account() {
    let (items, store) = three();
    items.refuse(&[Call::ReadIndex]);
    store.save("b", "rotated").expect("the token is stored");
    items.refuse(&[Call::List]);
    store.save("c", "rotated").expect("the token is stored");
    items.refuse(&[]);
    assert_eq!(items.index(), ["a", "b", "c"]);
    assert_eq!(
        store.configs().expect("configs"),
        ["config-a", "rotated", "rotated"]
    );
}

#[test]
fn an_account_whose_index_entry_cannot_be_written_is_stored_all_the_same() {
    let (items, store) = three();
    for (refused, id) in [(Call::ReadIndex, "d"), (Call::WriteIndex, "e")] {
        items.refuse(&[refused]);
        store.save(id, id).expect("the account is stored");
        items.refuse(&[]);
        assert_eq!(
            items.index(),
            ["a", "b", "c"],
            "an index was written from a read that failed"
        );
    }
    assert_eq!(
        store.configs().expect("configs"),
        ["config-a", "config-b", "config-c", "d", "e"]
    );
}

/// While the keyring cannot list them, an account the index does not name is not found.
#[test]
fn an_account_added_while_the_keyring_cannot_list_them_is_named_in_the_index() {
    let (items, store) = three();
    items.refuse(&[Call::List]);
    store.save("d", "config-d").expect("the account is stored");
    assert_eq!(items.index(), ["a", "b", "c", "d"]);
    store.remove("a").expect("the account is gone");
    assert_eq!(items.index(), ["b", "c", "d"]);
}

#[test]
fn an_add_whose_item_is_refused_is_an_error() {
    let (items, store) = three();
    items.refuse(&[Call::WriteAccount]);
    assert_eq!(store.save("d", "config-d").expect_err("refused"), LOCKED);
    assert_eq!(store.configs().expect("configs"), ALL);
}

#[test]
fn a_removal_while_the_index_cannot_be_read_removes_that_account_alone() {
    let (items, store) = three();
    items.refuse(&[Call::ReadIndex]);
    store.remove("b").expect("the account is gone");
    items.refuse(&[]);
    assert_eq!(
        items.index(),
        ["a", "b", "c"],
        "an index was written from a read that failed"
    );
    assert_eq!(store.configs().expect("configs"), ["config-a", "config-c"]);
}

/// The core leaves an empty config out and says that a stored account could not be read
/// (docs/notices.md, `AccountsSkipped`), which a missing entry would never raise.
#[test]
fn one_account_that_cannot_be_read_is_handed_on_as_unreadable() {
    let (items, store) = three();
    items.refuse(&[Call::ReadAccount("b")]);
    let stored = store.load().expect("the others still load");
    assert_eq!(stored.configs, ["config-a", "", "config-c"]);
    assert_eq!(stored.cut_short, NONE, "it may be read at the next launch");
    assert!(
        stored.keeps_unread,
        "a launch with no other is not a first run"
    );
}

/// An app opened on nothing but the account it could not read would be an empty mailbox. What the
/// core keeps under a reserved id is no mail account.
#[test]
fn a_keyring_that_gives_up_no_mail_account_is_an_error() {
    let (items, store) = three();
    store.save("allodia-account", GRANT).expect("save");
    items.refuse(&["a", "b", "c"].map(Call::ReadAccount));
    assert_eq!(store.load().expect_err("not an answer"), LOCKED);
}

#[test]
fn a_store_holding_no_mail_account_is_a_first_run() {
    let items = FakeItems::default();
    let store = SecretStore::over(items.clone());
    store.save("allodia-account", GRANT).expect("save");
    assert!(!store.load().expect("load").keeps_unread);

    // Nor does the core's own entry stop the launch by staying refused, or by being damaged.
    items.refuse(&[Call::ReadAccount("allodia-account")]);
    let stored = store.load().expect("no mail account was refused");
    assert_eq!(stored.configs, [""]);
    assert!(!stored.keeps_unread);
    items.refuse(&[]);
    items.put(ItemName::Account("allodia-account"), b"base64:not base64!");
    assert!(!store.load().expect("load").keeps_unread);
}

/// What reaches the keyring is one line, and an item stored before that still loads.
#[test]
fn a_multi_line_config_reaches_the_keyring_as_one_line() {
    let config = "capabilities = [\"mail\"]\n\n[imap]\nhost = \"imap.example.test\"\n";
    let legacy = "[jmap]\nemail = \"old@example.test\"\n";
    let items = FakeItems::default();
    let store = SecretStore::over(items.clone());
    store.save("new", config).expect("save");
    items.put(ItemName::Index, br#"["legacy","new"]"#);
    items.put(ItemName::Account("legacy"), legacy.as_bytes());

    let raw = items.raw(ItemName::Account("new")).expect("the new item");
    assert!(!raw.contains(&b'\n'), "the stored config spans lines");
    assert_eq!(raw, secret_encoding::encode(config.as_bytes()));

    assert_eq!(
        store.configs().expect("configs"),
        [legacy.to_owned(), config.to_owned()]
    );
}

/// One damaged item reaches the core as stored, for it to leave out alone; the rest still load.
#[test]
fn one_damaged_account_never_takes_the_others_with_it() {
    let config = "capabilities = [\"mail\"]\n\n[imap]\nhost = \"imap.example.test\"\n";
    let items = FakeItems::default();
    let store = SecretStore::over(items.clone());
    store.save("damaged", "placeholder\n").expect("save");
    store.save("intact", config).expect("save");
    items.put(ItemName::Account("damaged"), b"base64:not base64!");

    let stored = store.load().expect("one damaged item still loads the rest");

    assert_eq!(stored.configs, [String::new(), config.to_owned()]);
    assert!(
        stored.cut_short.is_empty(),
        "a damaged value is not one cut short"
    );
}

/// A config the plain-text keyring cut to its first line is reported once and then removed.
#[test]
fn an_account_cut_short_is_reported_then_removed_with_its_index_entry() {
    let config = "capabilities = [\"mail\"]\n\n[imap]\nhost = \"imap.example.test\"\n";
    let items = FakeItems::default();
    let store = SecretStore::over(items.clone());
    store.save("cut", "placeholder\n").expect("save");
    store.save("whole", config).expect("save");
    items.put(ItemName::Account("cut"), b"capabilities = [\"mail\"]");

    let stored = store.load().expect("load");
    assert_eq!(
        stored.configs.len(),
        2,
        "the core still sees it, to report it"
    );
    assert_eq!(stored.cut_short, ["cut".to_owned()]);

    store.forget_cut_short(&stored.cut_short).expect("forget");
    let after = store.load().expect("load again");
    assert_eq!(after.configs, [config.to_owned()]);
    assert_eq!(after.cut_short, [] as [String; 0]);
    assert_eq!(items.index(), ["whole".to_owned()]);
}
