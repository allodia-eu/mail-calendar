//! Relm4 model and GTK/libadwaita three-pane mail shell.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use mailcal_bindings::{Intent, MailcalApp, ViewMode};

use crate::{
    l10n,
    preferences::{self, HostPreferences},
    secrets::SecretStore,
};

mod account_settings;
mod allodia;
mod allodia_subscription;
mod allodia_subscription_facts;
mod allodia_sync;
mod avatar;
mod avatar_tint;
mod browser_sign_in;
mod calendar;
mod calendar_actions;
mod choice_menu;
mod command_bar;
mod command_overflow;
mod component;
mod composer;
mod composer_attach;
mod composer_discard;
mod composer_draft;
mod composer_drafts;
mod composer_fields;
mod composer_file_preview;
mod composer_file_tiles;
mod composer_header;
mod composer_host;
mod composer_importance;
mod composer_labels;
mod composer_layout;
mod composer_model;
mod composer_notice;
mod composer_open;
mod composer_pop_out;
mod composer_prefill;
mod composer_quote;
mod composer_quote_style;
mod composer_reply_draft;
mod composer_reply_draft_input;
mod composer_reply_draft_notes;
mod composer_revision;
mod composer_scheme;
mod composer_seed;
mod composer_send_chord;
mod composer_share;
mod composer_signature;
mod confirm;
mod connectivity;
mod contacts;
mod contacts_actions;
mod controls;
mod core_error;
pub(crate) mod destinations;
mod detached;
pub(crate) mod dns;
mod editor_paste;
mod flow_host;
mod flow_pager;
mod folder_actions;
mod folder_dialogs;
mod folder_drag;
mod folder_menu;
mod folder_names;
mod folder_pane;
mod folder_pane_edit;
mod folder_pane_rows;
mod folder_picker;
mod foreground;
mod google;
#[cfg(test)]
mod gtk_test_display;
mod host_tasks;
pub(crate) mod icons;
mod imap_actions;
mod imap_signin;
mod input;
mod invitation;
mod invitation_actions;
mod jmap;
mod jmap_actions;
mod label_chip;
mod label_picker;
mod label_words;
mod labels_submenu;
mod launch;
mod launcher_badge;
mod linked_text;
mod list_view_menu;
mod mail_actions;
mod mail_actions_menu;
mod mail_toolbar;
mod mailbox;
mod mailbox_cursor;
mod mailbox_display;
mod mailbox_empty;
mod mailbox_entries;
mod mailbox_lead;
mod mailbox_list;
mod mailbox_more;
mod mailbox_row;
mod mailbox_row_parts;
#[cfg(any(debug_assertions, feature = "dev-harness"))]
pub(crate) use mailbox_row::{press_row, row_state, row_texts};
mod mailbox_snapshot;
mod mailbox_styles;
mod mcp;
mod message_file;
mod message_move;
mod message_pane;
mod microsoft;
mod modal;
mod model;
mod move_submenu;
mod nextcloud_flight;
mod notice_bar;
mod notice_rules;
mod notices;
mod notification_click;
mod notification_open;
mod notifications;
mod oauth_actions;
mod oauth_loopback;
mod operations;
mod outbox;
mod preference;
mod press_memory;
mod reader;
mod reading;
mod reading_windows;
mod recipients;
mod row_action;
mod row_menu;
mod row_menu_actions;
mod row_submenu;
mod runtime_timers;
mod search;
mod search_actions;
mod selection;
mod selection_input;
mod selection_pane;
mod send_toast;
mod separate_sign_in;
mod separate_sign_in_view;
mod server_change;
mod settings;
mod setup;
mod setup_already_set_up;
mod setup_dav;
#[cfg(test)]
mod setup_flag_tests;
mod setup_flow;
mod setup_google;
mod setup_imap;
mod setup_jmap;
mod setup_links;
mod setup_manual;
#[cfg(test)]
mod setup_manual_tests;
mod setup_microsoft;
mod setup_model;
mod setup_nextcloud;
mod setup_nextcloud_pane;
mod setup_onboarding;
#[cfg(test)]
mod setup_onboarding_tests;
mod setup_pane;
mod setup_server_field;
#[cfg(test)]
mod setup_server_field_tests;
mod setup_server_row;
mod setup_signed_in;
#[cfg(test)]
mod setup_signin_tests;
mod setup_state;
mod setup_uses;
#[cfg(test)]
mod setup_uses_widget_tests;
#[cfg(test)]
mod setup_widget_tests;
mod setup_widgets;
mod shell;
mod shell_sidebar;
#[cfg(any(debug_assertions, feature = "dev-harness"))]
mod showcase_hooks;
mod signature_image;
pub(crate) mod staging;
mod switch_trace;
mod sync_line;
mod time_zone;
mod timestamps;
mod unreached;
mod update;
mod update_pull;
mod update_signin;
mod web_security;
mod webview;
mod welcome;

