use std::sync::{Arc, Mutex};

use engine_api::AccountId;
use mailcal_account::{
    GoogleConfig, GraphTokenSource, JmapAccountConfig, MicrosoftConfig, OAuthGrant, Secret,
    TokenSink,
};

use super::{BindingTokenSink, CredentialWrites};
use crate::{
    SharedRegistry, account_registry::AccountRegistry, credential_store::AccountCredentialStore,
};

/// A host store that records what it was asked to persist.
struct Recorder(Mutex<Vec<(String, String)>>);

impl AccountCredentialStore for Recorder {
    fn persist(
        &self,
        account_id: String,
        config_toml: String,
    ) -> Result<(), crate::CredentialStoreError> {
        self.0
            .lock()
            .expect("recorder mutex poisoned")
            .push((account_id, config_toml));
        Ok(())
    }

    fn delete(&self, _account_id: String) -> Result<(), crate::CredentialStoreError> {
        Ok(())
    }
}

fn oauth_jmap_account() -> (AccountId, SharedRegistry) {
    let config = JmapAccountConfig {
        email: "alice@example.com".to_owned(),
        base_url: "https://api.example.com".to_owned(),
        password: None,
        token: None,
        oauth: Some(OAuthGrant {
            client_id: "client-abc".to_owned(),
            client_secret: None,
            refresh_token: Secret::new("original-refresh".to_owned()),
            authorize_endpoint: "https://api.example.com/oauth/authorize".to_owned(),
            token_endpoint: "https://api.example.com/oauth/refresh".to_owned(),
            redirect_uri: "eu.allodia.mailcal://jmap-oauth".to_owned(),
            scopes: vec!["offline_access".to_owned()],
            resource: None,
            issuer: None,
            authorization_server: None,
            protected_resources: Vec::new(),
            signed_in_as: None,
        }),
        shape: mailcal_account::AccountShape::default(),
    };
    let id = config.account_id().expect("a valid account id");
    let registry = AccountRegistry::new();
    registry.register_stored(
        id.as_str(),
        crate::account_registry::OpenedAccount::jmap(config, None),
    );
    (id, registry)
}

fn sink(registry: &SharedRegistry, store: Arc<dyn AccountCredentialStore>) -> BindingTokenSink {
    BindingTokenSink {
        store: CredentialWrites::new(store, registry),
    }
}

/// The path a rotated JMAP refresh token has to survive to outlive the process. It had no
/// test at all, which is how a host that never registered its store went unnoticed until a
/// ratcheting server revoked a real account's grant.
#[expect(
    clippy::disallowed_methods,
    reason = "tokio's test macro runs the test on a runtime of its own with `block_on`"
)]
#[tokio::test]
async fn a_rotated_jmap_token_reaches_the_host_store_as_the_new_config() {
    let (id, registry) = oauth_jmap_account();
    let recorder = Arc::new(Recorder(Mutex::new(Vec::new())));
    let sink = sink(
        &registry,
        Arc::clone(&recorder) as Arc<dyn AccountCredentialStore>,
    );

    sink.refresh_token_rotated(
        &id,
        sink.store.registry().sign_in(id.as_str()),
        "rotated-refresh",
    )
    .await;

    let written = recorder.0.lock().expect("recorder mutex poisoned");
    let (account_id, toml) = written.first().expect("the store was asked to persist");
    assert_eq!(account_id, id.as_str());
    let parsed = mailcal_account::load_jmap_str(toml).expect("valid config TOML");
    assert_eq!(
        parsed.oauth.expect("an oauth grant").refresh_token.expose(),
        "rotated-refresh",
        "the persisted config must carry the NEW token, not the one it replaced",
    );
}

