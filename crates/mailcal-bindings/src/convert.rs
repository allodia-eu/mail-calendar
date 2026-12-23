//! `From` conversions between the FFI mirror types (defined in [`crate`]) and the pure
//! `mailcal-app` / `mailcal-rules` / `mailcal-viewmodel` types: intents, and the calendar and
//! reading surfaces. Three sibling modules carry the rest: the **mailbox list** and its rows in
//! `convert_mailbox`, the **settings surface** (timezone, grouping, quote style, swipe actions,
//! per-account sync rows) in `convert_settings`, and an account's **standing** (sync progress,
//! connectivity) in `convert_status`. Split out of `lib.rs` to keep each file under the 500-line
//! limit; no FFI macros live here, so the generated bindings are unaffected. The observer adapters
//! ([`ObserverBridge`], [`DebouncedObserver`]) live in [`crate::observer`].

use mailcal_app::{
    BulkAction as AppBulkAction, CalendarWriteStatus as AppCalendarWriteStatus,
    ContactWriteStatus as AppContactWriteStatus, ContactsIntent as AppContactsIntent, FolderRef,
    Intent as AppIntent, InvitationResponse as AppInvitationResponse, MessageRef,
    OutboxIntent as AppOutboxIntent, QueuedRef, ReaderId as AppReaderId, RowRef,
    SendStatus as AppSendStatus, Surface as AppSurface, ThreadRef,
};
use mailcal_rules::{CalendarSnapshot as AppCalendarSnapshot, EventRow as AppEventRow};

use crate::{
    BulkAction, CalendarSnapshot, CalendarWriteStatus, ContactWriteStatus, EventRow, Intent,
    InvitationResponse, OutboxIntent, SelectedRow, SendStatus, Surface,
    convert_events::event_intent, convert_folders::folder_intent,
};

mod message_labels;

impl From<AppInvitationResponse> for InvitationResponse {
    fn from(response: AppInvitationResponse) -> Self {
        match response {
            AppInvitationResponse::Accept => Self::Accept,
            AppInvitationResponse::Tentative => Self::Tentative,
            AppInvitationResponse::Decline => Self::Decline,
        }
    }
}

impl From<InvitationResponse> for AppInvitationResponse {
    fn from(response: InvitationResponse) -> Self {
        match response {
            InvitationResponse::Accept => Self::Accept,
            InvitationResponse::Tentative => Self::Tentative,
            InvitationResponse::Decline => Self::Decline,
        }
    }
}

impl From<AppSurface> for Surface {
    fn from(surface: AppSurface) -> Self {
        match surface {
            AppSurface::MailboxList => Self::MailboxList,
            AppSurface::Calendar => Self::Calendar,
            AppSurface::Settings => Self::Settings,
            AppSurface::OtherDevices => Self::OtherDevices,
            AppSurface::AccountPage => Self::AccountPage,
            AppSurface::Allodia => Self::Allodia,
            AppSurface::Signatures => Self::Signatures,
            AppSurface::WritingStyle => Self::WritingStyle,
            AppSurface::Rules => Self::Rules,
            AppSurface::Labels => Self::Labels,
            AppSurface::AutomaticReplies => Self::AutomaticReplies,
            AppSurface::Scheduling => Self::Scheduling,
            AppSurface::ReplyDraft => Self::ReplyDraft,
            AppSurface::AiEndpoint => Self::AiEndpoint,
            AppSurface::Reading => Self::Reading,
            AppSurface::Sending => Self::Sending,
            AppSurface::SyncProgress => Self::SyncProgress,
            // Every connectivity fact, and every question the core holds, reaches a host as a
            // notice.
            AppSurface::Connectivity
            | AppSurface::InvitationReply
            | AppSurface::UnfiledCopy
            | AppSurface::Notices => Self::Notices,
            AppSurface::CalendarStatus => Self::CalendarStatus,
            AppSurface::ComposeRequest => Self::ComposeRequest,
            AppSurface::DraftStatus => Self::DraftStatus,
            AppSurface::Contacts => Self::Contacts,
            AppSurface::ContactsStatus => Self::ContactsStatus,
        }
    }
}

