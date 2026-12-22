//! Intent dispatch and the read-side snapshot pulls on [`MailcalApp`]: the fire-and-forget
//! `dispatch`, the per-surface snapshot getters a host reads after an observer signal, the
//! non-fatal connect-diagnostics accessors, and `reset`. Split out of `lib.rs` to keep each
//! file under the 500-line limit; the object is defined in `lib.rs`, and UniFFI collects these
//! exported methods crate-wide.

use std::sync::Arc;

use engine_api::AccountId;
use mailcal_app::{CompositionId, Intent as AppIntent, ReaderId as AppReaderId, RefreshHold};

use crate::{
    AccountProvider, CalendarSnapshot, CalendarWriteStatus, ComposeOpening, ConnectionInfo,
    ContactWriteStatus, Intent, MailboxListSnapshot, MailcalApp, QuoteSettings, ReadingSnapshot,
    RefreshSurface, SendStatus, SyncProgressSnapshot, TimeZoneSnapshot,
    composer_file_list::staged_files,
};

#[uniffi::export]
impl MailcalApp {
    /// Handles a host intent. Fire-and-forget: the work is scheduled on the internal
    /// runtime and the observer fires on completion.
    pub fn dispatch(&self, intent: Intent) {
        self.dispatch_with(intent, None);
    }

    /// A refresh someone asked for, from the control they pressed: the same as dispatching the
    /// matching refresh intent, and the surface's refresh is reported running
    /// (`SyncProgressSnapshot::requested_refresh`) until its pass and any re-dial it started have
    /// ended. A plain `dispatch` of a refresh intent, which a client makes on its own account
    /// (launch, coming back, entering a tab), reports nothing. A press while that surface's
    /// refresh is still running starts nothing.
    pub fn request_refresh(&self, surface: RefreshSurface) {
        let Some(hold) = self.app.begin_requested_refresh(surface.into()) else {
            return;
        };
        let intent = match surface {
            RefreshSurface::Mail => Intent::RefreshMail,
            RefreshSurface::Calendar => Intent::RefreshCalendar,
            RefreshSurface::Contacts => Intent::RefreshContacts,
        };
        self.dispatch_with(intent, Some(hold));
    }
}

impl MailcalApp {
    fn dispatch_with(&self, intent: Intent, hold: Option<RefreshHold>) {
        // A user-driven refresh, and coming back online, are the natural moments to re-dial any
        // account that has been sitting disconnected (a boot outage): so a provider coming back
        // up recovers on the next Refresh / reconnection without an app restart. A no-op when
        // nothing is disconnected. The core's own refresh (below) heals *live* dropped sockets;
        // this rebuilds accounts that never got providers at all.
        let retry_disconnected = match &intent {
            // A refresh of mail, the calendar or contacts: only re-dial when we believe we're
            // online, so repeatedly pulling to refresh behind the offline banner doesn't storm a
            // dead network each time (the same offline gate `refresh_mail` itself uses). The
            // calendar's and contacts' own count: the line above each that names a use that could
            // not be reached says a refresh tries it again (`docs/accounts.md` rule 16).
            Intent::RefreshMail | Intent::RefreshCalendar | Intent::RefreshContacts => {
                !self.app.connectivity().offline
            }
            _ => false,
        };
        if retry_disconnected {
            self.retry_connections_holding(hold.clone());
        }
        // A refresh is also when the plan is read again, once the service's interval has passed.
        #[cfg(feature = "allodia-license")]
        if matches!(intent, Intent::RefreshMail) {
            self.refresh_allodia_entitlement();
        }
        // Applied here, on the host's thread, rather than in the task below: tasks run in either
        // order, so reports made in order must take effect before `dispatch` returns.
        //
        // Only a report that ends an offline spell sets anything going. A host reports whenever
        // the OS says anything about the network, and macOS's path monitor says "satisfied"
        // every few seconds with nothing changed; acting on each dropped every idle IMAP
        // connection and dialled every unreachable account as often, a storm of sign-ins a
        // server answers by limiting them. A move from one network to another without an offline
        // spell between is left to the pool, which proves a rested connection before reusing it.
        if let Intent::ReportNetworkReachable { reachable } = intent {
            if self.app.note_network_reachable(reachable) {
                // Every IMAP socket from before the network came back looks open and is not, so
                // the resting ones are dropped before anything asks for one.
                self.registry.invalidate_imap_connections();
                self.retry_connections();
                let app = Arc::clone(&self.app);
                self.runtime
                    .spawn(async move { app.network_returned().await });
            }
            return;
        }
        // The search in force changes here, on the host's thread and in the order typed, so a
        // snapshot that lands before the task below has run does not hand the field back the
        // query typed over, and tasks that run out of order cannot bring an older query back.
        if let Intent::Search { query } = intent {
            self.app.begin_search(query.clone());
            let app = Arc::clone(&self.app);
            self.runtime.spawn(async move {
                app.search_begun(query).await;
                drop(hold);
            });
            return;
        }
        if let Intent::Preferences { intent } = intent {
            self.dispatch_preference(intent);
            return;
        }
        if let Intent::Signature { intent } = intent {
            self.dispatch_signature(intent);
            return;
        }
        if let Intent::Rules { intent } = intent {
            self.dispatch_rules(intent);
            return;
        }
        if let Intent::Labels { intent } = intent {
            self.dispatch_labels(intent);
            return;
        }
        if let Intent::AutomaticReplies { intent } = intent {
            self.dispatch_automatic_replies(intent);
            return;
        }
        if let Intent::Scheduling { intent } = intent {
            self.dispatch_scheduling(intent);
            return;
        }
        if let Intent::Ai { intent } = intent {
            self.dispatch_ai(intent);
            return;
        }
        if let Intent::Mcp { intent } = intent {
            self.dispatch_mcp(intent);
            return;
        }
        if let Intent::Notices { intent } = intent {
            self.dispatch_notice(intent);
            return;
        }
        // The account page's changes are the binding's own: the registry they change lives here.
        if let Intent::AccountPage { intent } = intent {
            self.dispatch_account(intent);
            return;
        }
        if let Intent::Allodia { intent } = intent {
            self.dispatch_allodia(intent);
            return;
        }
        if let Intent::MeetingServices { intent } = intent {
            self.dispatch_meeting_service(intent);
            return;
        }
        // A key-routed intent carries its row's owning-account id; an unparseable id (in
        // practice impossible; it is a real row's account) is dropped rather than risk
        // routing the action to the wrong account. A calendar write is still settled, because
        // its editor waits on the write status, and an invitee that is not an address is a value
        // a client can send.
        let calendar_write = matches!(intent, Intent::Events { .. });
        let Ok(intent) = AppIntent::try_from(intent) else {
            if calendar_write {
                log::warn!("dispatch: a calendar write carried a value the core cannot read");
                self.app.refuse_calendar_write();
            }
            return;
        };
        let app = Arc::clone(&self.app);
        self.runtime.spawn(async move {
            match (hold, &intent) {
                // Let go before the body warm that follows a mail pass.
                (Some(hold), AppIntent::RefreshMail) => app.refresh_mail_requested(hold).await,
                (hold, _) => {
                    app.dispatch(intent).await;
                    drop(hold);
                }
            }
        });
    }
}

