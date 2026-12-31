//! UniFFI bindings over `mailcal-app`: a [`MailcalApp`] object exposing the unidirectional loop.
//! A host `dispatch`es an [`Intent`] (fire-and-forget), the app notifies a foreign [`Observer`]
//! when a [`Surface`] changes, and the host pulls that surface's snapshot
//! ([`MailcalApp::mailbox_list`]). FFI types mirror the binding-free `mailcal-app` types, or are
//! exported as `mailcal-rules` declares them.

use std::sync::Arc;

use engine_api::Provider;
use mailcal_app::Account;

mod about;
mod account_capability;
mod account_page;
mod account_page_mail;
mod account_registry;
mod account_repair;
mod account_sign_in;
mod account_split;
mod account_work;
mod accounts_distinction;
mod accounts_view;
mod agent_ui;
mod ai_host;
mod ai_transport;
mod allodia;
mod allodia_devices;
#[cfg(feature = "allodia-license")]
mod allodia_entitlement;
mod allodia_health;
#[cfg(feature = "allodia-license")]
mod allodia_pass;
mod allodia_purchase;
mod allodia_subscription;
mod allodia_subscription_card;
mod allodia_subscription_facts;
mod allodia_sync;
#[cfg(feature = "allodia-license")]
mod allodia_tokens;
#[cfg(feature = "allodia-license")]
mod allodia_transport;
mod analytics;
mod app_account_page;
mod app_accounts;
mod app_accounts_consent;
mod app_accounts_endpoints;
mod app_accounts_google;
mod app_accounts_microsoft;
mod app_accounts_uses;
mod app_accounts_view;
mod app_ai;
mod app_allodia;
mod app_allodia_devices;
mod app_allodia_purchase;
mod app_allodia_subscription;
mod app_allodia_sync;
mod app_calendar;
mod app_calendar_pane;
mod app_contacts;
mod app_display;
mod app_folders;
mod app_list_feed;
mod app_month;
mod app_notices;
mod app_preferences;
mod app_sender_name;
mod app_server_change;
mod app_settings;
mod app_shared_stores;
mod app_signatures;
mod app_snapshots;
mod app_unsaved_sign_ins;
mod autodetect;
mod automatic_replies;
mod background;
mod background_sync;
mod boot;
mod boot_purge;
mod composer;
mod composer_file_list;
mod composer_files;
mod composer_host;
mod composer_importance;
mod composer_layout;
mod composer_open;
mod composer_page;
mod connected_account;
mod connection_log;
mod connectivity_facts;
mod connector;
mod consent;
mod convert;
mod convert_events;
mod convert_folders;
mod convert_mailbox;
mod convert_reading;
mod convert_settings;
mod convert_status;
mod core_build;
mod core_object;
mod crash;
mod credential_log;
pub mod credential_store;
mod dav_oauth;
mod dav_rediscovery;
mod demo;
mod drafts;
mod error;
mod event_draft;
mod freed_memory;
mod gmail_unreachable;
mod google;
mod help;
mod imap_oauth;
mod jmap_oauth;
mod jmap_session;
mod labels_page;
mod launch;
mod list_count;
mod logging;
mod mailto;
mod mcp;
mod microsoft;
mod native_fault;
mod native_fault_record;
#[cfg(windows)]
mod native_fault_windows;
mod nextcloud;
mod nextcloud_account_sign_in;
mod nextcloud_accounts;
#[cfg(test)]
mod nextcloud_mock;
mod nextcloud_wipe;
mod notice_words;
mod notices;
mod oauth_routes;
mod observer;
pub mod participant;
mod protocol;
mod protocol_surface;
mod reconnect;
mod records;
mod records_account_page;
mod records_account_sign_in;
mod records_accounts;
mod records_advanced;
mod records_ai;
mod records_avatar;
mod records_calendar;
mod records_conference;
mod records_connectivity;
mod records_contacts;
mod records_event_detail;
mod records_notices;
mod records_outbox;
mod records_signatures;
mod records_sync_progress;
mod records_video_meeting;
mod reply_draft;
mod retry;
mod rules;
pub mod sync_state;
mod talk_offer;
// The meeting-invitation card: its own file, since `records.rs` is at the 500-line limit.
mod command_bar;
mod meeting_editor;
mod records_invitation;
mod records_list_feed;
mod records_meeting;
mod records_recurrence;
mod records_repeat_summary;
mod rendering;
mod repeat_editor;
mod row_menu;
mod row_submenu;
mod runtime;
pub mod save;
mod scheduling;
mod setup;
mod setup_choices;
mod share;
mod showcase;
mod showcase_bodies;
mod showcase_contacts;
mod showcase_data;
mod showcase_people;
mod store_files;
mod timezone;
mod token_sink;
mod under_way;
mod use_outages;
mod writing_style;
mod zoom;
mod zoom_sink;