/// An earlier release opens the document after this one has renewed the sign-in: what is known
/// about renewals is stored elsewhere, and the token is all that moves here.
#[expect(
    clippy::disallowed_methods,
    reason = "tokio's test macro runs the test on a runtime of its own with `block_on`"
)]
#[tokio::test]
async fn a_rotation_changes_the_token_in_the_document_and_not_one_byte_more() {
    let (id, registry) = oauth_jmap_account();
    let recorder = Arc::new(Recorder(Mutex::new(Vec::new())));
    let sink = sink(
        &registry,
        Arc::clone(&recorder) as Arc<dyn AccountCredentialStore>,
    );
    let sign_in = sink.store.registry().sign_in(id.as_str());
    sink.store
        .store_account(id.as_str())
        .expect("the document as it was");
    sink.refresh_token_rotated(&id, sign_in, "rotated-refresh")
        .await;

    let written = recorder.0.lock().expect("recorder mutex poisoned");
    let [(_, before), (_, after)] = written.as_slice() else {
        panic!("two documents, not {}", written.len());
    };
    assert_eq!(before.matches("original-refresh").count(), 1);
    assert_eq!(
        *after,
        before.replace("original-refresh", "rotated-refresh")
    );
}

/// Both halves advance together: the in-memory registry, so the *rest of this session* keeps
/// refreshing from the current token, and the host store, so the *next launch* does. The
/// pair used to come apart: the registry always advanced, the store only if the host had
/// got round to registering one, which is precisely why the loss was invisible until the
/// following launch.
#[expect(
    clippy::disallowed_methods,
    reason = "tokio's test macro runs the test on a runtime of its own with `block_on`"
)]
#[tokio::test]
async fn the_registry_and_the_store_advance_together() {
    let (id, registry) = oauth_jmap_account();
    let recorder = Arc::new(Recorder(Mutex::new(Vec::new())));
    let sink = sink(
        &registry,
        Arc::clone(&recorder) as Arc<dyn AccountCredentialStore>,
    );

    sink.refresh_token_rotated(
        &id,
        sink.store.registry().sign_in(id.as_str()),
        "rotated-refresh",
    )
    .await;

    assert_eq!(
        recorder.0.lock().expect("recorder mutex poisoned").len(),
        1,
        "the host store is written on the same rotation, not a later one",
    );
    let config = registry
        .jmap_config(id.as_str())
        .expect("the account is still registered as JMAP");
    assert_eq!(
        config
            .oauth
            .as_ref()
            .expect("an oauth grant")
            .refresh_token
            .expose(),
        "rotated-refresh",
    );
}

/// All three OAuth families re-persist through the **one** host store. They had a port each,
/// with identical signatures and identical implementations in every client, and a host that
/// wired two of the three looked wired. There is one port now, and this is the check that it
/// carries every family rather than only the one that was tested.
/// A rotation rewrites the whole stored document, so everything the account's config says
/// about the account beyond its token (its pinned id, what it is used for, its links, the
/// scopes it was granted) must come through the rewrite untouched.
#[expect(
    clippy::disallowed_methods,
    reason = "tokio's test macro runs the test on a runtime of its own with `block_on`"
)]
#[tokio::test]
async fn a_rotation_keeps_everything_the_config_says_about_the_account() {
    let shape = mailcal_account::AccountShape::read(concat!(
        "id = \"pinned@graph.microsoft.com\"\n",
        "capabilities = [\"mail\"]\n",
        "[links]\n",
        "calendar = \"alice@dav:cloud.example\"\n",
    ))
    .expect("a valid shape");
    let microsoft = MicrosoftConfig {
        email: "alice@example.com".to_owned(),
        client_id: "client-abc".to_owned(),
        tenant: "common".to_owned(),
        redirect_uri: "eu.allodia.mailcal://auth".to_owned(),
        scopes: vec!["offline_access".to_owned()],
        refresh_token: Secret::new("original-refresh".to_owned()),
        granted_scopes: Some(vec!["offline_access".to_owned()]),
        affiliation: None,
        shape,
    };
    let id = microsoft.account_id().expect("a valid account id");
    let tokens = GraphTokenSource::new(&microsoft, id.clone(), None, None)
        .expect("a token source over a well-formed config");
    let registry = AccountRegistry::new();
    registry.register_stored(
        id.as_str(),
        crate::account_registry::OpenedAccount::microsoft(microsoft, tokens),
    );
    let recorder = Arc::new(Recorder(Mutex::new(Vec::new())));
    let sink = sink(
        &registry,
        Arc::clone(&recorder) as Arc<dyn AccountCredentialStore>,
    );

    sink.refresh_token_rotated(
        &id,
        sink.store.registry().sign_in(id.as_str()),
        "rotated-graph",
    )
    .await;

    let written = recorder.0.lock().expect("recorder mutex poisoned");
    let (stored_id, toml) = &written[0];
    assert_eq!(stored_id, "pinned@graph.microsoft.com");
    let reread = mailcal_account::load_microsoft_str(toml).expect("a valid config");
    assert_eq!(reread.refresh_token.expose(), "rotated-graph");
    assert_eq!(
        reread.account_id().unwrap().as_str(),
        "pinned@graph.microsoft.com"
    );
    assert_eq!(
        reread.shape.links.calendar.as_ref().map(AccountId::as_str),
        Some("alice@dav:cloud.example")
    );
    assert_eq!(
        reread.granted_scopes,
        Some(vec!["offline_access".to_owned()])
    );
}