#[uniffi::export]
impl MailcalApp {
    /// Refreshes calendars without recording a user action or clearing failed-write feedback.
    ///
    /// Hosts call this for timer-driven refreshes. Fire-and-forget: changed calendar surfaces are
    /// signalled through the observer after the internal runtime completes the sync.
    pub fn refresh_calendar_in_background(&self) {
        let app = Arc::clone(&self.app);
        self.runtime.spawn(async move {
            app.refresh_calendar_in_background().await;
        });
    }

    /// The technical detail behind an account's outage (its connect error), or `None` when the
    /// account is reachable: a host reveals this behind its connection status's "details" link.
    /// Pulled after a `Surface::Notices` signal.
    #[must_use]
    pub fn connection_detail(&self, account_id: String) -> Option<String> {
        let account_id = AccountId::try_from(account_id.as_str()).ok()?;
        self.app.connection_detail(&account_id)
    }

    /// Which sign-in `account_id` was connected with, or `None` when the account is unknown.
    ///
    /// A host asks this for the redirect it listens on when it sends the account's browser
    /// sign-in (`AccountPageIntent::SignIn`), which returns where its provider's registration
    /// says. Reads the binding layer's own registry: the only layer that knows what a
    /// `dyn Provider` speaks.
    #[must_use]
    pub fn account_provider(&self, account_id: String) -> Option<AccountProvider> {
        self.registry.provider(&account_id)
    }

    /// The negotiated transport facts for `account_id`'s live providers. An empty list means the
    /// account is unknown or currently has no live providers. A missing TLS/HTTP version inside a
    /// row means "not applicable or not observed", not a connection error.
    pub fn connection_info(&self, account_id: String) -> Vec<ConnectionInfo> {
        let Ok(account_id) = AccountId::try_from(account_id.as_str()) else {
            return Vec::new();
        };
        self.runtime
            .block_on(|| self.app.connection_info(&account_id))
            .into_iter()
            .map(ConnectionInfo::from)
            .collect()
    }

    /// The current mailbox-list snapshot (pulled after a `surface_changed` signal).
    pub fn mailbox_list(&self) -> MailboxListSnapshot {
        self.app.mailbox_list().into()
    }

    /// The unified Inbox's unread count, read without asking any account anything: for a
    /// background pass, which shows no mail (`docs/mail-rules.md`, rule 24).
    pub fn unified_unread(&self) -> u32 {
        self.app.unified_unread()
    }

