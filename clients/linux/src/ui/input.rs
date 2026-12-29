//! Relm4 input messages for the Linux shell.

use std::path::PathBuf;

use mailcal_bindings::{
    AccountCapability, AgentDraft, BulkAction, CommandItem, ContactDetail, ContactEdit,
    ContactTarget, DetectedSetup, ImapAuthOffer, Intent, ListFeedUpdate, MailtoPrefill,
    ReadingSnapshot, SelectedRow, SharePrefill, Surface, ViewMode, save::MessageFileError,
};

use super::{
    allodia_subscription::SubscriptionInput,
    calendar::{CalendarMode, CreateSlot, EventIdentity, PaneInput},
    composer_model::ComposerSubmission,
    composer_open::ComposerOpened,
    composer_pop_out::PoppedOut,
    contacts::{BookInput, CardChoice, EditTarget},
    folder_actions::FolderInput,
    folder_pane::SidebarTarget,
    google::GoogleOutcome,
    imap_signin::{ImapOutcome, ImapPrepared},
    invitation::InvitationAnswer,
    jmap::{JmapOutcome, JmapPrepared},
    mail_actions::{ActionKind, MailActionRequest},
    mailbox::ThreadKey,
    microsoft::MicrosoftOutcome,
    model::OpenedMessage,
    notices::NoticeInput,
    notifications::NotificationTarget,
    outbox::{QueuedAction, QueuedTarget},
    reader::{ComposerHost, ReadingSource},
    row_menu::RowPick,
    selection::SelectMode,
    setup_model::{AccountSubmission, ImapForm, ManualForm},
};
use crate::boot::{BootedApp, LaunchFailure};

