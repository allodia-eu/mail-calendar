//! `mailcal-viewmodel`: the pure view-models for Allodia Mail & Calendar.
//!
//! Immutable snapshots a host renders, projected from the engine's domain types
//! (`engine_api::Message`/`Mailbox`/`Event`). They carry no
//! runtime, no engine handle, and no FFI; state lives in the engine, grouping and
//! ordering live here, so both native renderers (SwiftUI/Compose) share one
//! definition. [`mailcal_app`](../mailcal_app/index.html) drives the
//! engine and calls `view::build`/`calendar::build` to refresh these.
//!
//! Features: `engine` (default) brings every projection that reads `engine-api` items. Without
//! it the crate is the folder projection ([`sorted_folder_rows`]), the move rules
//! ([`move_target`], [`conversation_move_to_role`]), the row menu ([`row_menu_over`]) with the
//! buttons a row shows under a pointer ([`row_hover`]), the command bar ([`command_bar_over`]), the
//! reading pane's next stop ([`stop_after_removing_from`]), what a search covers and its order
//! ([`searched`], [`search_order`]) and the modules beside them, over `engine-core` types and
//! the pure `engine-html`, which builds for `wasm32-unknown-unknown`. The settings rules every host
//! applies the same way build there too: what a signature may hold ([`signature_name`],
//! [`signature_image`], [`body_images`]), what counts as a picture ([`raster_media_type`]), the
//! signature library and its slots ([`Signatures`]) and the display values ([`WeekStart`],
//! [`Appearance`]). A host stores them its own way. `serde` derives `Serialize` and `Deserialize`
//! on their types.

#[cfg(feature = "engine")]
pub mod attendee;
pub mod automatic_replies;
pub mod avatar;
#[cfg(feature = "engine")]
pub mod calendar;
pub mod color;
mod command_bar;
pub mod connectivity;
#[cfg(feature = "engine")]
pub mod contacts;
#[cfg(feature = "engine")]
pub mod contacts_pane;
mod conversation_move;
mod display_values;
mod folder_actions;
#[cfg(feature = "engine")]
mod folder_changes;
mod folders;
#[cfg(feature = "engine")]
pub mod invitation;
mod label_name;
mod label_picker;
mod label_rows;
pub mod labels;
pub mod labels_page;
mod list_rows;
pub mod list_view;
mod more_on_server;
mod move_submenu;
#[cfg(feature = "engine")]
mod outbox;
mod pictures;
mod places;
#[cfg(feature = "engine")]
pub mod reading;
mod reading_stop;
mod row_hover;
mod row_menu;
mod row_menu_offers;
mod row_reach;
mod row_submenu;
pub mod rules;
#[cfg(feature = "engine")]
pub mod scheduling;
pub mod search;
mod search_form;
pub mod sender;
pub mod settings;
mod signature_library;
mod signature_rules;
pub mod signatures;
pub mod sync_progress;
pub mod text;
#[cfg(feature = "engine")]
pub mod view;
#[cfg(feature = "engine")]
mod view_labels;
#[cfg(feature = "engine")]
mod view_order;
#[cfg(feature = "engine")]
mod view_rows;
pub mod writing_style;

#[cfg(feature = "engine")]
pub use attendee::{EventAttendee, EventAttendeeRole, effective_response, event_attendees};
pub use avatar::Avatar;
#[cfg(feature = "engine")]
pub use calendar::{CalendarSnapshot, EventRow};
#[cfg(feature = "engine")]
pub use command_bar::command_bar;
#[cfg(feature = "engine")]
pub use command_bar::command_bar_offering_of;
pub use command_bar::{Command, CommandBar, CommandItem, command_bar_offering, command_bar_over};
pub use connectivity::ConnectivitySnapshot;
#[cfg(feature = "engine")]
pub use contacts::{ContactCardRef, ContactDetail, ContactRow, ContactValue, ContactsSnapshot};
#[cfg(feature = "engine")]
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
#[cfg(feature = "engine")]
pub use engine_api::Importance;
pub use folder_actions::{
    FolderAction, FolderNameCheck, FolderNotice, FolderProblem, check_folder_name,
    mark_label_folders, stamp_folder_actions,
};
#[cfg(feature = "engine")]
pub use folder_changes::{QueuedFolderChange, pending_folder_key, with_folder_changes};
pub use folders::{
    AccountFolderRow, FolderDelete, FolderRole, FolderRow, folder_paths, folder_role, inbox_unread,
    mailbox_role_to_folder_role, sorted_folder_rows,
};
#[cfg(feature = "engine")]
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
pub use more_on_server::{FolderCounts, MoreOnServer, server_holds_more};
pub use move_submenu::{FolderStep, MoveFolder, RECENT_MOVES, move_submenu, remember_folder};
#[cfg(feature = "engine")]
pub use outbox::{QueuedRow, QueuedState, queued_rows};
pub use pictures::{decode_data_image, raster_media_type};
pub use places::{account_places, move_source, move_target, sent_ids, sent_mailboxes};
#[cfg(feature = "engine")]
pub use reading::{
    AttachmentRow, DefaultReply, MailPerson, PEOPLE_SHOWN, ReadingOrigin, ReadingSnapshot,
    importance_banner, people_fold, reading_date,
};
#[cfg(feature = "engine")]
pub use reading_stop::stop_after_removing;
pub use reading_stop::{conversation_opens, stop_after_removing_from};
pub use row_hover::row_hover;
#[cfg(feature = "engine")]
pub use row_menu::row_menu;
#[cfg(feature = "engine")]
pub use row_menu::row_menu_with_rules_of;
pub use row_menu::{
    AccountOffers, MenuMessage, MenuRow, RowMenu, RowMenuItem, row_menu_over, row_menu_with_rules,
};
pub use row_reach::{
    AccountPlaces, Member, MessageKind, RowAction, conversation_reach, flag_target,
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
#[cfg(feature = "engine")]
pub use view::{
    AccountMessage, AccountRow, EmptyReason, MailboxListSnapshot, SearchHorizon, ViewMode,
    unified_unread,
};
#[cfg(feature = "engine")]
pub use view_labels::attach_labels;
#[cfg(feature = "engine")]
pub use view_order::mail_order;
