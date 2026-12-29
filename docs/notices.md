# Notices: cross-platform contract

**Scope.** Every standing "something needs your attention" message: a state that holds until
something changes, often with a remedy. Not a *moment* (sent, queued, an undo after a swipe), which
is transient and never stacks, and not the *status line* ([`sync-progress.md`](sync-progress.md)),
which is ambient progress nobody asked about.

**Principle.** The core decides what is shown, in what order and for whom; a client decides only
where its platform puts it. Two platforms showing the same moment show the same notice first.

## The rules

| # | Rule | Why |
|---|---|---|
| 1 | **The core decides every notice**: whether it exists, its kind, severity, screens, account, action and rank, all in `NoticesSnapshot`, pulled after `Surface::Notices`. A client never infers a notice from an error, a field or a string. | Four clients deciding the same facts drew them with four severities, on different screens, and two facts on none. |
| 2 | **One notice is prominent per screen.** The first notice whose `screens` include the screen on show is drawn in the platform's prominent place; every other one is reachable from a single Issues entry, never stacked. **Settings is a screen too**: the first `Everywhere` notice is drawn at its top, above whichever category is open, through the same component, and the rest stay behind the window's Issues entry. On an account's page a notice about that account is left out there, because the page lists it (rule 6). | Six banners stacked above a list push the list off a phone, and the one that matters is no easier to find. A setting that could not be saved is said where it was changed, and Settings, a window or sheet over the app, hides the window's own notice. |
| 3 | **Rank is severity, then scope, then age**: Blocked before Degraded before Informational; the whole app before one account; older before newer. The core sorts; a client draws in the order given. | So every platform shows the same notice first. |
| 4 | **Three severities, each with a meaning.** `Blocked`: something the person relies on has stopped. `Degraded`: part of it works. `Informational`: nothing is broken. Only Blocked uses the warning colour, and colour is never the only signal. | A permission gap and a dead sign-in drawn with the same triangle tell the person nothing about which to fix first. |
| 5 | **One notice per account and fact.** Three expired sign-ins are three notices, each with its own button, ranked together; two facts about one account are two notices. | Text naming three accounts above one button that fixes the first is a button that lies. |
| 6 | **The account carries its own notices.** Every notice with an `account` also marks that account's row in the sidebar, and its group heading in the calendar and contacts panes that replace the sidebar's tree ([`calendar-pane.md`](calendar-pane.md), rule 7; [`contacts-pane.md`](contacts-pane.md), rule 3): on one line under the address, never wrapping, the first notice's glyph and its `mark`, a few words with no address (the row already shows it), or `notices_account_count` ("2 issues") when there are several. The full sentences are for the notice itself, the Issues list, the account's Settings page, at whose top they all appear, and the screen reader. Never a tooltip only. | A touch screen has no hover, so a tooltip is text nobody can read; a sentence that repeats the address wraps over three lines of a narrow sidebar. |
| 7 | **One action, typed.** A notice has at most one `NoticeAction`, and a question (rule 8) a second, its other answer (`second_action`); both come from a closed enum the client maps onto a flow it already has: `SignInAgain` (the account's browser sign-in, which also grants what a narrower grant withheld), `OpenAccountSettings`, `SignInToAllodia`, `ConnectZoom` (Settings → Videoconferencing's Connect Zoom,
`MeetingServiceIntent::ConnectZoom`), `Retry` (dispatched as `NoticeIntent::Retry`, for which the core refreshes the notice's screen, which dials the account again, or stores what could not be saved), `Review` (the question whether to allow an account's new server), and the questions' answers, each an intent the client already sends: `FileSentCopy` and `LeaveSentCopy` (`Intent::RetryUnfiledCopy`, `Intent::DismissUnfiledCopy`), `SendReply` and `DontSendReply` (`Intent::AnswerReplyPrompt`, never with `remember`; the subject composed from the notice's `response`), `UseDeviceTimeZone` and `KeepTimeZone` (`Intent::AcceptTimeZoneChange`, `Intent::DismissTimeZoneChange`); and `TurnOffAutomaticReplies`, `Intent::AutomaticReplies` with `AutomaticRepliesIntent::TurnOff` naming the notice's account; and `ViewUpdate` and `RestartToUpdate`, which the Mac download hands to its updater ([`updates.md`](updates.md)). While `running` is set an answer is being carried out, and both buttons are held, and so is Close on a dismissible notice: the core refuses `NoticeIntent::Dismiss` meanwhile, so a remedy that fails is never hidden before it is said (rule 10). The core picks the action: a dead sign-in on a password or token account opens Settings, because there is no browser flow to run, and its `detail` names what to enter again under which heading of the account's page: the password under "Server and sign-in" where the page edits the servers, the password or API token under "Sign-in" for a JMAP account, and a sign-in again under "Sign-in" for a Nextcloud one. **On the account's own page** a notice offers its action only where `action_on_page` is set, which is never for `OpenAccountSettings`: that button would reopen the page it is drawn on. | A client that picks the remedy itself picks a different one per platform. A notice that sends the person to a page, drawn on that page, says neither what to do nor where. |
| 8 | **A question is a notice, not a dialog.** A dialog is kept for a choice the person must make before they can continue. A question is answered, never closed, and the button for its other answer is drawn as the lesser of the two. | A modal at an arbitrary moment interrupts whatever the person was doing, for something that can wait. |
| 9 | **Dismissing is for what already happened.** A notice about a state that holds has `dismissible` false and goes when the state does. One about an event (accounts skipped at launch, a refused folder change) can be closed with `NoticeIntent::Dismiss`, and the core remembers it until the fact goes. **Two exceptions**: a waiting update, which installs whether or not anyone read of it; and an automatic reply being sent is a state the person chose, not a fault, so its notice can be closed, and stays closed, across launches, until that reply changes ([`automatic-replies.md`](automatic-replies.md) rule 16). | Closing "your sign-in no longer works" leaves the sign-in dead and the person without the button. A reply someone set on purpose is not something to fix, and a banner they cannot close for the length of a holiday is one they learn to ignore. |
| 10 | **A failed remedy is said on the notice.** When the action does not complete, the client dispatches `NoticeIntent::RemedyFailed`; the core sets `remedy_failed` and every platform adds the same sentence beside the notice. It stands until the notice goes. A browser the person closed is not a failure and is not reported. A **Retry** is the core's to judge, because only the core knows when the dial or the save it starts has ended: it marks the notice when that ends and the notice still stands. | A sign-in that failed and a sign-in nobody tried look the same otherwise. |
| 11 | **Words come from the catalog, generated.** The core is locale-free, so it names each notice's words rather than writing them: `title`, `detail` (why, under the title, where there is room), `mark` (the account row's few words) and `action_label` are a `NoticeText`, a catalog key and its string arguments, the account named by its address. `mailcal-l10n` generates one `notice(key, args)` lookup per platform over every `notice_` key, so no client keeps a switch of its own. A `notice_` message takes strings only and has no plural form. The few fixed words around a notice (`notices_more`, `notices_account_count`, `notices_remedy_failed`, `notices_issues`, `notices_dismiss`) are ordinary typed accessors. | Seven locales times four clients is where a missing translation hides. |
| 12 | **Announced once.** A notice is announced to assistive technology when it is first raised (a new `id`), not on every redraw, and never at launch as a modal. | A screen reader that repeats a banner on each snapshot is a screen reader the person turns off. |

