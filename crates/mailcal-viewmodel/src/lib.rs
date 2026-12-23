//! `mailcal-viewmodel`: the pure view-models for Allodia Mail & Calendar over the engine's store.
//!
//! Immutable snapshots a host renders, projected from what [`engine_api`] reads and queues: stored
//! mail rows, mailboxes, events and pending operations. They carry no runtime, no engine handle and
//! no FFI; state lives in the engine, and every rule a projection applies that needs no store is
//! `mailcal-rules`', which a host without one calls directly.
//! [`mailcal_app`](../mailcal_app/index.html) drives the engine and calls
//! [`view::build`]/[`calendar::build`] to refresh these.

pub mod attendee;
pub mod calendar;
mod folder_changes;
pub mod invitation;
mod listed;
mod outbox;
pub mod reading;
pub mod scheduling;
pub mod view;
mod view_labels;
mod view_order;
mod view_rows;

pub use attendee::{EventAttendee, EventAttendeeRole, effective_response, event_attendees};
pub use calendar::{CalendarSnapshot, EventRow};
pub use folder_changes::{QueuedFolderChange, pending_folder_key, with_folder_changes};
pub use invitation::{AttendeeTally, InvitationCard, InvitationKind, ResponseStatus};
pub use listed::{
    command_bar, command_bar_offering_of, conversation_message, row_menu, row_menu_with_rules_of,
    stop_after_removing,
};
pub use outbox::{QueuedRow, QueuedState, queued_rows};
pub use reading::{
    AttachmentRow, DefaultReply, MailPerson, PEOPLE_SHOWN, ReadingOrigin, ReadingSnapshot,
    importance_banner, people_fold, reading_date,
};
pub use view::{
    AccountMessage, AccountRow, EmptyReason, MailboxListSnapshot, SearchHorizon, ViewMode,
    unified_unread,
};
pub use view_labels::attach_labels;
pub use view_order::mail_order;
