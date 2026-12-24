//! Multi-account lifecycle: adding, removing, and taking cheap handles to the accounts the
//! app drives over the shared engine.
//!
//! Split out of `lib.rs` to keep it under the size limit; an `impl App` block reusing the
//! runtime's fields. The `Arc`'d account handles let a caller clone one out under the read
//! guard and drop the guard before any network `.await`, so a long provider round-trip never
//! stalls a concurrent `add_account`.

use std::{sync::Arc, time::Instant};

use engine_api::{AccountId, ContactsProvider, EmailAddress, MeetingService, Provider};
use mailcal_viewmodel::AccountRow;

use crate::{App, Surface, form_factor::FormFactor, scope::Scope};

#[path = "account_gc.rs"]
mod gc;

/// How much history a newly added account syncs.
///
/// Deeper on a desktop than on a phone: a first sync is the longest wait the app asks for and
/// the largest thing it writes, and neither cost lands the same way on mains power and a disk
/// with room as it does on a battery and storage bought by the gigabyte
/// ([`FormFactor`](crate::form_factor::FormFactor)). The user moves it either way afterwards;
/// this is only where the slider starts.
fn new_account_sync_depth_months() -> u16 {
    FormFactor::current().default_sync_depth_months()
}

/// One configured account the app drives, all over the shared engine.
pub struct Account<P> {
    /// The account's id (scopes everything in the shared engine store).
    pub id: AccountId,
    /// The mail providers: one per folder the account listed when it connected where mail syncs
    /// per folder (IMAP, Graph), one for the whole account otherwise (JMAP, Gmail).
    ///
    /// Shared so that [`App::replace_uses`] can give the account a new calendar and address book
    /// around the mailbox it already has.
    pub providers: Arc<[P]>,
    /// The calendar provider, if the account is used for calendars: one serves every calendar
    /// of the sign-in.
    pub calendar_provider: Option<P>,
    /// The contact providers: one per address book for CardDAV (source-bound adapters),
    /// exactly one for JMAP (account-global), empty when the account has no contacts.
    ///
    /// Concretely boxed rather than `Vec<P>` because a contacts adapter is a **different**
    /// trait object: `ContactsProvider` is a subtrait of `Provider`, and the two boxes are
    /// distinct types. Making the whole `App` generic over a second parameter to express
    /// that would ripple through every call site for no gain, nothing here needs the
    /// contacts adapter to be the same concrete type as the mail one.
    pub contact_providers: Vec<Box<dyn ContactsProvider>>,
    /// The service the account makes video meetings through for an event on any calendar, while
    /// it is used for them and its provider makes them (`docs/conferencing.md` rule 14).
    pub meetings: Option<Arc<dyn MeetingService>>,
    /// The from-address this account sends as.
    pub identity: EmailAddress,
    /// Whether the account is used for mail. An account used for its calendar or contacts alone
    /// stays out of every mail surface: the folder pane, the account switcher, the sync
    /// settings and the From picker.
    pub uses_mail: bool,
    /// Whether the account has been dialled. `false` for the placeholder a launch lists before
    /// its dial lands, whose calendar is unknown rather than empty; an account with no provider
    /// of some kind after its dial simply has none.
    pub dialled: bool,
}

/// Which of an account's calendar and contacts a dial could not reach because the server did not
/// answer, as opposed to answering with a refusal or a start it says is gone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Unanswered {
    /// The calendar's server did not answer.
    pub calendar: bool,
    /// The address book's server did not answer.
    pub contacts: bool,
}

/// What [`App::replace_uses`] did with a redial of an account's calendar and contacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsesReplaced {
    /// The account has the redial's calendar and contacts.
    Replaced,
    /// The redial could not reach a use the account has working, so it keeps what it had.
    Kept,
    /// The account was removed during the redial.
    Gone,
}

impl<P> core::fmt::Debug for Account<P> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // The providers may hold sensitive connection handles; show only the identity.
        f.debug_struct("Account")
            .field("id", &self.id)
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

