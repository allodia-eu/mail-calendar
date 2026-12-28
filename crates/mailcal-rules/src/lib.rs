//! `mailcal-rules`: the product's rules, as pure functions every host calls.
//!
//! What a folder pane lists and in which order ([`sorted_folder_rows`]), what a row, a selection
//! and the command bar offer ([`row_menu_over`], [`row_hover`], [`command_bar_over`]), what a move
//! takes and where it lands ([`conversation_move_to_role`], [`move_target`]), where the reading
//! pane goes next ([`stop_after_removing_from`]), who a reply goes to ([`reply_recipients`]), what
//! a search covers and its order ([`searched`], [`search_order`]), where a day, week or month draws
//! its events and which days a step lands on ([`calendar`]), who answered an invitation
//! ([`effective_response`]), how people and their address books are listed ([`contacts`],
//! [`contacts_pane`]), what a signature may hold ([`signature_name`], [`signature_image`],
//! [`body_images`]), and the settings and their bounds ([`WeekStart`], [`Appearance`]).
//!
//! A rule is given facts and returns an answer a client draws. Nothing here does I/O, reads a
//! clock, waits, or holds state between calls, and the crate depends on no store, no async runtime
//! and not on the engine's facade, so it builds for `wasm32-unknown-unknown` as natively. A host
//! brings the facts from where it keeps them: the native app through `mailcal-viewmodel`, which
//! projects the engine's stored rows, and a web host from its server's answers.
//!
//! [`mail_rules`] is one surface among these: the filters an account's server runs, which Settings
//! calls Rules (`docs/mail-rules.md`).
//!
//! The `serde` feature derives `Serialize` and `Deserialize` on the types a host sends or stores.
//! The `uniffi` feature exports a type across the foreign interface as it is declared here, so its
//! comments are what a Swift, Kotlin or C# developer reads beside it. Only `mailcal-bindings`
//! turns it on. The `ts` feature brings `serde` and declares the folder types in TypeScript as that
//! JSON has them, for a browser host.

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();

pub mod attendee;
pub mod automatic_replies;
pub mod avatar;
pub mod calendar;
pub mod color;
mod command_bar;
pub mod compose;
pub mod connectivity;
pub mod contacts;
pub mod contacts_pane;
mod conversation_move;
mod display_values;
mod folder_actions;
mod folders;
pub mod invitation;
mod label_name;
mod label_picker;
mod label_rows;
pub mod labels;
pub mod labels_page;
mod list_rows;
pub mod list_view;
pub mod mail_rules;
mod more_on_server;
mod pictures;
mod places;
pub mod reading;
mod reading_stop;
mod reply;
mod row_hover;
mod row_menu;
mod row_menu_offers;
mod row_reach;
mod row_submenu;
pub mod search;
mod search_form;
pub mod sender;
pub mod settings;
mod signature_library;
mod signature_rules;
pub mod signatures;
pub mod sync_progress;
#[cfg(test)]
mod test_list;
pub mod text;
pub mod writing_style;