    /// The current calendar agenda snapshot (pulled after a `Surface::Calendar` signal).
    pub fn calendar_list(&self) -> CalendarSnapshot {
        self.app.calendar_list().into()
    }

    /// The current reading-view snapshot (pulled after a `Surface::Reading` signal): the
    /// open message's key and its fetched body. `html` is sanitised in the core (scripts
    /// and remote images stripped); a host still renders it in a WebView with scripting
    /// off and remote loads blocked, falling back to `plain` when `html` is `None`.
    pub fn reading_view(&self) -> ReadingSnapshot {
        self.app.reading_view().into()
    }

    /// One detached reading window's snapshot, on the same terms as
    /// [`MailcalApp::reading_view`] (`docs/reading-window.md`).
    ///
    /// A `Surface::Reading` signal says that *some* reader's body changed, not which, so every
    /// open window re-pulls its own. A window whose open has not landed yet, and one that has
    /// been closed, both read as the empty snapshot: never as another window's message.
    pub fn reading_window_view(&self, window: String) -> ReadingSnapshot {
        self.app
            .reading_view_in(&AppReaderId::Window(window))
            .into()
    }

    /// Forgets a closed reading window's body.
    ///
    /// Not an `Intent`: it moves nothing, marks nothing, syncs nothing and signals nothing, so
    /// the dispatch → snapshot loop has no part in it, the same reasoning that keeps
    /// [`MailcalApp::save_attachment`] out of it. Call it as the window goes: a body is the
    /// largest thing the core holds per viewer, and the pane's own slot cannot be named here.
    pub fn close_reading_window(&self, window: String) {
        self.app.close_reader(&AppReaderId::Window(window));
    }

    /// The current background mail-download progress (pulled after a
    /// `Surface::SyncProgress` signal): a host shows a "downloading Y of X" bar while
    /// `active`, hiding it once the pass completes.
    pub fn sync_progress(&self) -> SyncProgressSnapshot {
        self.app.sync_progress().into()
    }

    /// The current display-timezone setting (pulled after a `Surface::Settings` signal):
    /// the active zone and any pending device-zone change the host prompts on.
    pub fn timezone_settings(&self) -> TimeZoneSnapshot {
        self.app.timezone_settings().into()
    }

    /// The reply/forward quoting settings (pulled after a `Surface::Settings` signal): the
    /// default style the host seeds a new reply's composer with, and whether the composer
    /// offers a per-message override of it. When `per_message` is false (the default) the
    /// client must not show a style picker in the composer.
    pub fn quote_settings(&self) -> QuoteSettings {
        self.app.quote_settings().into()
    }

    /// The current outgoing-send status (pulled after a `Surface::Sending` signal): the
    /// host shows `Sending` while a send is in flight and the terminal `Sent`/`Failed`
    /// briefly once it completes.
    pub fn send_status(&self) -> SendStatus {
        self.app.send_status().into()
    }

    /// The current calendar-write status (pulled after a `Surface::CalendarStatus` signal): a
    /// host shows a small in-calendar spinner while `Saving` and, briefly, the terminal state
    /// (a check on `Saved`, a warning on `Failed`). `Failed` means "could not confirm", not
    /// "rejected"; see [`CalendarWriteStatus`].
    pub fn calendar_write_status(&self) -> CalendarWriteStatus {
        self.app.calendar_write_status().into()
    }

    /// The most recent contact write's outcome, pulled after a `Surface::ContactsStatus`
    /// signal. See [`ContactWriteStatus`]; in particular `Failed` means "we could not confirm
    /// this saved", never "rejected", and `Invalid` is a form to correct rather than a retry.
    pub fn contact_write_status(&self) -> ContactWriteStatus {
        self.app.contact_write_status().into()
    }

    /// The message the core is asking this host to open in its composer (pulled after a
    /// `Surface::ComposeRequest` signal), or `None` when there is nothing to open.
    ///
    /// Raised when a user edits a queued send. The message has already been withdrawn from
    /// the Outbox, so this is the **only** copy of it: a host that ignores the request loses
    /// it. Dismiss it with `Intent::DismissComposeRequest` once the composer holds it.
    ///
    /// Its files become the composition's (`composer_files`) the first time it is read.
    pub fn compose_request(&self) -> Option<ComposeOpening> {
        let mut opening = self.app.compose_request()?;
        let files = std::mem::take(&mut opening.attachments);
        if let Some(composition) = CompositionId::new(opening.composition.clone()) {
            self.composer_files
                .open_if_absent(&composition, staged_files(files));
        }
        Some(opening.into())
    }
}

impl MailcalApp {
    /// The address of the Allodia account whose sign-in the account service refused.
    pub(crate) fn allodia_sign_in_ended(&self) -> Option<String> {
        #[cfg(not(feature = "allodia-license"))]
        {
            None
        }
        #[cfg(feature = "allodia-license")]
        {
            self.allodia_refused_address()
        }
    }
}