pub(crate) enum AppInput {
    /// The core's constructor has returned on its worker thread (`docs/boot-sequence.md`). Every
    /// input that arrived before it was held, and reaches the model after it.
    Booted(Result<BootedApp, LaunchFailure>),
    /// The launch page has been blank for `launch_status_after_ms()`, so it now says what the
    /// wait is for. One that fires after [`Self::Booted`] has nothing left to show.
    LaunchStatusDue,
    /// Retry on the launch page, whose last attempt ended without a core.
    RetryLaunch,
    /// The Sync control was pressed: a refresh someone asked for (`docs/sync-progress.md`).
    SyncPressed,
    /// The calendar's refresh control was pressed.
    RefreshCalendar,
    PeriodicCalendarRefresh,
    SurfaceChanged(Surface),
    /// What the core's list feed answered (`docs/list-feed.md`).
    ListFed(Box<ListFeedUpdate>),
    NetworkReachabilityChanged(bool),
    CheckDeviceTimeZone,
    /// Whether a newer version of the app is installed than the one running.
    NewerVersionInstalled(bool),
    /// A notice's button (`docs/notices.md`).
    Notice(NoticeInput),
    ShowMail,
    ShowCalendar,
    ShowContacts,
    RefreshContacts,
    SearchContacts(String),
    OpenContact(String),
    /// One detail lookup's answer, tagged with the lookup it belongs to so a slower earlier one
    /// cannot land on top of the person the user opened since. `None` means the person is gone.
    ContactOpened(u64, Option<Box<ContactDetail>>),
    /// The writable address books, read off the UI thread when the surface opened; they decide
    /// whether a create is offered at all.
    ContactTargetsLoaded(Vec<ContactTarget>),
    BeginNewContact,
    /// The Edit button beside the open person: straight into the form with one editable card,
    /// into the "which account?" question with several.
    EditOpenContact,
    /// Edit one named card: from the Edit button, or from the question's answer.
    BeginEditContact(String, String),
    /// The Delete button beside the open person: straight to the confirmation with one editable
    /// card, into the "which account?" question with several.
    DeleteOpenContact,
    /// Ask before deleting this person's card, naming its account.
    ConfirmDeleteContact(String, CardChoice),
    /// The confirmation's Delete.
    DeleteContact(EditTarget),
    /// The confirmation was cancelled.
    DismissDeleteContact,
    /// One card's values, read off the UI thread. `None` means the card has gone since.
    ContactCardLoaded(EditTarget, Option<Box<ContactEdit>>),
    /// The editor's Save, carrying the intent the editor already built and validated.
    SubmitContactForm(Box<Intent>),
    DismissContactEditor,
    SetCalendarMode(CalendarMode),
    StepCalendar(i32),
    CalendarToday,
    /// The calendar pane paged its mini month, or a day in it was pressed.
    CalendarPane(PaneInput),
    /// A row of the contacts pane was chosen, or an account's group opened or shut.
    ContactsPane(BookInput),
    ShowCalendarDay(String),
    /// A day of the month was pressed on its own space: the focus goes there, the view stays, and
    /// the flyout opens for a whole-day event on it.
    PickMonthDay(String),
    ToggleAllDay,
    OpenCalendarEvent(EventIdentity),
    BeginNewEvent,
    BeginNewEventAt(CreateSlot),
    /// Edit on the peek or the detail window, for the occurrences the person picked.
    BeginEditEvent(mailcal_bindings::EventEditScope),
    /// "More options" on the flyout: the editor window over its draft as it stands.
    ExpandEventDraft(Box<mailcal_bindings::EventDraft>),
    /// The peek's expand button: the detail window over the event it shows.
    ExpandEventDetail,
    /// Save on the flyout or the editor window. The scope was settled when the editor opened.
    SaveEventDraft(Box<mailcal_bindings::EventDraft>),
    /// Delete on the editor window's action bar, confirmed: what the window edits, in its scope.
    DeleteEventDraft(Box<mailcal_bindings::EventDraft>),
    RequestDeleteEvent(EventIdentity),
    RequestDeleteCurrentEvent,
    DeleteCalendarEvent(EventIdentity),
    DismissCalendarDialog,
    /// The mail-search field, its scope menu, recent searches and form.
    Search(super::search_actions::SearchInput),
    /// The horizon line's route to the setting that decides how far back a search can reach.
    OpenSyncDepthSettings,
    /// Hold one folder one step further back than its account's depth and fetch what that adds.
    /// The account travels with the key, as it does for every folder action.
    FetchOlderMessages {
        account: String,
        key: String,
    },
    /// The list's scroller neared its end with rows still to show: grow the core's window.
    ShowMore,
    /// A pick in the list header's filter and sort menu, or its filter chip.
    SetListView(super::list_view_menu::ListViewChange),
    /// Whether the list groups messages into conversations, picked in Settings.
    SetViewMode(ViewMode),
    /// Open a message from its list row: a draft resumes in a composer, told by the row's own
    /// `draft` wherever it is listed (`docs/drafts.md`).
    OpenListedMessage {
        message: Box<OpenedMessage>,
        draft: bool,
    },
    /// Open a conversation: expand it and open its newest message (`docs/row-actions.md`,
    /// rule 8).
    OpenConversation(ThreadKey),
    /// An item picked on a row's menu.
    RowMenuPick(Box<RowPick>),
    /// A label pressed on a row, or Labels… chosen (`docs/labels.md`).
    Label(super::label_picker::LabelInput),
    /// Open one message in a window of its own: a double-click on its row, or the named item on
    /// the row's menu (`docs/reading-window.md`). Opening a row whose window is already up brings
    /// that window forward rather than raising a second one on the same mail.
    OpenMessageInWindow(Box<OpenedMessage>),
    /// A reading window has gone, by the id the core holds its body under. The host forgets the
    /// header and the core drops the body; a closed window may not keep either.
    CloseReadingWindow(String),
    /// A composer window has gone: sent, discarded, or closed, which leaves its draft in Drafts.
    CloseComposerWindow(u64),
    SetThreadExpanded {
        thread: ThreadKey,
        expanded: bool,
    },
    /// A click on the row at `index` of the snapshot, with what the modifiers made it mean.
    ///
    /// The index, not the row: the gesture reads a position out of the `GtkListView` and the model
    /// resolves it against the snapshot it is holding, so no widget has to carry a message key.
    SelectRow {
        index: usize,
        mode: SelectMode,
    },
    /// Select every row the list is showing, which is the loaded window rather than the whole
    /// folder (`docs/list-selection.md`, rule 10).
    SelectAllRows,
    ClearSelection,
    /// A command bar item picked, run over the selection as the same row menu item would be
    /// (`docs/command-bar.md`, rule 1). A permanent delete asks first and arrives back as
    /// [`Self::PerformRowsAction`].
    BarPick(Box<CommandItem>),
    /// The list's Delete key: the bar's Delete over the selection, whatever it is there.
    DeleteSelection,
    /// Run one action the user has already confirmed over the rows it named. Emitted only by the
    /// permanent-delete confirmation, so a pending dialog can never be mistaken for consent.
    PerformRowsAction {
        rows: Vec<SelectedRow>,
        action: BulkAction,
    },
    PerformMailAction(Box<MailActionRequest>),
    PerformOpenedMailAction {
        source: ReadingSource,
        action: ActionKind,
    },
    DismissPermanentDelete,
    ActivateSidebar(SidebarTarget),
    SetAccountExpanded {
        account: String,
        expanded: bool,
    },
    /// Open or shut the folders filed inside one folder. The account travels with the key, as it
    /// does for a folder's own activation: a folder key is unique only within its account.
    SetFolderExpanded {
        account: String,
        key: String,
        expanded: bool,
    },
    /// Show the Outbox: every account's unsent messages, in one list.
    ShowOutbox,
    /// Change the folder tree, or file dropped mail (`docs/folder-pane.md`, rules 22 to 29).
    Folder(FolderInput),
    /// Send now, withdraw, or reopen one queued message (`docs/sending.md`).
    QueuedSendAction {
        target: QueuedTarget,
        action: QueuedAction,
    },
    /// Answer the invitation the named reader's message carries. The **message** is named where
    /// this is dispatched, never the event: the answer goes out as the address the invitation
    /// matched, and only the core knows the address set (`docs/invitations.md` §4).
    RespondToInvitation(ReadingSource, Box<InvitationAnswer>),
    /// Answer a meeting from its event in the calendar: the event, the answer, and the localised
    /// subject for a reply the core emails itself.
    RespondToEvent(
        crate::ui::calendar::EventIdentity,
        mailcal_bindings::InvitationResponse,
        String,
    ),
    LoadRemoteImages(ReadingSource),
    /// The sun/moon button: flips whether messages are drawn on a dark background while the app is
    /// dark, the preference Settings → Reading also shows (`docs/reading-dark-mode.md`).
    ToggleDarkMessages,
    RetryOpen(ReadingSource),
    OpenMailto(Box<MailtoPrefill>),
    /// A new message to a person in a reader's header: the reader decides where it opens, as for
    /// a reply (the pane's replaces the pane, a window's opens a composer window).
    NewMessageTo {
        source: ReadingSource,
        prefill: Box<MailtoPrefill>,
    },
    OpenShare(Box<SharePrefill>),
    /// A message file the desktop handed over to open read-only in a reading window of its own
    /// (`docs/os-integration.md`, "Opening a message file").
    OpenMessageFile(PathBuf),
    /// The core has read a message file into the window `window`, with its body, or refused it.
    /// `from_desktop` when the desktop handed the file over, rather than Open on an attachment.
    MessageFileOpened {
        window: String,
        result: Result<Box<ReadingSnapshot>, MessageFileError>,
        from_desktop: bool,
    },
    OpenAgentDraft(Box<AgentDraft>),
    BeginNew,
    /// Reply to what the named reader has open, `all` for reply-all. The reader decides where the
    /// draft goes: the pane's reply replaces the pane, a window's opens a composer window
    /// (`docs/reading-window.md`).
    BeginReply {
        source: ReadingSource,
        all: bool,
    },
    BeginForward(ReadingSource),
    /// What the core opened a composer with, asked off the GTK thread. The composer opens on this
    /// rather than on the input that asked: on screen before its files arrived, it could be sent
    /// or saved without them. `Err` is said, never shown as an empty composer, which on a stored
    /// draft would replace it on its next save.
    ComposerOpened(Box<ComposerOpened>),
    /// The composer's Discard button: its host, and whether anything was written in it.
    DiscardComposer(ComposerHost, bool),
    /// Leaving a composer nothing was written in: close it, then take any waiting navigation.
    ComposerUntouched(ComposerHost),
    /// Leaving a composer that was written in: save and close it, then take any navigation.
    LeaveComposer(Box<ComposerSubmission>),
    /// The pane's composer's pop-out button, with everything the composer held: open it again in
    /// a window of its own, on the same composition (`docs/reading-window.md`).
    PopOutComposer(Box<PoppedOut>),
    /// The pop-out button could not read the composer's document, so nothing moved.
    ComposerPopOutFailed,
    /// The "Discard draft?" question's Discard: throw the draft away.
    DiscardDraft,
    /// The question's Keep editing: leave the composer as it was.
    KeepEditing,
    SubmitComposer(Box<ComposerSubmission>),
    /// Store the composer's message in Drafts over this composition's previous save. The Save
    /// button and the idle timer both emit it; the core cannot tell them apart (`docs/drafts.md`).
    SaveComposerDraft(Box<ComposerSubmission>),
    SaveAttachment {
        source: ReadingSource,
        id: u32,
        destination: PathBuf,
    },
    OpenAttachment {
        source: ReadingSource,
        id: u32,
        file_name: String,
    },
    AttachmentSaved(bool),
    /// Write every attachment of the named reader's message into the folder the user picked.
    /// `done` is told when the save ends, however it ends, so the button stops spinning.
    SaveAllAttachments {
        source: ReadingSource,
        directory: PathBuf,
        done: futures::channel::oneshot::Sender<()>,
    },
    AttachmentsSaved(bool),
    /// Write the named reader's message out as the file the user just named.
    ExportMessage {
        source: ReadingSource,
        destination: PathBuf,
    },
    MessageExported(bool),
    /// Make a rule from the message the named reader has open.
    CreateRuleFrom(ReadingSource),
    /// A print the dialog accepted could not be laid out or handed to the printer.
    PrintFailed,
    AttachmentDecoded(Result<PathBuf, ()>),
    /// The desktop refused to open a decoded attachment; the portal's answer, which arrives
    /// after the launch rather than from it.
    AttachmentOpenFailed,
    WebViewReady,
    WebViewUnavailable,
    /// The reading document has painted, so the pane may reveal it. Carries nothing: its whole
    /// job is to provoke the render that swaps the canvas for the page.
    ReadingBodyPainted,
    OpenSettings,
    /// Puts Settings on screen at a category: where a remedy sends the person.
    OpenSettingsAt(crate::ui::settings::Category),
    OpenAccountSetup,
    /// Opens setup as the required first-account screen, card and all; only the showcase asks.
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    RestartAccountSetup,
    /// Back from the second step to the address, which stays as typed.
    AccountSetupBack,
    /// A pick on the link step: which picker, and which of its options (`None` for none).
    SetupLinkPicked(usize, Option<usize>),
    /// The link step is done: link what is picked, or skip.
    SetupLinksDone(bool),
    /// "Add another account" from the link step.
    SetupAddLinkedAccount,
    /// The link step's offer of the servers found beside a JMAP server, as an account of their own.
    SetupBesideAccount,
    /// What a just signed-in account is used for, of the uses its server offered.
    SetupUsesChosen(Vec<mailcal_bindings::AccountCapability>),
    /// Those choices are stored for the account (first); the flow goes on to the link step of the
    /// account it came from (second), or ends.
    SetupUsesApplied(String, String),
    /// The account needs no name asked; the next one waiting is.
    SenderNameNotNeeded,
    CancelAccountSetup,
    ManualAccountSetup(String),
    EditDetectedManually,
    SelectAccountKind(Box<ManualForm>),
    ProbeManualJmapSignIn(Box<ManualForm>),
    DetectAccount(String),
    AccountDetected(String, Box<DetectedSetup>),
    JmapOAuthAvailable {
        email: String,
        server_url: String,
        available: bool,
    },
    SubmitAccount(Box<AccountSubmission>),
    /// A manual add finished: the account's id, or why it failed. The id is what raises the
    /// "your name" step, so a route that cannot report one raises nothing.
    AccountAdded(Result<String, super::setup_model::ConnectFailure>),
    /// The add screen's offer to an account already set up, as one input.
    AlreadySetUp(super::setup_already_set_up::ExistingInput),
    /// The provider answered what it already calls this person, so the "your name" step can
    /// open seeded. Carried back from a worker thread because the read is a provider round
    /// trip; empty is the ordinary IMAP answer and means *ask*.
    SenderNameSuggested {
        account: String,
        suggestion: String,
    },
    /// Set the name an account's outgoing mail is sent under; empty clears it. Passed through
    /// unchanged, the core sanitises it (`docs/sending.md`).
    SetAccountSenderName {
        account: String,
        name: String,
    },
    /// Close the "your name" step without setting one: the account keeps sending as a bare
    /// address.
    DismissSenderNamePrompt,
    /// The address to sign in, and what the account is used for.
    StartGoogleLogin(String, Option<Vec<AccountCapability>>),
    CancelGoogleLogin,
    GoogleCallbackReceived(u64),
    GoogleFinished(u64, GoogleOutcome),
    /// The address to sign in, and what the account is used for.
    StartMicrosoftLogin(String, Option<Vec<AccountCapability>>),
    CancelMicrosoftLogin,
    MicrosoftCallbackReceived(u64),
    MicrosoftFinished(u64, MicrosoftOutcome),
    StartJmapLogin(String, String),
    ProbeManualImapSignIn(Box<ManualForm>),
    ImapAuthAnswered {
        email: String,
        imap_host: String,
        offer: Box<ImapAuthOffer>,
    },
    StartImapLogin(Box<ImapForm>),
    CancelImapLogin,
    /// A sign-in with Nextcloud from setup (`super::setup_nextcloud`).
    SetupNextcloud(super::setup_nextcloud::SetupNextcloudInput),
    ImapPrepared(u64, Result<Box<ImapPrepared>, String>),
    ImapCallbackReceived(u64),
    ImapFinished(u64, ImapOutcome),
    CancelJmapLogin,
    JmapPrepared(u64, Result<Box<JmapPrepared>, String>),
    JmapCallbackReceived(u64),
    JmapFinished(u64, JmapOutcome),
    StartAllodiaSignIn,
    StartAllodiaRegistration,
    ManageAllodiaAccount,
    CancelAllodiaSignIn,
    SignOutOfAllodia,
    /// Everything the subscription section asks for, in one variant: it is one screen's
    /// traffic.
    AllodiaSubscription(SubscriptionInput),
    /// The Settings sidebar moved to a page. Records it so a later redraw rebuilds on the
    /// page the person is looking at rather than the one the model last named.
    SettingsCategoryShown(crate::ui::settings::Category),
    /// Set up an account one of the person's other devices offered, on the route its record
    /// names rather than one re-derived from the address.
    SetUpOfferedAccount(Box<mailcal_bindings::AllodiaAccountOffer>),
    /// Settings → Accounts' account pages, as one input.
    Accounts(crate::ui::account_settings::AccountsInput),
    AnalyticsDecided(bool),
    CollectNewMail,
    BackgroundFinished,
    /// A click on a new-mail notification, which names the message it was raised for.
    OpenNotifiedMessage(Box<NotificationTarget>),
    /// A click on a notification that names no message: the overflow summary, which stands for
    /// mail it does not list, so it brings the app forward and nothing more.
    ShowFromNotification,
}

/// The name each input logs under.
#[path = "input_names.rs"]
mod names;