pub use attendee::{EventAttendee, EventAttendeeRole, effective_response, event_attendees};
pub use avatar::Avatar;
pub use calendar::{CalendarSnapshot, EventRow};
pub use command_bar::{Command, CommandBar, CommandItem, command_bar_offering, command_bar_over};
pub use connectivity::ConnectivitySnapshot;
pub use contacts::{ContactCardRef, ContactDetail, ContactRow, ContactValue, ContactsSnapshot};
pub use contacts_pane::{AccountBooks, AddressBookGroup, AddressBookRef, AddressBookRow};
pub use conversation_move::{
    ConversationMessage, ConversationMove, MoveRole, NoMove, conversation_move_to_role,
    conversation_moves, stays_put,
};
pub use display_values::{
    Appearance, CalendarLayout, DEFAULT_VISIBLE_HOURS, MAX_VISIBLE_HOURS, MIN_VISIBLE_HOURS,
    TimeFormat, WeekStart, clamp_visible_hours, visible_hours_choices,
};
/// The importance a row and an open message carry; the engine's, as it reads it.
pub use engine_core::mail::Importance;
pub use folder_actions::{
    FolderAction, FolderNameCheck, FolderNotice, FolderProblem, check_folder_name,
    mark_label_folders, stamp_folder_actions,
};
pub use folders::{
    AccountFolderRow, FolderDelete, FolderRole, FolderRow, folder_paths, folder_role, inbox_unread,
    mailbox_role_to_folder_role, sorted_folder_rows,
};
pub use invitation::{AttendeeTally, InvitationCard, InvitationKind, ResponseStatus};
pub use label_picker::{
    LabelPicker, LabelState, NewLabel, PickerLabel, check_new_label, label_picker,
};
pub use label_rows::{AccountLabels, ROW_LABELS_SHOWN, RowLabels};
pub use list_rows::{FlatRow, ListedRows, SnapshotRow, ThreadMessage, ThreadRow};
pub use list_view::{
    ListDirectionItem, ListDirectionLabel, ListFilter, ListFilterItem, ListSort, ListSortDirection,
    ListSortKey, ListSortKeyItem, ListView, ListViewMenu, list_view_menu,
};
pub use more_on_server::{FolderCounts, HeldCount, MoreOnServer, server_holds_more};
pub use pictures::{decode_data_image, raster_media_type};
pub use places::{account_places, move_source, move_target, sent_ids, sent_mailboxes};
pub use reading::{
    AttachmentRow, DefaultReply, MailPerson, PEOPLE_SHOWN, ReadingOrigin, ReadingSnapshot,
    importance_banner, people_fold, reading_date,
};
pub use reading_stop::{conversation_opens, stop_after_removing_from};
pub use reply::{
    RecipientSuggestion, default_reply, forward_subject, join_emails, parse_addresses,
    reply_recipients, reply_subject,
};
pub use row_hover::row_hover;
pub use row_menu::{
    AccountOffers, MenuMessage, MenuRow, RowMenu, RowMenuItem, row_menu_over, row_menu_with_rules,
};
pub use row_reach::{
    AccountPlaces, Member, MessageKind, RowAction, conversation_reach, flag_target, is_draft,
};
pub use row_submenu::{RowSubmenu, SubmenuItem, labels_submenu};
pub use search::{
    HitFilter, SEARCH_LIMIT, SearchScope, SearchScopeMenu, search_order, search_scope_menu,
    searched,
};
pub use search_form::{RECENT_SEARCHES, SearchDate, SearchForm, forget_search, remember_search};
pub use sender::{address_label, sender_label};
pub use settings::{
    AccountSyncRow, DefaultMailAppOutcome, DefaultMailAppSupport, McpAccountRow, McpSettings,
    PushScope, QuoteSettings, QuoteStyleKind, ResetOutcome, ResetStatus, SendAccountOption,
    SendAccountSetting, SwipeActionKind, SwipeDirection, SwipeSettings, SyncFolderRow,
    SyncSettingsSnapshot, SyncStrategyKind, TimeZoneSnapshot,
};
pub use signature_library::{
    AccountSignatureAssignment, SignatureId, SignatureSlot, Signatures, StoredSignature,
};
pub use signature_rules::{
    SIGNATURE_IMAGE_LIMIT_BYTES, body_images, signature_image, signature_name,
};
pub use signatures::{
    AccountSignatureRow, SignatureChangeKind, SignatureImageRefusal, SignatureOutcome,
    SignatureRefusal, SignatureResult, SignatureRow, SignatureSlotKind, SignatureWork,
    SignaturesView,
};
pub use sync_progress::{
    AccountSyncProgress, RequestedRefresh, SyncProgressSnapshot, ThrottledAccount,
};
pub use text::{plain_text, preview_line};