impl From<BulkAction> for AppBulkAction {
    fn from(action: BulkAction) -> Self {
        match action {
            BulkAction::MarkRead => Self::MarkRead,
            BulkAction::MarkUnread => Self::MarkUnread,
            BulkAction::Flag => Self::Flag,
            BulkAction::Unflag => Self::Unflag,
            BulkAction::Archive => Self::Archive,
            BulkAction::Delete => Self::Delete,
            BulkAction::PermanentlyDelete => Self::PermanentlyDelete,
        }
    }
}

impl From<AppSendStatus> for SendStatus {
    fn from(status: AppSendStatus) -> Self {
        match status {
            AppSendStatus::Idle => Self::Idle,
            AppSendStatus::Sending => Self::Sending,
            AppSendStatus::Sent => Self::Sent,
            AppSendStatus::SentNotFiled => Self::SentNotFiled,
            AppSendStatus::Queued => Self::Queued,
            AppSendStatus::Unconfirmed => Self::Unconfirmed,
            AppSendStatus::NotSent => Self::NotSent,
            AppSendStatus::Failed => Self::Failed,
        }
    }
}

impl From<AppContactWriteStatus> for ContactWriteStatus {
    fn from(status: AppContactWriteStatus) -> Self {
        match status {
            AppContactWriteStatus::Idle => Self::Idle,
            AppContactWriteStatus::Saving => Self::Saving,
            AppContactWriteStatus::Saved => Self::Saved,
            AppContactWriteStatus::NotSaved => Self::NotSaved,
            AppContactWriteStatus::Unconfirmed => Self::Unconfirmed,
            AppContactWriteStatus::Invalid => Self::Invalid,
            AppContactWriteStatus::Deleting => Self::Deleting,
            AppContactWriteStatus::Deleted => Self::Deleted,
            AppContactWriteStatus::NotDeleted => Self::NotDeleted,
            AppContactWriteStatus::DeleteUnconfirmed => Self::DeleteUnconfirmed,
        }
    }
}

impl From<AppCalendarWriteStatus> for CalendarWriteStatus {
    fn from(status: AppCalendarWriteStatus) -> Self {
        match status {
            AppCalendarWriteStatus::Idle => Self::Idle,
            AppCalendarWriteStatus::Saving => Self::Saving,
            AppCalendarWriteStatus::Saved => Self::Saved,
            AppCalendarWriteStatus::NotSaved => Self::NotSaved,
            AppCalendarWriteStatus::Unconfirmed => Self::Unconfirmed,
        }
    }
}

impl TryFrom<Intent> for AppIntent {
    /// A key-routed intent's `account` id or provider `key` was malformed, so a typed
    /// [`MessageRef`]/[`EventRef`](mailcal_app::EventRef) couldn't be built. In practice
    /// impossible: the host passes back a row's own account and key: so the
    /// [`dispatch`](crate::MailcalApp::dispatch) caller drops such an intent rather than
    /// risk routing the action to the wrong account.
    type Error = String;