#[expect(
    clippy::disallowed_methods,
    reason = "tokio's test macro runs the test on a runtime of its own with `block_on`"
)]
#[tokio::test]
async fn every_provider_family_re_persists_through_the_one_host_store() {
    let microsoft = MicrosoftConfig {
        email: "alice@example.com".to_owned(),
        client_id: "client-abc".to_owned(),
        tenant: "common".to_owned(),
        redirect_uri: "eu.allodia.mailcal://auth".to_owned(),
        scopes: vec!["offline_access".to_owned()],
        refresh_token: Secret::new("original-refresh".to_owned()),
        granted_scopes: None,
        affiliation: None,
        shape: mailcal_account::AccountShape::default(),
    };
    let google = GoogleConfig {
        email: "alice@example.com".to_owned(),
        client_id: "client-abc".to_owned(),
        client_secret: None,
        redirect_uri: "eu.allodia.mailcal://auth".to_owned(),
        scopes: vec!["offline_access".to_owned()],
        refresh_token: Secret::new("original-refresh".to_owned()),
        granted_scopes: None,
        affiliation: None,
        shape: mailcal_account::AccountShape::default(),
    };
    let microsoft_id = microsoft.account_id().expect("a valid account id");
    let google_id = google.account_id().expect("a valid account id");
    let tokens = GraphTokenSource::new(&microsoft, microsoft_id.clone(), None, None)
        .expect("a token source over a well-formed config");
    let registry = AccountRegistry::new();
    registry.register_stored(
        microsoft_id.as_str(),
        crate::account_registry::OpenedAccount::microsoft(microsoft, Arc::clone(&tokens)),
    );
    registry.register_stored(
        google_id.as_str(),
        crate::account_registry::OpenedAccount::google(google, tokens),
    );
    let recorder = Arc::new(Recorder(Mutex::new(Vec::new())));
    let sink = sink(
        &registry,
        Arc::clone(&recorder) as Arc<dyn AccountCredentialStore>,
    );

    sink.refresh_token_rotated(
        &microsoft_id,
        sink.store.registry().sign_in(microsoft_id.as_str()),
        "rotated-graph",
    )
    .await;
    sink.refresh_token_rotated(
        &google_id,
        sink.store.registry().sign_in(google_id.as_str()),
        "rotated-google",
    )
    .await;

    let written = recorder.0.lock().expect("recorder mutex poisoned");
    let ids: Vec<&str> = written.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(
        ids,
        vec![microsoft_id.as_str(), google_id.as_str()],
        "both families reached the same store, in the order they rotated",
    );
    assert!(
        written[0].1.contains("rotated-graph"),
        "the Microsoft config carries its new token",
    );
    assert!(
        written[1].1.contains("rotated-google"),
        "the Google config carries its new token",
    );
}