impl<P: Provider> App<P> {
    /// Adds an already-connected `account` at runtime, syncs just it, then rebuilds the
    /// snapshot so its mail appears. The host connects the providers off the runtime (the
    /// IMAP login blocks) and hands them here.
    pub async fn add_account(&self, account: Account<P>) {
        let id = account.id.clone();
        let replaced = self.install_account(account).await;
        self.refresh_calendar_accounts().await;
        if !replaced {
            self.set_account_sync_depth(id.as_str(), new_account_sync_depth_months())
                .await;
        }
        if replaced {
            let _ = self.engine.clear_mail_cursors(&id).await;
        }
        let start = Instant::now();
        self.sync_account(&id).await;
        self.rebuild_snapshot().await;
        log::info!(
            "add_account: synced + rebuilt in {}ms",
            start.elapsed().as_millis(),
        );
        self.observer.surface_changed(Surface::Settings);
    }

    /// Registers an account and refreshes the snapshot so it appears in the switcher
    /// **immediately**, WITHOUT syncing it: the caller drives the (possibly slow) first
    /// sync separately, e.g. in the background via [`refresh_account`](Self::refresh_account).
    /// Used for a provider whose initial sync is large (a Microsoft mailbox), so account
    /// creation isn't blocked on downloading everything.
    pub async fn add_account_deferred(&self, account: Account<P>) {
        self.install_account(account).await;
        self.refresh_calendar_accounts().await;
        self.rebuild_snapshot().await;
        self.observer.surface_changed(Surface::Settings);
    }

    /// Puts `account` into the switcher; replacing an existing entry **in place**, else appending
    /// , and reports whether it replaced one.
    ///
    /// The position is the contract. Account ids are unique here, so re-adding one (a reconnect, a
    /// credential change) replaces its providers rather than duplicating it; what it must not do is
    /// move it. Every client renders `account_rows` verbatim, and an interactive launch replaces
    /// *every* account as its background dial lands; three at a time, so in network-latency order.
    /// Removing and re-appending therefore re-sorted the whole switcher once per account on every
    /// boot, visibly, for as long as the slowest dial took.
    ///
    /// A genuinely new account appends, which is the order the host's secure store already keeps:
    /// an ordered account index that appends on first add and leaves every existing entry where
    /// it is.
    async fn install_account(&self, account: Account<P>) -> bool {
        let mut accounts = self.accounts.write().await;
        // After the new connection is in, so a question put to the old one is not kept.
        self.forget_calendar_users(&account.id);
        let id = account.id.clone();
        let at = accounts.iter().position(|existing| existing.id == id);
        let replaced = if let Some(at) = at {
            accounts[at] = Arc::new(account);
            true
        } else {
            accounts.push(Arc::new(account));
            false
        };
        drop(accounts);
        // Settings → Rules, once open, asks an account that connected; its reply is read.
        self.rules_account_changed(&id);
        self.labels_account_changed(&id);
        self.automatic_replies_account_changed(&id);
        replaced
    }

    /// Gives the live account `account.id` the calendar and contact providers `account` carries,
    /// keeping the mail providers it already has.
    ///
    /// For a retry of a calendar or address book that failed beside a working mailbox, and for
    /// the daily redial of ones that work: the mailbox is connected, so nothing about it is
    /// replaced, synced or watched again. Nothing is synced here either; the caller refreshes
    /// the calendar and contacts it reconnected. A redial whose server did not answer
    /// (`unanswered`) for a use the live account has working installs nothing, because an outage
    /// says nothing about the servers and a working connection is not traded for none.
    pub async fn replace_uses(&self, account: Account<P>, unanswered: Unanswered) -> UsesReplaced {
        let account_id = account.id.clone();
        let mut accounts = self.accounts.write().await;
        let Some(at) = accounts
            .iter()
            .position(|existing| existing.id == account.id)
        else {
            return UsesReplaced::Gone;
        };
        let live = &accounts[at];
        if (unanswered.calendar && live.calendar_provider.is_some())
            || (unanswered.contacts && !live.contact_providers.is_empty())
        {
            return UsesReplaced::Kept;
        }
        self.forget_calendar_users(&account.id);
        accounts[at] = Arc::new(Account {
            providers: Arc::clone(&accounts[at].providers),
            ..account
        });
        drop(accounts);
        self.rules_account_changed(&account_id);
        self.labels_account_changed(&account_id);
        self.automatic_replies_account_changed(&account_id);
        self.refresh_calendar_accounts().await;
        self.observer.surface_changed(Surface::Settings);
        UsesReplaced::Replaced
    }