## What each fact becomes

| Fact | `NoticeKind` | Severity | Screens | Account | Action | Closes |
|---|---|---|---|---|---|---|
| `signin_expired_accounts` | `SignInExpired` | Blocked | Everywhere | ✓ | `SignInAgain`, or `OpenAccountSettings` with a detail naming where for a password or token account (rule 7) | No |
| `insecure_server_accounts` | `InsecureServer { cause, address_editable }` | Blocked | Everywhere | ✓ | `OpenAccountSettings` for a plaintext address, `Retry` where the server led to plaintext | No |
| `mail_reauth_accounts` | `MailReauth` | Blocked | Mail | ✓ | `SignInAgain` | No |
| `calendar_reauth_accounts` | `CalendarReauth` | Degraded | Calendar | ✓ | `SignInAgain` | No |
| `calendar_outages` | `CalendarOutage { problem }` | Degraded | Calendar | ✓ | `Retry` when unreachable, `Review` when the server moved, else `OpenAccountSettings` | No |
| `contacts_outages` | `ContactsOutage { problem }` | Degraded | Contacts | ✓ | as above | No |
| `unreachable_accounts` | `Unreachable` | Degraded | Mail | ✓ | `Retry` | No |
| `offline` | `Offline` | Informational | Everywhere | | none | No |
| `allodia_sign_in_ended` | `AllodiaSignInEnded { address }` | Degraded | Everywhere | | `SignInToAllodia` | No |
| Zoom refused a stored Zoom sign-in often enough to ask | `ZoomSignInEnded { address }` | Degraded | Everywhere | | `ConnectZoom` | No |
| `account_connect_errors` | `AccountsSkipped { count }` | Degraded | Mail | | none | Yes |
| `folder_notice` | `FolderChangeRefused { folder, action, problem }` | Degraded | Mail | ✓ | none | Yes |
| `unfiled_copy` | `SentNotFiled { subject }` | Degraded | Mail | ✓ | `FileSentCopy`, or `LeaveSentCopy` | No |
| `reply_prompt` | `ReplyNotDelivered { summary, organizer, response }` | Degraded | Everywhere | ✓ | `SendReply`, or `DontSendReply` | No |
| `pending_device` | `TimeZoneChanged { zone }` | Informational | Everywhere | | `UseDeviceTimeZone`, or `KeepTimeZone` | No |
| `preferences_not_saved` | `SettingsNotSaved` | Degraded | Everywhere | | `Retry` | No |
| a person declined to have an account's last sign-in stored ([`credential-record.md`](credential-record.md)) | `SignInNotSaved { address }` | Degraded | Everywhere | ✓ | `Retry` | No |
| the same, where the last sign-in is stored and only other changes to the account are not | `AccountChangesNotSaved { address }` | Degraded | Everywhere | ✓ | `Retry` | No |
| the same of a Zoom account's sign-in | `ZoomSignInNotSaved { address }` | Degraded | Everywhere | | `Retry` | No |
| the same of the Allodia account's | `AllodiaSignInNotSaved { address }` | Degraded | Everywhere | | `Retry` | No |
| `waiting_update`, which the client reports ([`updates.md`](updates.md)) | `UpdateWaiting { update }` | Informational | Everywhere | | `ViewUpdate`, `RestartToUpdate` or none, by how far the version has come | Yes, for that stage, and for that version where one is reported |
| `automatic_replies_sending` | `AutomaticRepliesOn` | Informational | Mail | ✓ | `TurnOffAutomaticReplies` (`AutomaticRepliesIntent::TurnOff`) | Yes, until the reply changes |

