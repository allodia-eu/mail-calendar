//! `mailcal-viewmodel`: the pure view-models for Allodia Mail & Calendar over the engine's store.
//!
//! Immutable snapshots a host renders, projected from what [`engine_api`] reads and queues: stored
//! mail rows, mailboxes, pending operations and busy answers. They carry no runtime, no engine
//! handle and no FFI; state lives in the engine, and every rule a projection applies that needs no
//! store is `mailcal-rules`', which a host without one calls directly.
//! [`mailcal_app`](../mailcal_app/index.html) drives the engine and calls
//! [`view::build`] to refresh these.

mod folder_changes;
mod list_changes;
mod listed;
mod outbox;
pub mod scheduling;
pub mod view;
mod view_labels;
mod view_order;
mod view_rows;

pub use folder_changes::{QueuedFolderChange, pending_folder_key, with_folder_changes};
pub use list_changes::{Changes, RowOp, Window, as_drawn, row_identity, row_ops};
pub use listed::{
    command_bar, command_bar_offering_of, conversation_message, row_menu, row_menu_with_rules_of,
    stop_after_removing,
};
pub use outbox::{QueuedRow, QueuedState, queued_rows};
pub use view::{
    AccountMessage, AccountRow, EmptyReason, MailboxListSnapshot, SearchHorizon, ViewMode,
    unified_unread,
};
pub use view_labels::attach_labels;
pub use view_order::{mail_order, newest_first};
pub use view_rows::{conversation_row, message_row};