use calendar::CalendarModel;
use composer_draft::PendingNavigation;
use composer_drafts::DraftStatuses;
use composer_model::ComposeContext;
#[cfg(any(debug_assertions, feature = "dev-harness"))]
use composer_model::ComposeKind;
use composer_notice::ComposerNotice;
use contacts::ContactsModel;
pub(crate) use destinations::PrimaryView;
use host_tasks::HostTasks;
pub(crate) use input::AppInput;
pub(crate) use launch::AppWindow;
pub(crate) use launcher_badge::clear as clear_launcher_badge;
use mail_actions::DeleteTarget;
use mailbox::ThreadKey;
#[cfg(any(debug_assertions, feature = "dev-harness"))]
use model::OpenedMessage;
use model::ReadingState;
pub(crate) use notification_click::{
    install as install_notification_actions, listen_in_snap as listen_for_notification_clicks,
};
use reader::ComposerHost;
use reading_windows::DetachedDraft;
use search::SearchState;
use selection::Selection;
use setup_state::SetupState;

pub(crate) struct AppModel {
    app: Option<Arc<MailcalApp>>,
    secrets: Option<Arc<SecretStore>>,
    preferences: Arc<HostPreferences>,
    /// The core's notices, and what is drawn from them (`docs/notices.md`).
    notices: notices::NoticesState,
    /// The question about an account's server found on another site, while it is open.
    server_change: Option<server_change::Question>,
    /// Retained for the lifetime of the component so GIO keeps delivering default-network changes.
    _network_monitor: gtk::gio::NetworkMonitor,
    /// Retained so GLib keeps refreshing calendars throughout the foreground session.
    _calendar_refresh_timer: gtk::glib::SourceId,
    /// Retained so GLib keeps checking the device zone throughout the foreground session.
    _device_timezone_timer: gtk::glib::SourceId,
    device_zone: time_zone::DeviceZoneMonitor,
    primary: PrimaryView,
    snapshot: mailbox_snapshot::HeldSnapshot,
    /// The conversations the user has opened inline. Host state, not the core's: it survives a
    /// snapshot refresh, so a background sync doesn't collapse a conversation being read.
    expanded_threads: HashSet<ThreadKey>,
    /// The rows the user has picked out to act on together. Host state, like the disclosure
    /// above it: transient, never persisted, and read by nothing outside this list
    /// (`docs/list-selection.md`, rule 1).
    selection: Selection,
    /// What the selection bar was last told, kept until the selection or the list changes.
    bar_answer: row_menu::BarAnswer,
    calendar: CalendarModel,
    contacts: ContactsModel,
    /// What the mail-search chrome is showing. Not the results: those arrive in `snapshot` like
    /// any other list, so this client keeps no second copy of them.
    search: SearchState,
    reading: ReadingState,
    /// The messages open in windows of their own, by the id the core holds each body under
    /// (`docs/reading-window.md`). The header each was opened on travels with it, so a window
    /// draws a subject and a sender from its first frame exactly as the pane does.
    reading_windows: HashMap<String, ReadingState>,
    /// The window an open asked to be brought forward, and the counter that says the ask is a new
    /// one. A render sees every model change, and presenting on each would keep pulling a window
    /// in front of whatever the person moved to since.
    reading_window_focus: Option<String>,
    /// Message files being read into a window, by window id, so a second open of one still being
    /// read raises no second read.
    message_files_opening: HashSet<String>,
    reading_window_seq: u64,
    /// The list as the last plain click found it, for a double-click to put back.
    press_memory: press_memory::PressMemory,
    /// Which reading snapshot the pane has drawn. Bumped on every `Surface::Reading` pull, so the
    /// invitation card is rebuilt when the core publishes a new one and left alone on every other
    /// render; a rebuild mid-render would take a half-typed note to the organiser away.
    reading_generation: u64,
    /// Counts the reads of Settings → Signatures the core signalled (`Surface::Signatures` and
    /// `Surface::Settings`), so the page, an editor open on it and each composer's picker read it
    /// again once for each.
    signatures_read: u64,
    /// Counts the signals Settings' calendar pages follow (`Surface::Calendar` and
    /// `Surface::Settings`), so each part drawn from the calendars reads its record once for each.
    calendar_settings_read: u64,
    /// Counts the reads Settings → Writing style and its flows follow (`Surface::WritingStyle` and
    /// `Surface::Settings`), and those the own endpoint's form follows (`Surface::AiEndpoint` and
    /// `Surface::Settings`).
    writing_style_read: u64,
    ai_endpoint_read: u64,
    /// Counts the reads Settings → Rules and its editor follow (`Surface::Rules`,
    /// `Surface::Settings`, and `Surface::AccountPage` for the sign-in the page offers).
    rules_read: u64,
    /// Counts the reads Settings → Labels follows (`Surface::Labels`, `Surface::Settings`).
    labels_read: u64,
    /// Counts the reads Settings → Automatic replies follows (`Surface::AutomaticReplies`,
    /// `Surface::Settings`, and `Surface::AccountPage` for the sign-in the page offers).
    automatic_replies_read: u64,
    /// Counts the signals an open composer's Draft a reply reads again on
    /// (`Surface::ReplyDraft` and `Surface::WritingStyle`).
    reply_draft_read: u64,
    pending_mail_delete: Option<DeleteTarget>,
    composer: Option<ComposeContext>,
    composer_generation: u64,
    /// The drafts being written in windows of their own, and the counter each is named by. Host
    /// state: a message exists to the core only once it is sent.
    composer_windows: Vec<DetachedDraft>,
    composer_window_seq: u64,
    /// What the composer's error line is showing, or `None` when it shows nothing.
    composer_error: Option<ComposerNotice>,
    /// How each open composition's most recent save ended, by composition id.
    ///
    /// A `Surface::DraftStatus` signal says that *some* composition's save moved, not which, so
    /// every open composer reads its own back (`docs/drafts.md`). Entries are dropped as each
    /// composer closes, so the map holds what is on screen and nothing else.
    draft_status: DraftStatuses,
    /// The message or external draft waiting for the open composer to be left.
    pending_navigation: Option<PendingNavigation>,
    /// The pane's composer on its way into a window of its own, as it was read when it was popped
    /// out, until the core's answer is in (`composer_pop_out`).
    moving_composer: Option<composer_model::ComposerSubmission>,
    /// A mail link received before an account exists. Account setup completing opens it.
    pending_mailto: Option<mailcal_bindings::MailtoPrefill>,
    /// A share received before an account exists, held on the same terms as a mail link.
    pending_share: Option<mailcal_bindings::SharePrefill>,
    /// The message a clicked notification named that the list did not hold, waiting for the one
    /// snapshot the account switch it caused is worth ([`notification_open`]).
    notification_wait: Option<notifications::NotificationTarget>,
    /// The navigation the open composer must be left for, and the counter it is drawn from. Its
    /// own sequence, not the composer's: two navigations away from one draft must each get an
    /// answer, and reusing the composer's generation would make the pane treat the second as
    /// already answered.
    draft_check: Option<u64>,
    draft_check_seq: u64,
    /// The composer the "Discard draft?" question is on screen for, if it is.
    discard_prompt: Option<ComposerHost>,
    notice: Option<String>,
    /// The last send status the core reported, drawn as a toast.
    send_toast: send_toast::SendToast,
    /// The mail list's bottom-bar caption: an account a server has asked to wait, or a
    /// background sync downloading mail. `None` whenever there is nothing to say, which is
    /// almost always.
    sync_status: Option<sync_line::SyncStatus>,
    /// The separate foreground-download row. It wins the shared bottom strip while active.
    sync_bar: Option<sync_line::SyncBar>,
    /// Which refreshes the person asked for are still running, drawn on their controls.
    requested_refresh: mailcal_bindings::RequestedRefresh,
    boot_error: Option<String>,
    webview_available: bool,
    calendar_refresh: calendar_actions::CalendarRefreshGate,
    /// The unified Inbox unread on the app's icon in a dock (`docs/app-badge.md`).
    launcher_badge: launcher_badge::LauncherBadge,
    /// The calendar pane's last pull, and the month it was paged to.
    calendar_side: calendar::CalendarSide,
    setup: SetupState,
    /// What the next Settings render should show, and whether it opens the window or only redraws
    /// an open one ([`settings::SettingsState`]).
    settings: settings::SettingsState,
    host_tasks: HostTasks,
    /// The screenshot screen still waiting on something asynchronous. Only `Reply` ever waits: it
    /// cannot begin until the opened message's body has arrived, and that arrives on the observer.
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    showcase_pending: Option<crate::showcase::ShowcaseScreen>,
}