- **`AccountsSkipped` counts stored accounts that could not be read**, which is what
  `account_connect_errors` holds in the app. Such an account has no id, so the notice is the whole
  app's and has no page to open. An account that was read and then failed to connect is an
  `Unreachable`, `SignInExpired` or `InsecureServer` notice instead. A client keeps an entry it cannot read, because
  a later version may read it, and removes one only when it is provably beyond recovery: on Linux,
  a config a plain-text keyring cut short that the core cannot read
  ([`client-traps.md`](client-traps.md)), once the launch that leaves it out has logged it and
  raised this notice; on Android, an entry that could not be decrypted, once the last mail account
  that can be read is removed. The vault holds nothing of it but its id, so nothing recoverable goes
  ([`boot-sequence.md`](boot-sequence.md) rule 4). A list of accounts that fails in passing leaves
  none out, and raises no notice.
- **A server reached only over plaintext is its own notice** ([`provider-oauth.md`](provider-oauth.md)
  rule 12): the engine sends it no sign-in, so the account is Blocked, but no sign-in clears it,
  so it is no `SignInExpired`, and waiting does not, so it is no `Unreachable`. Its words say
  what clears it, by `cause`: for a plaintext address its https address, entered in the account's
  settings where its page changes its servers (`address_editable`) and by adding the account
  again where it does not; where the server led there, its operator, which the next retry finds
  (the account is dialled again by every retry, once, badging nothing), or another secure address
  for the service where it has one, entered in the same places. Connecting the account or
  removing it takes the notice away. A calendar's or an address book's outage says the same by
  its problem, `PlaintextAddress` or `LedToPlaintext`.