    /// Registers a newly-added user account without syncing, then gives it the product default
    /// three-month depth before its first background sync starts. One that was set up already has
    /// a new sign-in from here on.
    pub async fn add_new_account_deferred(&self, account: Account<P>) {
        let id = account.id.clone();
        // Before the account's first snapshot, which would otherwise call its list empty while
        // the download that fills it is still to start.
        self.note_first_download(&id, true);
        self.add_account_deferred(account).await;
        self.clear_signin_expired(&id);
        self.set_account_sync_depth(id.as_str(), new_account_sync_depth_months())
            .await;
    }

    /// Removes the account `id` at runtime: drops it from the switcher, clears it as the
    /// selected account (falling back to the unified "all inboxes") and forgets its cached
    /// messages and optimistic hints, forgets its engine data, then rebuilds the snapshot so its
    /// mail disappears. The host stops the account's background sync and deletes its stored
    /// credential from the OS secure store separately (the bindings layer orchestrates both),
    /// then calls [`Self::reclaim_removed_account_space`]. A no-op if no such account is
    /// configured.
    pub async fn remove_account(&self, id: &AccountId) {
        self.note_first_download(id, false);
        {
            let mut accounts = self.accounts.write().await;
            accounts.retain(|existing| existing.id != *id);
        }
        self.refresh_calendar_accounts().await;
        {
            let mut scope = self.scope.lock().expect("scope mutex poisoned");
            if scope.names(id) {
                *scope = Scope::AllInboxes;
            }
        }
        // Drop the account's per-account bookkeeping so a later re-add starts clean.
        let acct = id.as_str();
        self.remove_sync_settings(acct);
        // Including its calendar decisions (colour overrides, hidden calendars); otherwise a
        // re-add inherits a colour the user thought removal had cleared, and never gets the
        // fresh distinct-hue default.
        self.calendar_prefs
            .lock()
            .expect("calendar-prefs mutex poisoned")
            .remove_account(acct);
        // …and its signature assignment, for the same reason: a re-add must not inherit a pointer
        // to a signature the user may have deleted meanwhile (docs/signatures.md).
        self.remove_account_signature(acct);
        // …and the style it drafted in and the replies it sent from a draft (docs/ai.md).
        self.forget_account_writing_assistant(acct);
        // …and the name it sent under: a re-added id must not inherit a name the user chose
        // for a different mailbox, and the name is what recipients see.
        self.remove_account_sender_name(acct);
        // …and the names and colours kept on this device for its labels (docs/labels.md).
        self.forget_account_labels(acct);
        // …and its alias list: that set decides which iTIP `ATTENDEE` line is "me"
        // (docs/invitations.md), so an inherited one would not merely linger; it could make
        // somebody else's invitation on a re-added id read as an RSVP owed by this account.
        self.remove_account_aliases(acct);
        // …and its standing "yes, email the organiser for me" choice, which is permission to send
        // mail as the user and must not be inherited by a re-added id (docs/invitations.md).
        self.remove_reply_fallback(acct);
        // …and whether its folder tree was shut, so a re-add opens showing its folders rather
        // than inheriting a collapse nobody remembers making (docs/folder-pane.md).
        self.remove_account_expansion(acct);
        // …and whether its address books were shut in the contacts pane (docs/contacts-pane.md).
        self.remove_account_contact_group(acct);
        // …and what its server said of its mail rules and its automatic reply.
        self.forget_rules_account(id);
        self.forget_labels_account(id);
        self.forget_automatic_replies_account(id);
        self.pending_removals
            .lock()
            .expect("pending-removals mutex poisoned")
            .retain(|(a, _), _| a != acct);
        self.attempted_folders
            .lock()
            .expect("attempted-folders mutex poisoned")
            .retain(|(a, _)| a != acct);
        self.synced_folders
            .lock()
            .expect("synced-folders mutex poisoned")
            .retain(|(a, _)| a != acct);
        // …and the bodies its server refused, so a re-added id asks for them again.
        self.prefetching.forget(id);
        self.inbox_keys
            .lock()
            .expect("inbox-key mutex poisoned")
            .remove(acct);
        // Clear any outage badge/detail for the removed account, so its connection-issues banner
        // entry doesn't linger forever: only a reachable re-sync would otherwise remove it, which
        // a removed account never gets (leaving a "can't connect: removed@…" banner until restart).
        self.set_account_reachable(id, true);
        // Likewise clear any calendar-reauth prompt, so removing a scope-missing account also
        // dismisses its "reconnect for calendar" banner.
        self.clear_calendar_reauth_required(id);
        // …and any mail write/send re-consent prompt, for the same reason.
        self.clear_mail_reauth_required(id);
        // …and any expired-sign-in prompt: removing the account *is* one way to resolve it, and
        // only a successful sync would otherwise retract it, which a removed account never gets.
        self.clear_signin_expired(id);
        // …and a server it could reach only over plaintext.
        self.clear_insecure_server(id);
        // …and whatever its calendar or contacts last failed with, or its server last said.
        self.note_use_problems(id, crate::UseProblems::default());
        self.forget_calendar_users(id);
        // …and drop it from the MCP exposure list, so an account later re-added under the same
        // id does not silently inherit an exposure the user granted to a different mailbox.
        self.forget_mcp_account(acct);
        self.invalidate_list_cache(id);
        if self.engine.forget_account(id).await.is_err() {
            log::warn!("remove_account: engine forget failed");
        }
        self.folder_counts.mail_cleared(Some(id));
        self.rebuild_snapshot().await;
        self.observer.surface_changed(Surface::Settings);
    }