impl AppModel {
    fn dispatch(&self, intent: Intent) {
        if let Some(app) = &self.app {
            app.dispatch(intent);
        }
    }

    /// Whether the account-setup window may open. It needs somewhere to put the credential it
    /// will collect; except in a showcase build, which has no credential store *by design*
    /// (nothing a screenshot run does may reach the developer's keyring) and whose whole
    /// purpose on this screen is to photograph the window. Without the exception the
    /// `add-account` capture silently photographed the message list instead.
    fn can_open_account_setup(&self) -> bool {
        #[cfg(any(debug_assertions, feature = "dev-harness"))]
        if crate::showcase::is_on() {
            return true;
        }
        self.secrets.is_some()
    }

    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    fn open_row(&mut self, index: usize) {
        let Some(row) = self.snapshot.rows.get(index) else {
            return;
        };
        self.open_message(OpenedMessage::from_row(row));
    }

    /// What the message list calls itself: the folder on screen, or; while a search is running
    /// ; the results, as macOS and Windows label the same list.
    fn list_title(&self) -> String {
        if self.search.is_active() {
            return l10n::search_results().to_owned();
        }
        folder_names::header_title(&self.snapshot)
    }

    fn subtitle(&self) -> String {
        if let Some(error) = &self.boot_error {
            return l10n::status_connect_failed(error);
        }
        // The Outbox builds no mail list, so `total` is 0 there: counting conversations would
        // say "0 conversations" over a list of messages the user can see. The same sentence the
        // pane badge speaks, so the two agree (`docs/folder-pane.md`, rule 13).
        if self.snapshot.showing_outbox {
            let waiting = i64::try_from(self.snapshot.outbox.len()).unwrap_or(i64::MAX);
            return l10n::a11y_outbox_count(waiting);
        }
        let total = i64::try_from(self.snapshot.total).unwrap_or(i64::MAX);
        match self.snapshot.mode {
            ViewMode::Flat => l10n::mailbox_count_messages(total),
            ViewMode::Threaded => l10n::mailbox_count_conversations(total),
        }
    }
}