- **A folder change whose answer was lost is the same notice with other words** (`problem` is
  `Unconfirmed`): it may have been made, so nothing in it says refused or failed.
- **A refused folder change is closed where it is held.** Dismissing it clears the refusal the app
  holds, so the two never disagree; but only while the app still holds that refusal. A later refusal on the same
  account is a notice with an id of its own, which a dismiss aimed at the earlier one leaves
  standing.
- **A setting that could not be saved still applies**, until the app closes; so the notice is
  Degraded. A signature library that could not be written is this notice too: to the person it is
  a setting ([`signatures.md`](signatures.md), "Storage"). Its Retry writes every change still
  waiting, to either file, rather than refreshing a screen, and is marked failed when that write
  fails too. Any later change writes them as well.
- **A sign-in a person declined to have stored is said from the first time they decline it**, not
  only once the core has stopped asking: the account works, and from then on closing the app may
  lose its sign-in, so the notice is Degraded. It goes when a save of that account lands, whichever
  one it is, or when the account is removed. A store that refuses for any other reason raises none,
  because the core goes on offering it by itself; such a refusal after a declined one leaves the
  notice standing. While the server refuses the sign-in there is none either: the notice that asks
  for a new sign-in stands then, and that one is stored. Retry offers that one account to the store
  at once, however often it was declined, and is marked failed when it is still not stored. The
  notice is drawn `running` for as long as the store is being offered it, the core's own later offer
  included, since the store may be asking the person all the while, and a Retry then does nothing.
  It is held in memory with the sign-in it is about, so it does not outlive the process: at the next
  launch that sign-in is gone, and what stands then is `SignInExpired` if the server refuses the one
  before.
- **It says what closing the app costs.** The core compares what the store has with what it should
  have: where the password or the grant, and the servers, are the same, only what the account is
  used for, its links or its shared mailboxes are unsaved (`AccountChangesNotSaved`). Nobody has to
  sign in again then, and the words say that the changes are undone. What the store has is not known
  after a write that failed, and then it is called a sign-in. It is one notice per account, whose
  kind may change while it stands. A Zoom and an Allodia sign-in have a title of their own, because
  their address can be that of a mail account.
- **A failed remedy belongs to the action that failed.** When a notice comes to offer another
  action (an outage that was unreachable is now refused), it has not failed yet.
- **The Allodia notice is Degraded**: mail, calendar and contacts all work without the account.
  It becomes Blocked while a stored entitlement answer grants a paid capability whose grace ends
  within seven days ([`entitlement.md`](../allodia_license/entitlement.md)), because then signing
  in again is what keeps that capability. The core reads and stores the entitlement itself, and
  the rise is read from the stored answer, so it holds while the grant is refused.

- **A Zoom sign-in Zoom refused is one notice per Zoom account**
  ([`conferencing.md`](conferencing.md) rule 17). A Zoom account is no mail account, so the
  notice names it by its address and carries no `account`: no row or page marks it. Mail,
  calendar and contacts all work without it, so it is Degraded. It is raised as a mail account's is
  ([`provider-oauth.md`](provider-oauth.md) rule 12) and stored with the grant, so the notice
  stands across launches; connecting that Zoom user again, a renewal that works after all, or
  disconnecting it takes it away. The core holds the Zoom sign-in, so it draws the notice running while one is
  out and marks its remedy failed when one does not complete, as it does for `SignInAgain`.

**A question's notice is the only place it is asked.** The core no longer offers the questions
through surfaces of their own: `Surface::UnfiledCopy` and `Surface::InvitationReply` reach a host
as `Surface::Notices`, and a time zone change signals it too. A question raised again for something
else (another message, another meeting, another zone) is a new notice and is announced. Whether an
account's invitation replies are emailed without asking is no longer a tick on the question: it is
the account's page in Settings ([`invitations.md`](invitations.md)).

## Signals

`Surface::Notices` is signalled whenever what the app can reach changes, when the folder pane's
refusal changes, when a notice is dismissed, when a remedy is reported as failed, and when an
account's automatic reply is read or starts or stops being sent, and when a client reports another
waiting update. It is the only signal for any of these: the facts the notices are read from are the
core's own, but for that report, and no client reads them, so a status a client draws from them (the
Windows connection label, an account page's expired sign-in, the Allodia card) is drawn from the
notices too. The signal must not reach a heavier reload.