    /// Reclaims what [`Self::remove_account`] freed. Forgetting an account drops its rows but
    /// not the raw sources it cached: those are named by a content hash a *different* account's
    /// copy may still share, so no row delete can free them. Removing an account is the largest
    /// bulk removal there is, so this sweeps the ones the account was the last to name, then
    /// compacts the store.
    ///
    /// A step of its own because the compaction rewrites the whole store, which takes seconds
    /// on a large one, and no part of the removal should wait behind it.
    pub async fn reclaim_removed_account_space(&self) {
        self.reclaim_freed_space("remove-account").await;
    }

    /// Renders the mailbox-list snapshot from the **already-persisted** store, without
    /// syncing: so a host can show cached mail the instant it boots, before the background
    /// sync runs. The store survives across launches, so on a returning user this paints the
    /// last-synced inbox immediately; the host then dispatches
    /// [`Intent::RefreshMail`](crate::Intent::RefreshMail), which syncs in the background and
    /// re-renders. Avoids the blank list while a full re-snapshot downloads. A no-op-shaped
    /// first run (empty store) simply renders an empty list.
    pub async fn prime_snapshot(&self) {
        self.rebuild_snapshot().await;
    }

    /// Signals [`Surface::OtherDevices`]: a pass over the person's other devices started or
    /// ended, which the binding layer runs and this layer does not see.
    pub fn other_devices_changed(&self) {
        self.observer.surface_changed(Surface::OtherDevices);
    }

    /// Signals [`Surface::AccountPage`]: what runs on an account's page moved, which the binding
    /// layer runs and this layer does not see.
    pub fn account_page_changed(&self) {
        self.observer.surface_changed(Surface::AccountPage);
    }

    /// Signals [`Surface::Allodia`]: the Allodia account's card moved, which the binding layer
    /// keeps and this layer does not see.
    pub fn allodia_changed(&self) {
        self.observer.surface_changed(Surface::Allodia);
    }

