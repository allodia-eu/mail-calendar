//! Gated live check that a shared mailbox's contacts open through the **product** path: the
//! address check through the account's own contacts provider, then
//! `connect_graph_contact_providers` bound to the store, a card made there through the editor's
//! draft builder, and none of it in the account's own contacts.
//!
//! It **skips** unless `MS_REFRESH_TOKEN`, `MS_CLIENT_ID`, `MS_TEST_ADDRESS` and
//! `MS_SHARED_MAILBOX` are set. The token must be a work account's, with
//! `Contacts.ReadWrite.Shared`, and the mailbox one shared with it; neither address is ever
//! written here. It **writes**: one contact in the shared mailbox's default folder, deleted again.
//! ```sh
//! T=<engine checkout>/tools/graph-oauth/.local/tokens-m365.json
//! MS_TEST_ADDRESS=<the account's own address> MS_SHARED_MAILBOX=<a mailbox shared with it> \
//! MS_SCOPES="offline_access User.Read Contacts.ReadWrite Contacts.ReadWrite.Shared" \
//! MS_CLIENT_ID=$(python3 -c "import json;print(json.load(open('$T'))['client_id'])") \
//! MS_REFRESH_TOKEN=$(python3 -c "import json;print(json.load(open('$T'))['refresh_token'])") \
//!   cargo test -p mailcal-account --test live -- live_graph_shared_contacts:: --nocapture
//! ```

use engine_core::{
    ids::{AccountId, SharedAccountId},
    sync::{SearchDomain, SyncScope, SyncUpdate},
};
use engine_provider::{ContactSourceSync, ContactsProvider};
use mailcal_account::{
    ContactEdit, CredentialOrigin, GraphTokenSource, build_contact_draft,
    connect_graph_contact_providers,
};

use super::live_graph_contacts::config;

async fn card_ids(provider: &dyn ContactsProvider, account: &AccountId) -> Vec<String> {
    let ContactSourceSync::Available { sync, .. } = provider
        .sync_contacts(account, None)
        .await
        .expect("contacts sync")
    else {
        panic!("a personal folder is never unavailable");
    };
    let SyncUpdate::Snapshot { objects, .. } = sync.update else {
        panic!("a first pass is a snapshot");
    };
    objects
        .into_iter()
        .map(|card| card.id.as_str().to_owned())
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_a_shared_mailboxs_contacts_open_under_its_own_address() {
    let shared = std::env::var("MS_SHARED_MAILBOX")
        .ok()
        .filter(|value| !value.is_empty());
    let (Some(config), Some(shared)) = (config(), shared) else {
        eprintln!(
            "skipping live_a_shared_mailboxs_contacts_open_under_its_own_address: \
             MS_REFRESH_TOKEN / MS_CLIENT_ID / MS_TEST_ADDRESS / MS_SHARED_MAILBOX unset"
        );
        return;
    };
    let account: AccountId = config.account_id().expect("account id");
    let tokens = GraphTokenSource::new(&config, account.clone(), None, CredentialOrigin::Stored)
        .expect("token source");

    let own = connect_graph_contact_providers(&account, tokens.clone(), false, None)
        .await
        .expect("the account's own contacts connect");
    let store = own[0]
        .resolve_shared_account(&shared)
        .await
        .expect("the shared mailbox's contacts resolve");
    assert!(store.domains.contains(SearchDomain::Contacts));
    let handle: SharedAccountId = store.handle;

    // Colleagues chosen, yet the store binds its folders alone: the directory is the account's.
    let theirs = connect_graph_contact_providers(&account, tokens, true, Some(&handle))
        .await
        .expect("the shared mailbox's contacts connect");
    assert!(
        theirs.iter().all(|provider| matches!(
            provider.contact_scope(&account),
            SyncScope::GraphContacts { .. }
        )),
        "no directory under a shared store"
    );
    let first = &theirs[0];
    let destination = first.contact_destination().expect("a create target");

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock after the epoch")
        .as_nanos();
    let typed = ContactEdit {
        given_name: "Livetest".to_owned(),
        surname: format!("Shared{stamp}"),
        emails: vec![format!("live-shared-{stamp}@example.com")],
        ..ContactEdit::default()
    };
    let draft = build_contact_draft(destination.address_book, &format!("live-{stamp}"), &typed)
        .expect("a valid draft");
    let receipt = first
        .create_contact(&account, &draft)
        .await
        .expect("create in the shared mailbox");

    // Collected rather than asserted in place, so a failure still reaches the delete.
    let in_theirs = card_ids(first.as_ref(), &account).await;
    let in_own = card_ids(own[0].as_ref(), &account).await;
    let stored = first.fetch_contact(&account, &receipt.contact).await;
    if let Ok(card) = &stored {
        first.delete_contact(&account, card).await.expect("delete");
    }

    let id = receipt.contact.as_str().to_owned();
    assert!(in_theirs.contains(&id), "the card is the shared mailbox's");
    assert!(!in_own.contains(&id), "and not the account's own");
    assert_eq!(ContactEdit::from_card(&stored.expect("fetch")), typed);
    assert!(
        !card_ids(first.as_ref(), &account).await.contains(&id),
        "deleted again"
    );
}