## Per-platform

| | Core | macOS | iOS/iPadOS | Windows | Android | Linux |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| The snapshot, its ranking and both intents (rules 1, 3 to 5, 7, 9, 10) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| One prominent notice and an Issues entry (rule 2) | | ✅ | ✅ | ✅ | ✅ | ✅ |
| The first `Everywhere` notice at the top of Settings (rule 2) | | ✅ | ✅ | ✅ | ✅ | ✅ |
| The account row's glyph and label, and its Settings page (rule 6) | | ✅ | ✅ | ✅ | ✅ | ✅ |
| No button on the account's page that opens it, and the dead sign-in's detail (rule 7) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| The three questions as notices (rule 8) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Generated words per kind (rule 11) | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Announced once (rule 12) | | ✅ | ✅ | ✅ | ✅ | ✅ |
| The Allodia notice raised to Blocked near a lapse | ✅ | | | | | |
| What a person declined to have stored of an account, and its Retry | ✅ | ✅ ² | — ¹ | — ¹ | — ¹ | ✅ ³ |

¹ Nothing there asks a person whether a sign-in may be stored: the data-protection keychain, the
Keystore and Credential Manager store it or refuse by themselves. So nobody can decline one, and the
core raises no such notice. The client would draw it as it draws every other.

² Only a build on the file keychain: the Developer ID `.dmg` and a development build. There a save
asks only when the keychain is locked, and declining means cancelling that unlock; never through the
Allow/Deny dialog, which a save does not raise ([`client-traps.md`](client-traps.md#apple)).
The Mac App Store build, the one the app is offered as ([`README.md`](../README.md#getting-it)),
uses the data-protection keychain and is as in ¹.

³ Only where the Secret Service holds the sign-ins, whose prompt can be dismissed: a native package
(`.deb`, AUR) and a build run outside a sandbox. In the Flatpak and the snap they are in a keyring
file the app opens with a key from the Secret portal, and that file asks nobody.

Where each platform puts the prominent notice: macOS and iPadOS, a card at the top of the sidebar,
above the accounts it is about; iPhone, one row under the bar of the tab on show, opening a sheet
with the rest; Windows, one `InfoBar` above the list, severity mapped to Error, Warning and Informational,
`IsClosable` only when `dismissible`; Android, one Material outlined card at the top of the list
(Material 3 has no banner component, and a snackbar disappears), the rest in a bottom sheet;
Linux, one `AdwBanner` under the header bar, the rest behind an Issues button that appears only
when there is more than one.

Windows: [`NoticeBar`](../clients/windows/Mailcal/Views/NoticeBar.xaml.cs) above every screen,
[`NoticeRules`](../clients/windows/Mailcal/Services/NoticeRules.cs) (pinned by
`NoticeRulesTests`), each action in
[`MailboxModel.Notices.cs`](../clients/windows/Mailcal/Services/MailboxModel.Notices.cs), and the
account's page in
[`SettingsView.AccountNotices.cs`](../clients/windows/Mailcal/Settings/SettingsView.AccountNotices.cs),
which draws each notice's words and no action, the page's own sections below holding each remedy.
An `InfoBar` holds one action button and nothing beside it, so a single action carries its spinner
inside the button while `running`, and a question draws both answers in its content instead, the
first in the accent style, held with a spinner beside them while `running`. The event detail is a
`ContentDialog` whose overlay hides the bar, so it draws the reply question about an answer given
there as well
([`EventDetailDialog.Answer.cs`](../clients/windows/Mailcal/Dialogs/EventDetailDialog.Answer.cs)). Settings draws the same `NoticeBar` across its top, above the category list and whichever category
is open ([`SettingsView.Notice.cs`](../clients/windows/Mailcal/Settings/SettingsView.Notice.cs)),
with no Issues entry of its own; an action that would open a dialog (opening account settings,
Review) opens the account's page there instead.

Linux: [`NoticeBar`](../clients/linux/src/ui/notice_bar.rs) across the top of the window,
[`notice_rules`](../clients/linux/src/ui/notice_rules.rs) (pinned by `notice_rules_tests.rs`),
each action in [`notices.rs`](../clients/linux/src/ui/notices.rs), and the account's page in
[`account_notices.rs`](../clients/linux/src/ui/settings/account_notices.rs), which draws each
notice's words and no action, as Windows and Android do there. An `AdwBanner` holds
one sentence and one button, so the strip around it carries the severity's glyph, the spinner while
the button's sign-in runs and the Issues button; the detail shares the banner's sentence, a line
below the title. A question's banner draws neither answer: the strip draws both after the sentence,
the lesser first, because a banner's own button can be neither held nor given a sibling. A notice
with an action that can also be closed is drawn the same way, Close the lesser, in the strip and in
the Issues list alike. The account row's glyph sits at the row's end, the one place an `AdwActionRow`
takes a widget, with the mark as its subtitle. Settings draws the first `Everywhere` notice in a second `NoticeBar` above every category
([`top_notice.rs`](../clients/linux/src/ui/settings/top_notice.rs)), which leaves the
announcement to the window's (rule 12).

Android: [`NoticeArea`](../clients/android/app/src/main/java/eu/allodia/mailcal/NoticeViews.kt)
under each screen's bar, [`NoticeRules`](../clients/android/app/src/main/java/eu/allodia/mailcal/NoticeRules.kt)
(pinned by `NoticeRulesTest`, `NoticeViewsTest` and, for the questions, `QuestionNoticesTest`), each action in
[`MainActivityNotices.kt`](../clients/android/app/src/main/java/eu/allodia/mailcal/MainActivityNotices.kt),
and the account's page through `AccountNoticesGroup`, which draws each notice's words and no action. Settings draws the first `Everywhere` notice in the same card,
through `SettingsNotice`, under its title bar and above the hub or whichever category is open, with
no Issues button, because Settings covers the screen whose Issues entry holds the rest. The account's mark is a second line under its
address in the folder drawer, and its glyph leads its entry in the account switcher. A notice is
announced through a polite live region, because a view's own announcement is deprecated.

On iPhone the row sits under each tab's bar rather than inside the list, so the calendar, which has
no list, draws it in the same place. An iPad whose sidebar column is hidden, as a split view hides it in
portrait, draws that same row over its detail column, so a notice is never out of sight. On Apple the rules are `NoticeRules.swift`, tested in
`NoticeRulesTests`; the views are `NoticeViews.swift`, the model's pull, announcement and remedies
`MailcalModel.Notices.swift`, and `BannerPlacementTests` holds the iPhone row under the bar. Settings draws the first `Everywhere` notice through `SettingsNotice` in `NoticeViews.swift`, above the open category's scrolling page: in the detail column of the Mac's Settings window, the iPad's detail and each category the iPhone pushes, and on an account's page (`NoticeRules.settings`). The account's page draws its notices through the same `NoticeEntry`, leaving off an action the core does not offer there (`NoticeRules.action`).

Legend as [`README.md`](../README.md): ✅ shipped · 🚧 in progress · ⬜ planned · — not applicable.

## Enforcement

- [`notices_tests.rs`](../crates/mailcal-bindings/src/notices_tests.rs) pins the table above,
  the ranking, one notice per account and fact, dismissal and the failed remedy, and
  [`notices_sign_in_tests.rs`](../crates/mailcal-bindings/src/notices_sign_in_tests.rs) what a
  notice the account's page mends says and offers there;
  [`app_notices_tests.rs`](../crates/mailcal-bindings/src/app_notices_tests.rs) pins the pull, the
  signal and the intents through the FFI.
- [`app_unsaved_sign_ins_tests.rs`](../crates/mailcal-bindings/src/app_unsaved_sign_ins_tests.rs)
  pins when a sign-in that is not saved is a notice, when it goes, and its Retry.
- [`notice_words_tests.rs`](../crates/mailcal-bindings/src/notice_words_tests.rs) holds every key
  the core names to the catalog, with its arguments, and every `notice_` message to a key the core
  names; [`notice_lookup_tests.rs`](../crates/mailcal-l10n/src/notice_lookup_tests.rs) holds each
  platform's generated lookup and the strings-only rule.
- A new fact a client would otherwise draw becomes a `NoticeKind` here, with its row in the table,
  before any client draws it.
- A client that draws notices draws them from `NoticesSnapshot` alone, and its matrix cells move
  in that change.