pub use about::{AboutInfo, AboutPlatform, Attribution, about_info};
pub use account_capability::AccountCapability;
pub use account_page::setup_link_pickers;
pub use account_sign_in::AccountSignInOptions;
pub use account_split::UnreachedUses;
pub use agent_ui::{AgentDraft, AgentHostUi};
pub use ai_host::{is_reserved_config, is_reserved_id};
pub use allodia::*;
pub use allodia_devices::*;
pub use allodia_health::AllodiaGrantHealth;
pub use allodia_purchase::{
    AllodiaOffer, AllodiaPlan, AllodiaPurchaseError, AllodiaPurchaseReport, AllodiaStore,
    AllodiaStoreProduct, AllodiaStorePurchase,
};
pub use allodia_subscription::{AllodiaBiller, AllodiaPrices, AllodiaSubscriptionRefusal};
pub use allodia_subscription_card::{
    AllodiaCheckoutOffer, AllodiaCheckoutPage, AllodiaStorePage, AllodiaSubscriptionCard,
    AllodiaSubscriptionOutcome, AllodiaSubscriptionState, AllodiaSubscriptionView, AllodiaSwitch,
    AllodiaWriteFailure,
};
pub use allodia_sync::{AllodiaAccountKind, AllodiaAccountOffer, AllodiaAccountSyncMode};
pub use analytics::{AnalyticsConsent, DeviceClass, DeviceInfo, Platform, analytics_available};
pub use app_display::stored_appearance;
pub use app_list_feed::ListFeed;
pub use app_month::{calendar_event_swatch, calendar_palette};
pub use app_sender_name::sender_label;
pub use app_server_change::{AccountServerChange, ServerChange};
pub use app_shared_stores::{SharedStoreEntry, SharedStoreSupport, SharedStoresView};
pub use autodetect::{
    DetectedServerRow, DnsError, MissReason, MxRecord, MxResolution, MxResolver,
    SetupRecommendation, SrvRecord, SrvResolution,
};
pub use automatic_replies::*;
pub use background_sync::*;
pub use command_bar::{Command, CommandBar, CommandItem, CommandSection};
pub use composer::{ComposerBlob, Recipients, render_composer_document_json, reply_subject};
pub use composer_file_list::{ComposerFileTile, ComposerFiles};
pub use composer_files::{
    ComposerFileAttachment, MAX_INLINE_IMAGE_BYTES, composer_clipboard_html,
    composer_image_data_url, composer_image_data_url_from_bytes,
};
pub use composer_host::*;
pub use composer_importance::{ComposerImportance, MessageImportance};
pub use composer_layout::{ComposerScroller, composer_caret_scroll, composer_scroller};
pub use composer_open::{
    ComposeKind, ComposeOpening, ComposeOrigin, ComposePrefill, ComposerState, MovedComposer,
    MovedSignature, QuoteSource,
};
pub use composer_page::*;
pub(crate) use connected_account::ConnectedAccount;
pub(crate) use connectivity_facts::{ConnectivitySnapshot, UseOutage};
pub use core_object::MailcalApp;
pub use credential_store::{AccountCredentialStore, CredentialStoreError, forget_stored_accounts};
// Re-exported, not merely `#[uniffi::export]`ed: the Linux client links this crate as Rust and
// names the module, which no generated language does (`AGENTS.md`).
pub use drafts::{DraftStatus, draft_autosave_idle_seconds};
pub use error::MailcalError;
pub use event_draft::*;
pub use freed_memory::give_freed_memory_back;
pub use google::{GoogleLoginStart, begin_google_login};
pub use help::{HelpPage, help_page_url};
pub use imap_oauth::{ImapAuthOffer, ImapLoginRequest, ImapLoginStart};
pub use labels_page::*;
pub use launch::{held_look_after_ms, launch_status_after_ms, stored_account_is_readable};
pub use logging::{LogLevel, Logger};
pub use mailcal_account::{SharedUse, SharedUses};
pub use mailcal_app::reading_trace::{SwitchMarks, switch_marks};
pub(crate) use mailcal_rules::FolderNotice;
// The folder pane's and the calendar pane's types cross the FFI as the rules declare them.
pub use mailcal_rules::{
    AccountFolderRow, CalendarLayout, FolderAction, FolderDelete, FolderNameCheck, FolderProblem,
    FolderRole, FolderRow,
    calendar::{
        CalendarRow, MeetingOption,
        days::RecurrenceWeekday,
        focus::CalendarSeat,
        pane::{
            CalendarGroup, CalendarPane, CalendarPaneQuery, MiniDay, MiniMonth, MiniWeek,
            NewEventCalendars, ShownSpan,
        },
    },
    color::{CalendarColor, Swatch},
};
pub use mailto::{MailtoPrefill, parse_mailto_uri};
pub use meeting_editor::{InviteeCheck, check_meeting_invitee, meeting_invitee_patch};
pub use microsoft::{MicrosoftLoginStart, begin_microsoft_login};
pub use native_fault::watch_for_native_faults;
pub use nextcloud::{
    NextcloudAddressStart, NextcloudSignInPoll, NextcloudSignInStart, nextcloud_poll_interval_ms,
};
pub use oauth_routes::{OAuthRoutes, is_oauth_callback, oauth_routes};
pub use protocol::{
    AccountPageIntent, AiEndpointIntent, AiIntent, AllodiaIntent, BulkAction, EventIntent,
    FolderIntent, Intent, InvitationResponse, McpIntent, MeetingServiceIntent, MessageLabelsIntent,
    NoticeIntent, OutboxIntent, PreferenceIntent, SelectedRow, SignatureIntent,
    StyleLearningIntent, WritingStyleIntent,
};
pub use protocol_surface::{Observer, Surface};
pub use records::{
    AccountRow, AttachmentRow, CalendarWriteStatus, EmptyReason, FlatRow, MailPerson,
    MailboxListSnapshot, MoreOnServer, ReadingSnapshot, SearchHorizon, SnapshotRow, ThreadMessage,
    ThreadRow, TimeZoneSnapshot, ViewMode,
    labels::*,
    list_view::*,
    search::*,
    settings::{
        AccountSyncRow, DefaultMailAppOutcome, DefaultMailAppSupport, PushScope, QuoteSettings,
        QuoteStyleKind, SendAccountOption, SendAccountSetting, SwipeActionKind, SwipeDirection,
        SwipeSettings, SyncFolderRow, SyncSettingsSnapshot, SyncStrategyKind,
    },
};
// Every record of an account's page crosses the FFI, so the module is exported whole.
pub use records_account_page::*;
pub use records_account_sign_in::{
    AccountPasswordField, AccountSecretKind, AccountSeparateServer, AccountSeparateSignIn,
    AccountSignIn, AccountSignInLine, AccountSignInRoute, BrowserSignIn, BrowserSignInStage,
    SignInBrowserEnd, TypedPassword,
};
pub use records_accounts::{
    AccountDistinction, AccountEndpoints, AccountEntry, AccountKind, AccountLinksView, AccountUse,
    AccountsSnapshot, CapabilityChange, CapabilityState, InsecureCause, LinkCandidates, LinkSlot,
    LinkedAccount, MailSyncTechnology, SignInMethod, UseProblem,
};
pub use records_advanced::*;
pub use records_ai::*;
pub use records_avatar::Avatar;
pub use records_calendar::*;
pub use records_conference::{ConferenceDialIn, ConferenceState, EventConference};
pub use records_connectivity::{AccountProvider, ConnectionInfo, HttpVersion, TlsVersion};
pub use records_contacts::*;
pub use records_event_detail::{EventAttendee, EventDetail};
pub use records_invitation::{
    AttendeeTally, InvitationCard, InvitationKind, InvitationPreview, ResponseStatus, chosen_answer,
};
pub use records_list_feed::*;
pub use records_meeting::*;
pub use records_notices::{
    Notice, NoticeAction, NoticeKind, NoticeScreens, NoticeSeverity, NoticeText, NoticesSnapshot,
    WaitingUpdate,
};
pub use records_outbox::{QueuedRow, QueuedState, SendStatus};
pub use records_recurrence::{
    EventRecurrence, ProposedEdit, RecurrenceChange, RecurrenceDay, RecurrenceEnd,
    RecurrenceFrequency, RepeatDraft, SeriesEditWarning, SimpleRecurrence,
};
pub use records_repeat_summary::{RepeatRhythm, RepeatStop, RepeatSummary};
pub use records_signatures::*;
pub use records_sync_progress::*;
pub use records_video_meeting::*;
pub use rendering::{
    LinkedText, MessageCanvas, MessageScheme, PrintHeaderLine, linked_text, message_canvas,
    render_message_html, render_message_print_html, should_open_external_link,
};
pub use repeat_editor::repeat_change_of;
pub use reply_draft::*;
pub use row_menu::*;
pub use rules::*;
pub use scheduling::*;
pub use setup::{
    AccountSetup, ConnectionSecurity, JmapSetup, MailServerKind, RejectedCertificate,
    ServerAddressParts, account_config_toml, jmap_account_config_toml, server_address,
    server_address_parts, standard_port,
};
pub use setup_choices::{
    DetectedSetup, ManualSetupKind, SetupChoice, manual_setup_kinds, offered_setup,
    offers_setup_links, provider_setup_choices,
};
pub use share::{
    RejectedShare, SharePrefill, ShareRejectionReason, ShareRequest, SharedFile, prefill_from_share,
};
pub use showcase_data::{
    ShowcaseInvitation, ShowcaseLocale, ShowcaseMeeting, ShowcaseReply, showcase_invitation,
    showcase_locale_for_language, showcase_meeting, showcase_now, showcase_reply,
};
pub use store_files::mail_store_paths;
pub use sync_state::{SyncStateError, SyncStateStore};
pub(crate) use timezone::device_zone;
pub use timezone::{available_time_zones, device_time_zone};
pub use writing_style::*;
pub use zoom::{ZoomAccount, ZoomFailure, ZoomSection};
/// A shared registry of each connected account's re-connection state ([`account_registry`]).
type SharedRegistry = Arc<account_registry::AccountRegistry>;

/// One account the app drives, with its providers boxed behind the [`Provider`] trait so
/// every account shares one concrete app type.
type BoxedAccount = Account<Box<dyn Provider>>;

uniffi::setup_scaffolding!();

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_background;
#[cfg(test)]
mod tests_boot;
#[cfg(test)]
mod tests_calendar;
#[cfg(test)]
mod tests_credential_ordering;
#[cfg(test)]
mod tests_credentials;
#[cfg(test)]
mod tests_reading;
#[cfg(test)]
mod tests_send_account;
#[cfg(test)]
mod tests_setup;
#[cfg(test)]
mod tests_showcase;
#[cfg(test)]
mod tests_showcase_accounts;
#[cfg(test)]
mod tests_showcase_first_run;
#[cfg(test)]
mod tests_showcase_invitation;
#[cfg(test)]
mod tests_showcase_meeting;
#[cfg(test)]
mod tests_showcase_pictures;
#[cfg(test)]
mod tests_showcase_sender_name;