    /// Signals [`Surface::Settings`] after a change to what an account is used for or links to,
    /// which the binding layer stores and this layer does not see.
    pub fn accounts_changed(&self) {
        self.observer.surface_changed(Surface::Settings);
    }

    /// Every account's id, mail or not, in the order the host stored them. Never waits on the
    /// account list's lock, so a UI thread may ask it.
    pub fn account_ids(&self) -> Vec<AccountId> {
        self.accounts.ids()
    }

    /// Holds the account list as a change to it would, until `until` ends: for the tests that a
    /// screen read on a UI thread never waits on it.
    #[doc(hidden)]
    pub async fn hold_account_list<T>(&self, until: impl Future<Output = T>) -> T {
        let _held = self.accounts.write().await;
        until.await
    }

    /// A cheap clone of one account's handle, taken under the read guard and returned so
    /// the caller can use it **after the guard is dropped**; keeping no lock held across a
    /// network `.await`. `None` if no account has that id.
    pub(crate) async fn account_handle(&self, id: &AccountId) -> Option<Arc<Account<P>>> {
        self.accounts
            .read()
            .await
            .iter()
            .find(|account| &account.id == id)
            .map(Arc::clone)
    }

    /// The account's position in the stored list, for the diagnostic log.
    ///
    /// **Stable across passes, which a per-pass ordinal is not.** A pass over every account
    /// numbered them as it went, so a single-account pass: a watch, an on-demand open, an
    /// account just added; always called itself `a0`, and a log with several accounts in it
    /// could not say which one a line belonged to. Position is what the sidebar shows in the
    /// same order, so `a2` in the log is the third account on screen.
    ///
    /// An address can never appear in a log line (`docs/logging.md`), which is what rules out
    /// the obvious alternative. `usize::MAX` for an account that is no longer stored: a sync
    /// finishing just after a removal, which is rare and better labelled oddly than dropped.
    pub(crate) async fn account_ordinal(&self, id: &AccountId) -> usize {
        self.accounts
            .read()
            .await
            .iter()
            .position(|account| &account.id == id)
            .unwrap_or(usize::MAX)
    }

    /// Cheap clones of every account handle, for the same reason as [`Self::account_handle`]
    /// ; iterate and do network I/O over these with the read guard already released.
    pub(crate) async fn account_handles(&self) -> Vec<Arc<Account<P>>> {
        self.accounts.read().await.iter().map(Arc::clone).collect()
    }

    /// Every account's address by id, whatever it is used for: what a notice names an account by
    /// (`docs/notices.md`), since a person reads an address and never an id.
    pub async fn account_addresses(&self) -> std::collections::HashMap<String, String> {
        self.accounts
            .read()
            .await
            .iter()
            .map(|account| {
                (
                    account.id.as_str().to_owned(),
                    account.identity.email.clone(),
                )
            })
            .collect()
    }

    /// The sidebar switcher rows (id + email) for every account used for mail, in the order the
    /// host stored them; see `install_account` for what holds that order across a reconnect. An
    /// account used for its calendar or contacts alone has no mailbox to switch to.
    pub(crate) async fn account_rows(&self) -> Vec<AccountRow> {
        self.accounts
            .read()
            .await
            .iter()
            .filter(|account| account.uses_mail)
            .map(|account| AccountRow {
                id: account.id.as_str().to_owned(),
                email: account.identity.email.clone(),
                name: self.sender_name(account.id.as_str()).unwrap_or_default(),
                expanded: self.account_expanded(account.id.as_str()),
            })
            .collect()
    }
}

#[path = "account_list.rs"]
mod list;
pub(crate) use list::{AccountList, MeetingAccount};

#[path = "account_domains.rs"]
mod domains;

#[path = "calendar_users.rs"]
mod calendar_users;

#[path = "shared_stores.rs"]
mod shared_stores;
pub use shared_stores::{SharedStoreLookup, SharedStoreOffer};

#[cfg(test)]
#[path = "tests_mail_surfaces.rs"]
mod mail_surfaces_tests;

#[cfg(test)]
#[path = "accounts_replace_uses_tests.rs"]
mod replace_uses_tests;