/// A JMAP account authenticated with a pasted secret has no grant to rotate; the sink must
/// leave it alone rather than writing a config with an `oauth` section it never had.
#[expect(
    clippy::disallowed_methods,
    reason = "tokio's test macro runs the test on a runtime of its own with `block_on`"
)]
#[tokio::test]
async fn a_stored_secret_jmap_account_is_left_untouched() {
    let config = JmapAccountConfig {
        email: "alice@example.com".to_owned(),
        base_url: "https://api.example.com".to_owned(),
        password: Some(Secret::new("app-password".to_owned())),
        token: None,
        oauth: None,
        shape: mailcal_account::AccountShape::default(),
    };
    let id = config.account_id().expect("a valid account id");
    let registry = AccountRegistry::new();
    registry.register_stored(
        id.as_str(),
        crate::account_registry::OpenedAccount::jmap(config, None),
    );
    let recorder = Arc::new(Recorder(Mutex::new(Vec::new())));
    let sink = sink(
        &registry,
        Arc::clone(&recorder) as Arc<dyn AccountCredentialStore>,
    );

    sink.refresh_token_rotated(
        &id,
        sink.store.registry().sign_in(id.as_str()),
        "rotated-refresh",
    )
    .await;

    assert!(
        recorder
            .0
            .lock()
            .expect("recorder mutex poisoned")
            .is_empty(),
        "nothing to rotate, so nothing to persist",
    );
}

/// A shared store signs in with its parent's grant, so the parent's refusals are its own; an
/// account with a password has no grant, and is asked about at the first refusal.
#[test]
fn a_shared_store_follows_its_parents_grant_and_a_password_is_asked_about_at_once() {
    let (id, registry) = oauth_jmap_account();
    let parent = id.as_str();
    registry.set_shared_store(
        parent,
        mailcal_account::SharedStoreChoice {
            handle: engine_api::SharedAccountId::try_from("f").unwrap(),
            name: "Support".to_owned(),
            address: None,
            holds: mailcal_account::SharedUses::of(mailcal_account::SharedUse::Mail),
        },
        true,
    );
    let store = registry.shared_children(parent).remove(0).id;
    for id in [parent, store.as_str()] {
        let grant = registry.grant_of(id).expect("a grant");
        assert_eq!(
            (grant.account.as_str(), grant.standing),
            (parent, mailcal_account::GrantStanding::Renews)
        );
    }
    assert!(!registry.note_server_refusal(parent));
    assert!(!registry.note_server_refusal(store.as_str()));

    let config = JmapAccountConfig {
        email: "bob@example.com".to_owned(),
        base_url: "https://api.example.com".to_owned(),
        password: Some(Secret::new("pw".to_owned())),
        token: None,
        oauth: None,
        shape: mailcal_account::AccountShape::default(),
    };
    let bob = config.account_id().unwrap();
    registry.register_stored(
        bob.as_str(),
        crate::account_registry::OpenedAccount::jmap(config, None),
    );
    assert_eq!(registry.grant_of(bob.as_str()), None);
    assert!(registry.note_server_refusal(bob.as_str()));
}

/// What becomes of a sign-in the account does not have, one being tried or one replaced since,
/// says nothing about the one it has; and a renewal nobody waited for is no news.
#[test]
fn only_what_becomes_of_the_sign_in_an_account_has_is_news() {
    use crate::account_registry::grants::GrantNews::{Over, Renewed};
    let (id, registry) = oauth_jmap_account();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let hears = Arc::clone(&heard);
    registry.on_grant_news(Box::new(move |_, news| hears.lock().unwrap().push(news)));
    let other = mailcal_account::SignInNumber::next();
    registry.note_sign_in_needed(&id, other);
    registry.note_grant_renewed(&id, other, true);
    assert!(heard.lock().unwrap().is_empty());

    let own = registry.sign_in(id.as_str());
    registry.note_sign_in_needed(&id, own);
    registry.note_grant_renewed(&id, own, true);
    registry.note_grant_renewed(&id, own, false);
    assert_eq!(*heard.lock().unwrap(), [Over, Renewed]);
}