    fn try_from(intent: Intent) -> Result<Self, Self::Error> {
        // Bind account + key into one typed reference at this single boundary, so no
        // downstream code can pair a key with the wrong account (or carry one without the
        // other). A malformed pair is dropped rather than misrouted.
        let message = |account: String, key: String| {
            MessageRef::from_parts(&account, key)
                .ok_or_else(|| "invalid message reference".to_owned())
        };
        let folder = |account: String, key: String| {
            FolderRef::from_parts(&account, key)
                .ok_or_else(|| "invalid folder reference".to_owned())
        };
        let thread = |account: String, thread_id: String| {
            ThreadRef::from_parts(&account, thread_id)
                .ok_or_else(|| "invalid thread reference".to_owned())
        };
        Ok(match intent {
            Intent::RefreshMail => Self::RefreshMail,
            Intent::SetViewMode { mode } => Self::SetViewMode(mode.into()),
            Intent::SetListSort { sort } => Self::SetListSort(sort.into()),
            Intent::SetListFilter { filter } => Self::SetListFilter(filter.map(Into::into)),
            Intent::Search { query } => Self::Search(query),
            Intent::SubmitSearch { query } => Self::SubmitSearch(query),
            Intent::ForgetSearch { query } => Self::ForgetSearch(query),
            Intent::SetSearchScope { scope } => Self::SetSearchScope(scope.into()),
            Intent::SelectAccount { account } => Self::SelectAccount(account),
            Intent::SetAccountExpanded { account, expanded } => {
                Self::SetAccountExpanded { account, expanded }
            }
            Intent::SetUnifiedExpanded { expanded } => Self::SetUnifiedExpanded { expanded },
            Intent::SetFolderExpanded {
                account,
                key,
                expanded,
            } => Self::SetFolderExpanded {
                folder: folder(account, key)?,
                expanded,
            },
            Intent::SetAccountSenderName { account, name } => {
                Self::SetAccountSenderName { account, name }
            }
            Intent::SelectFolder { account, key } => Self::SelectFolder {
                folder: folder(account, key)?,
            },
            Intent::FetchOlderMessages { account, key } => Self::FetchOlderMessages {
                folder: folder(account, key)?,
            },
            Intent::ShowMore => Self::ShowMore,
            Intent::OpenMessage { account, key } => Self::OpenMessage {
                reader: AppReaderId::Pane,
                message: message(account, key)?,
            },
            Intent::OpenMessageInWindow {
                window,
                account,
                key,
            } => Self::OpenMessage {
                reader: AppReaderId::Window(window),
                message: message(account, key)?,
            },
            Intent::SubmitMail { to, subject, body } => Self::SubmitMail { to, subject, body },
            Intent::RefreshCalendar => Self::RefreshCalendar,
            Intent::Outbox { intent } => Self::Outbox(outbox_intent(intent)?),
            Intent::Folders { intent } => Self::Folders(folder_intent(intent)?),
            Intent::MessageLabels { intent } => message_labels::message_labels_intent(intent)?,
            // `dispatch` handles these itself, before converting.
            Intent::AccountPage { .. }
            | Intent::Allodia { .. }
            | Intent::MeetingServices { .. }
            | Intent::Preferences { .. }
            | Intent::Signature { .. }
            | Intent::Rules { .. }
            | Intent::Labels { .. }
            | Intent::AutomaticReplies { .. }
            | Intent::Scheduling { .. }
            | Intent::Ai { .. }
            | Intent::Mcp { .. } => {
                return Err(
                    "an account page, Allodia, meeting service, preference, signature, mail rule, \
                     label, automatic reply, scheduling, writing assistant or assistant access \
                     change is the binding's own"
                        .to_owned(),
                );
            }
            Intent::ResetDatabase => Self::ResetDatabase,
            Intent::DismissComposeRequest => Self::DismissComposeRequest,
            Intent::RefreshContacts => Self::Contacts(AppContactsIntent::RefreshContacts),
            Intent::SearchContacts { query } => {
                Self::Contacts(AppContactsIntent::SearchContacts { query })
            }
            Intent::SelectAddressBook { book } => {
                Self::Contacts(AppContactsIntent::SelectAddressBook {
                    book: book.map(Into::into),
                })
            }
            Intent::CreateContact {
                account,
                address_book,
                edit,
            } => Self::Contacts(AppContactsIntent::CreateContact {
                account,
                address_book,
                edit: edit.into(),
            }),
            Intent::UpdateContact {
                person,
                account,
                card,
                edit,
            } => Self::Contacts(AppContactsIntent::UpdateContact {
                person,
                account,
                card,
                edit: edit.into(),
            }),
            Intent::DeleteContact {
                person,
                account,
                card,
            } => Self::Contacts(AppContactsIntent::DeleteContact {
                person,
                account,
                card,
            }),
            Intent::MarkRead { account, key, read } => Self::MarkRead {
                message: message(account, key)?,
                read,
            },
            Intent::SetFlagged {
                account,
                key,
                flagged,
            } => Self::SetFlagged {
                message: message(account, key)?,
                flagged,
            },
            Intent::Delete { account, key } => Self::Delete {
                message: message(account, key)?,
            },
            Intent::PermanentlyDelete { account, key } => Self::PermanentlyDelete {
                message: message(account, key)?,
            },
            Intent::Archive { account, key } => Self::Archive {
                message: message(account, key)?,
            },
            Intent::ArchiveThread { account, thread_id } => Self::ArchiveThread {
                thread: thread(account, thread_id)?,
            },
            Intent::ActOnSelection { rows, action } => Self::ActOnSelection {
                // A malformed row drops the whole intent rather than acting on the rest: a
                // selection is one command, and archiving four of five rows silently is worse
                // than archiving none.
                rows: rows
                    .into_iter()
                    .map(|row| match row {
                        SelectedRow::Message { account, key } => {
                            message(account, key).map(RowRef::Message)
                        }
                        SelectedRow::Thread {
                            account,
                            thread_id: id,
                        } => thread(account, id).map(RowRef::Thread),
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                action: action.into(),
            },
            Intent::MarkAsSpam { account, key } => Self::MarkAsSpam {
                message: message(account, key)?,
            },
            Intent::MarkAsNotSpam { account, key } => Self::MarkAsNotSpam {
                message: message(account, key)?,
            },
            Intent::Events { intent } => Self::Events(event_intent(intent)?),
            Intent::RespondToInvitation {
                account,
                key,
                response,
                comment,
                notify_organizer,
                reply_subject,
            } => Self::RespondToInvitation {
                message: message(account, key)?,
                response: response.into(),
                comment,
                notify_organizer,
                reply_subject,
            },
            Intent::RetryUnfiledCopy => Self::RetryUnfiledCopy,
            Intent::DismissUnfiledCopy => Self::DismissUnfiledCopy,
            Intent::AnswerReplyPrompt {
                send,
                remember,
                reply_subject,
            } => Self::AnswerReplyPrompt {
                send,
                remember,
                reply_subject,
            },
            Intent::ReportNetworkReachable { reachable } => Self::ReportNetworkReachable(reachable),
            Intent::ReportDeviceWoke => Self::ReportDeviceWoke,
            // The binding layer keeps the notices' state, and answers these before converting.
            Intent::Notices { .. } => return Err("a notice intent has no core form".to_owned()),
            Intent::ReportDeviceTimeZone { id } => Self::ReportDeviceTimeZone(id),
            Intent::SetTimeZone { id } => Self::SetTimeZone(id),
            Intent::AcceptTimeZoneChange => Self::AcceptTimeZoneChange,
            Intent::DismissTimeZoneChange => Self::DismissTimeZoneChange,
        })
    }
}

impl From<AppEventRow> for EventRow {
    fn from(row: AppEventRow) -> Self {
        Self {
            account: row.account,
            key: row.key,
            title: row.title,
            start: row.start,
            can_write: row.can_write,
            participation: row.participation.into(),
            has_conference: row.has_conference,
        }
    }
}

impl From<AppCalendarSnapshot> for CalendarSnapshot {
    fn from(snapshot: AppCalendarSnapshot) -> Self {
        Self {
            events: snapshot.events.into_iter().map(EventRow::from).collect(),
            timezone: snapshot.timezone,
        }
    }
}

/// Binds each Outbox action's account id and op id into one [`QueuedRef`] at the boundary,
/// so no action can carry an op id without (or mismatched against) the account whose queue
/// holds it.
fn outbox_intent(intent: OutboxIntent) -> Result<AppOutboxIntent, String> {
    let queued = |account: &str, op: u64| {
        QueuedRef::from_parts(account, op)
            .ok_or_else(|| format!("invalid queued-send reference for account {account:?}"))
    };
    Ok(match intent {
        OutboxIntent::Show => AppOutboxIntent::Show,
        OutboxIntent::Cancel { account, op } => AppOutboxIntent::Cancel(queued(&account, op)?),
        OutboxIntent::SendNow { account, op } => AppOutboxIntent::SendNow(queued(&account, op)?),
        OutboxIntent::Edit {
            account,
            op,
            staging_directory,
        } => AppOutboxIntent::Edit {
            queued: queued(&account, op)?,
            staging_directory,
        },
        OutboxIntent::ConfirmSent { account, op } => {
            AppOutboxIntent::ConfirmSent(queued(&account, op)?)
        }
        OutboxIntent::ConfirmNotSent { account, op } => {
            AppOutboxIntent::ConfirmNotSent(queued(&account, op)?)
        }
    })
}

impl From<mailcal_account::ReplyFallback> for crate::ReplyFallbackChoice {
    fn from(choice: mailcal_account::ReplyFallback) -> Self {
        match choice {
            mailcal_account::ReplyFallback::Ask => Self::Ask,
            mailcal_account::ReplyFallback::Always => Self::Always,
            mailcal_account::ReplyFallback::Never => Self::Never,
        }
    }
}

impl From<crate::ReplyFallbackChoice> for mailcal_account::ReplyFallback {
    fn from(choice: crate::ReplyFallbackChoice) -> Self {
        match choice {
            crate::ReplyFallbackChoice::Ask => Self::Ask,
            crate::ReplyFallbackChoice::Always => Self::Always,
            crate::ReplyFallbackChoice::Never => Self::Never,
        }
    }
}
