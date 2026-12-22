// The Android client: a Jetpack Compose screen rendering the mailbox-list snapshot
// that the Rust core (mailcal-bindings, via the UniFFI `MailcalApp` object) drives. It
// proves the reactive Rust -> Compose binding end to end, mirroring the macOS SwiftUI
// spike (../../macos/Mailcal.swift): dispatch an intent, the Rust app notifies the
// `Observer` from a runtime thread, Compose hops to the main thread, pulls the immutable
// snapshot, and renders it.
package eu.allodia.mailcal

import android.Manifest
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent as AndroidIntent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import androidx.activity.compose.setContent
import androidx.appcompat.app.AppCompatActivity
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import uniffi.mailcal_bindings.AccountFolderRow
import uniffi.mailcal_bindings.AccountRow
import uniffi.mailcal_bindings.AddressBookGroup
import uniffi.mailcal_bindings.AdvancedPage
import uniffi.mailcal_bindings.AllodiaAccountOffer
import uniffi.mailcal_bindings.AllodiaDevices
import uniffi.mailcal_bindings.AnalyticsConsent
import uniffi.mailcal_bindings.Appearance
import uniffi.mailcal_bindings.ComposeOpening
import uniffi.mailcal_bindings.CalendarWriteStatus
import uniffi.mailcal_bindings.ContactRow
import uniffi.mailcal_bindings.DisplaySettings
import uniffi.mailcal_bindings.EmptyReason
import uniffi.mailcal_bindings.ListView
import uniffi.mailcal_bindings.ListViewMenu
import uniffi.mailcal_bindings.MoreOnServer
import uniffi.mailcal_bindings.EventRow
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.MailcalApp
import uniffi.mailcal_bindings.MailtoPrefill
import uniffi.mailcal_bindings.NotificationsPage
import uniffi.mailcal_bindings.Observer
import uniffi.mailcal_bindings.QueuedRow
import uniffi.mailcal_bindings.QuoteSettings
import uniffi.mailcal_bindings.ReadingSnapshot
import uniffi.mailcal_bindings.SearchHorizon
import uniffi.mailcal_bindings.SharePrefill
import uniffi.mailcal_bindings.SendAccountSetting
import uniffi.mailcal_bindings.SendStatus
import uniffi.mailcal_bindings.SignaturesPage
import uniffi.mailcal_bindings.SnapshotRow
import uniffi.mailcal_bindings.Surface as CoreSurface
import uniffi.mailcal_bindings.SwipeSettings
import uniffi.mailcal_bindings.ThreadMessage
import uniffi.mailcal_bindings.SyncProgressSnapshot
import uniffi.mailcal_bindings.TimeZoneSnapshot
import uniffi.mailcal_bindings.ViewMode
import uniffi.mailcal_bindings.calendarPalette
import uniffi.mailcal_bindings.deviceTimeZone

private const val TAG = "Mailcal"
private const val NOTIFICATION_PERMISSION_REQUEST = 1001

class MainActivity : AppCompatActivity() {

    // The Compose source of truth, driven by the Rust app.
    internal var rows by mutableStateOf<List<SnapshotRow>>(emptyList())
    internal var mode by mutableStateOf(ViewMode.FLAT)
    // Pagination: the full row count for the current view (rows holds only the visible window)
    // and a guard that coalesces near-end callbacks into one in-flight request.
    internal var totalRows by mutableStateOf(0.toULong())
    internal var loadMorePending = false
    // The configured accounts (sidebar switcher) and the selected one (null = all inboxes),
    // pulled from the mailbox snapshot the Rust core owns.
    internal var accounts by mutableStateOf<List<AccountRow>>(emptyList())
    internal var selectedAccount by mutableStateOf<String?>(null)
    // Every account's sorted folder list, for the navigation drawer. Populated in all view modes.
    internal var accountFolders by mutableStateOf<List<AccountFolderRow>>(emptyList())
    // The All Inboxes badge: every account's Inbox unread, summed. 0 shows none.
    internal var unifiedUnread by mutableStateOf(0u)
    // Every account's unsent messages, and whether the list is showing them rather than mail.
    // Both pulled with the snapshot: the count badges the drawer's Outbox row in every view, and
    // `showingOutbox` is not derivable from the two selection scalars, which are null on the
    // Outbox *and* on the unified inbox (docs/folder-pane.md, rule 18).
    internal var outbox by mutableStateOf<List<QueuedRow>>(emptyList())
    internal var showingOutbox by mutableStateOf(false)
    // The Drafts folder's state on this screen (MainActivityDrafts.kt), and the composer on screen
    // or on its way (MainActivityComposer.kt).
    internal val drafts = DraftUiState()
    internal val composer = ComposerUiState()
    // A message the core withdrew from the Outbox so the user can change it. It exists nowhere
    // else by the time it arrives, so it is held until this client's composer has it.
    internal var withdrawnMessage by mutableStateOf<ComposeOpening?>(null)
    // The selected folder key within the selected account (null = all mail). Pulled with the snapshot.
    internal var selectedFolder by mutableStateOf<String?>(null)
    // How far back the active search looked, or null when the list is not a search.
    internal var searchHorizon by mutableStateOf<SearchHorizon?>(null)
    // Why the mail list has no rows, or null whenever it has some. A search explains itself
    // through searchHorizon instead, so the two are never both up.
    internal var emptyReason by mutableStateOf<EmptyReason?>(null)
    internal var moreOnServer by mutableStateOf<MoreOnServer?>(null)
    // The list's filter and sort, and the menu that changes them (null on a search and the Outbox).
    internal var listView by mutableStateOf<ListView?>(null)
    internal var listMenu by mutableStateOf<ListViewMenu?>(null)
    // The display-timezone setting (active zone + any pending device-zone change). Owned by
    // the Rust core; null until the first settings pull after construction.
    internal var timeZone by mutableStateOf<TimeZoneSnapshot?>(null)

    // The mailbox screen's scroll position and search chrome, held here because the reading view,
    // Settings and the other tabs REPLACE that screen rather than covering it (MailboxUiState.kt).
    // Dispatching through `app` rather than a captured instance, being built before it connects.
    internal val mailbox = MailboxUiState(AppSearchCore { app })

    // The reading view: the message the user opened (its header, for the screen) and the
    // body snapshot the core fetched + sanitised. Both null when the Mail tab shows the list; an
    // open message stays while another tab is up, the Mail tab's to come back to.
    internal var openedMessage by mutableStateOf<OpenedMessage?>(null)
    internal var reading by mutableStateOf<ReadingSnapshot?>(null)
    // Counts the Reading signals, which also bring the answer to whether an account offers rules
    // (docs/mail-rules.md, rule 24): an equal snapshot does not move `reading`, so the reading
    // screen reads this to ask again.
    internal var readingSignals by mutableIntStateOf(0)
    // The conversation the open message belongs to (newest-first) when it was opened from a
    // multi-message thread, else null, drives the reading screen's collapsed strip of the other
    // messages. Cleared alongside `openedMessage` when returning to the list.
    internal var openedConversation by mutableStateOf<List<ThreadMessage>?>(null)

    // The persisted reply/forward quoting settings, the default style, and whether the composer
    // offers a per-message override of it, pulled on connect and on every SETTINGS signal. The
    // style seeds each reply/forward composer; the settings screen edits both. Null until the core
    // exists: the core holds the defaults, so nothing is shown on a guess.
    internal var quoteSettings by mutableStateOf<QuoteSettings?>(null)

    // The persisted per-direction swipe actions and Settings → Composing's send account, pulled
    // alongside the quote style on every SETTINGS signal. The swipes bind the message rows'
    // gestures; the send account is only drawn, since the core opens each composer on its account.
    internal var swipeSettings by mutableStateOf<SwipeSettings?>(null)
    internal var sendAccountSetting by mutableStateOf<SendAccountSetting?>(null)

    // Settings → Advanced as the core draws it: the reset's control and what the last one came
    // to. Pulled on connect and on every SETTINGS signal.
    internal var advancedPage by mutableStateOf<AdvancedPage?>(null)

    // Settings → Notifications as the core draws it: whether a pass announces new mail. Pulled on
    // connect and on every SETTINGS signal.
    internal var notificationsPage by mutableStateOf<NotificationsPage?>(null)

    // Settings → Signatures as the core draws it, read on connect and on every SIGNATURES and
    // SETTINGS signal; the composer's per-message picker lists its library too (docs/signatures.md).
    // Names only: a body is fetched one at a time. Null until the first read.
    internal var signatures by mutableStateOf<SignaturesPage?>(null)

    // Settings → Writing style and the own endpoint's form as the core draws them, read on connect
    // and on the WRITING_STYLE, AI_ENDPOINT and SETTINGS signals (MainActivityWritingStyle.kt).
    internal val writingStyle = WritingStyleState()

    // Settings → Rules as the core draws it, read on the RULES and SETTINGS signals and when the
    // page opens (MainActivityRules.kt).
    internal val rules = RulesState()

    // Settings → Labels as the core draws it, read on the LABELS and SETTINGS signals and when the
    // page opens (MainActivityLabels.kt).
    internal val labels = LabelsState()

    // The scheduling assistant as the open event editor draws it, pulled on the SCHEDULING signal
    // (MainActivityScheduling.kt).
    internal val scheduling = SchedulingState()

    // Settings → Automatic replies as the core draws it, read on the AUTOMATIC_REPLIES and SETTINGS
    // signals and when the page opens (MainActivityAutomaticReplies.kt).
    internal val automaticReplies = AutomaticRepliesHolder()

    // The outgoing-send hint, pulled on a SENDING surface change: SENDING while a send is in
    // flight, then the terminal SENT/FAILED which auto-clears back to IDLE after a moment.
    internal var sendStatus by mutableStateOf(SendStatus.IDLE)

    // Background mail-download progress, pulled on a SYNC_PROGRESS surface change: drives the
    // "downloading Y of X" bar while a sync fills in; null/inactive hides it.
    internal var syncProgress by mutableStateOf<SyncProgressSnapshot?>(null)

    // The core's notices, pulled on a NOTICES surface change and once at launch
    // (MainActivityNotices.kt).
    internal val notices = NoticesState()
    internal var networkCallback: Any? = null
    // `showingSettings` swaps the unified Settings screen in over the mailbox, like the reading
    // view.
    internal var showingSettings by mutableStateOf(false)
    // Settings → Accounts: every account from the core's one snapshot, and the page open.
    internal val accountSettings = AccountsUiState()

    // Which Settings category a shortcut asked for, or null for the hub. Held beside
    // `showingSettings` rather than folded into it: "is Settings open" and "which page of it" are
    // two questions, and one nullable enum answering both makes every reader prove they cannot
    // disagree.
    internal var settingsCategory by mutableStateOf<SettingsCategory?>(null)
    // Settings raised over the composer by a writing-assistant remedy, which leaves the composer as
    // it is underneath (MainActivityWritingStyle.kt).
    internal var settingsOverComposer by mutableStateOf(false)
    // The Diagnostics screen (Settings → Diagnostics), swapped in over Settings. Both flags stay
    // true while it shows, so its branch is checked first and its Back returns to Settings.
    internal var showingDiagnostics by mutableStateOf(false)

    // Which top-level surface is showing. An enum rather than a flag per destination: with three
    // of them, booleans admit states that cannot exist and every reader has to prove they don't.
    internal var destination by mutableStateOf(AppDestination.MAIL)
    // The destination the app OPENED on, and the floor system back walks down to: from anywhere,
    // back unwinds what is open and then returns here, and only a press made here closes the app.
    // Set once at launch beside `destination` and never moved afterwards, switching tabs must not
    // change where back leads, or "back closes the app" would depend on how the user got here.
    internal var homeDestination = AppDestination.MAIL
    // The contacts list, one row per unified PERSON (the core merges cards sharing an address,
    // across accounts), pulled on a CONTACTS surface change and when switching to the tab.
    internal var contacts by mutableStateOf<List<ContactRow>>(emptyList())
    // The address books under their accounts, the one the list is narrowed to marked.
    internal var contactBooks by mutableStateOf<List<AddressBookGroup>>(emptyList())
    // Everything the contacts surface needs to WRITE: the books a create may file into, the open
    // editor, the "which account?" question before it, and the last write's outcome. One holder
    // (MainActivityContacts.kt) rather than five slots here, because they are one feature and
    // they change together.
    internal val contactWrites = ContactWriteState()
    // The calendar agenda rows, pulled from the core on a CALENDAR surface change (and when
    // switching to the calendar tab). Soonest first, as ordered by the engine.
    internal var events by mutableStateOf<List<EventRow>>(emptyList())
    // The calendar GRID is not a snapshot, it's a pull with an argument (`calendarPage(view,
    // anchor, ...)`), because a pager renders three pages at once and one snapshot slot cannot hold
    // three. So CALENDAR is demoted to a cache-invalidation signal: this counter is what changes,
    // and the screen re-keys its page pulls on it. See CalendarScreen.kt.
    internal var calendarVersion by mutableStateOf(0)
    // The result of the user's last calendar create/edit/delete, pulled on a CALENDAR_STATUS signal.
    // Drives the small header badge: a spinner while `Saving`, a check on `Saved`, a tap-to-retry
    // warning when it was not saved or could not be confirmed (see CalendarWriteIndicator).
    internal var calendarWriteStatus by mutableStateOf(CalendarWriteStatus.IDLE)
    // The calendar colours a user may pick from, the core's palette, fetched once. A client cannot
    // invent one, and Allodia Orange is deliberately absent: it means "action" in this product.
    internal val calendarPalette: List<String> by lazy { calendarPalette() }
    // The persisted display preferences the core owns: first day of the week, the 12/24-hour clock
    // (mail AND calendar), the light/dark appearance, and the calendar's default horizon. Pulled on
    // connect and on every SETTINGS signal; null until the core exists, which holds the defaults.
    internal var displaySettings by mutableStateOf<DisplaySettings?>(null)
    // Bumped on every SETTINGS signal: the Settings pages read from memory on a pull re-key on it.
    internal var settingsVersion by mutableStateOf(0)

    // The appearance the app is PAINTED in. Its own state rather than a read of `displaySettings`,
    // because it is settled in onCreate, before the core exists, so the first frame is already
    // right, and because a debug launch override may deliberately differ from the stored choice.
    // It follows the stored choice whenever a SETTINGS pull finds it changed (MainActivityObserver.kt).
    internal var appearance by mutableStateOf(Appearance.SYSTEM)

    // The Rust app, connected on a background thread (the IMAP login blocks, so it must
    // not run on the main thread): null while connecting, set on success. `connectError`
    // carries the failure message if the connect failed.
    internal var app by mutableStateOf<MailcalApp?>(null)
    internal var connectError by mutableStateOf<String?>(null)
    // True on first run (no account stored): show the full-screen setup form. Set once at
    // launch from the stored configs, NOT derived from the live `accounts` list, which is
    // empty until the first sync completes and would otherwise flash the form on every
    // returning launch. Cleared when the first account is added.
    internal var needsSetup by mutableStateOf(false)
    // True while the user is adding another account (the setup form shown over the running app).
    internal var addingAccount by mutableStateOf(false)
    // What follows a connect: its uses, its link step, and the names asked once setup ends.
    internal val setupFlow = SetupFlow()
    // The account whose "your name" step is open, or null when none is. Set by every route that
    // adds an account, so the step follows a manual connect and a browser sign-in alike; a route
    // that cannot name the account it added opens nothing (docs/sending.md).
    internal var senderNamePrompt by mutableStateOf<String?>(null)
    // Whether the usage-statistics question is settled, pulled once at connect. `asked == false`
    // puts the welcome screen up, it is the first thing a new user sees, ahead of setup. Null
    // until the core answers; the welcome screen is not shown on a guess.
    internal var analyticsConsent by mutableStateOf<AnalyticsConsent?>(null)
    // One-shot guard for the showcase drivers that open something: the reply and invitation
    // screens' message, on the first reload that carries it, and the meeting screen's event.
    internal var didDriveShowcaseOpen = false
    // A failed add-account connect, shown on the setup form (distinct from the launch-time
    // `connectError`).
    internal var addError by mutableStateOf<String?>(null)

    // A connect that was refused for a certificate, kept whole rather than as its message: the
    // form offers to accept it, and the generated message dumps the certificate into one line
    // (docs/certificate-exceptions.md rule 3). `addAccount` connects on a thread of its own, so
    // this is the only way back from it.
    internal var addFailure by mutableStateOf<ConnectFailure?>(null)

    // A certificate already accepted during this setup. The refusal itself lives in the form,
    // which is a question; this is the answer, and it outlives a retry that then fails on the
    // password so nobody is asked the same thing twice (docs/certificate-exceptions.md).
    internal var setupAcceptedCertificate: uniffi.mailcal_bindings.RejectedCertificate? = null
    // True while an IMAP account's Connect is in flight (the blocking login + first sync runs off
    // the main thread), so the Connect button shows a spinner and is disabled.
    internal var isConnecting by mutableStateOf(false)
    // The opaque begin→complete handle for an in-flight Microsoft sign-in, held while the
    // browser is open until the redirect comes back to onNewIntent. Not persisted.
    internal var pendingMicrosoftLogin: String? = null
    // The equivalent handle for an in-flight Google sign-in, held between beginGoogleLogin and the
    // redirect back to onNewIntent. Separate from the Microsoft handle so the two flows can't
    // clobber each other. Not persisted.
    internal var pendingGoogleLogin: String? = null
    // The equivalent handle for an in-flight JMAP sign-in. Separate again, so three concurrent
    // flows can't clobber each other. Not persisted, it carries the PKCE verifier.
    internal var pendingJmapLogin: String? = null
    // Which attempt of an existing account's browser sign-in, which the core runs, this host has
    // opened the browser for (MainActivityBrowserSignIn.kt).
    internal val browserSignIns = BrowserSignInDriver()
    // The equivalent handle for an in-flight IMAP sign-in. Separate again, so no two flows can
    // clobber each other. Not persisted, it carries the PKCE verifier.
    internal var pendingImapLogin: String? = null
    // A notification deep-link (accountId + messageKey) waiting to be opened once the Rust app
    // has finished connecting. Set from the launch intent (cold start) or onNewIntent (resumed);
    // drained and cleared in connect() once `app` is ready.
    internal var pendingNotificationOpen: Pair<String, String>? = null
    // The composer prefill from a mail link (`mailto:`), set from the launch intent (cold start)
    // or onNewIntent (resumed) and cleared when its composer is asked for. Compose state, not a
    // plain field: the mailbox opens the composer by observing it, and is only composed once the
    // core is up, so it needs no connect() drain like the deep-link above.
    internal var pendingMailto by mutableStateOf<MailtoPrefill?>(null)
    // The same, for a share (docs/os-integration.md): set once its files have been staged.
    internal var pendingShare by mutableStateOf<SharePrefill?>(null)
    // A message file the system handed over, waiting for the core to be open; then the messages
    // from files and attachments on screen over the app, the last on top (MessageFileIntake.kt).
    internal var pendingMessageFile by mutableStateOf<android.net.Uri?>(null)
    internal var openedMessageFiles by mutableStateOf<List<OpenMessageFile>>(emptyList())
    // True while a Microsoft sign-in is running (browser + token exchange), so the form shows
    // progress instead of looking idle.
    internal var signingInMicrosoft by mutableStateOf(false)
    // The same, for an in-flight Google sign-in.
    internal var signingInGoogle by mutableStateOf(false)
    // The same, for an in-flight JMAP sign-in, set while discovery + registration run and the
    // browser is open.
    internal var signingInJmap by mutableStateOf(false)
    // The same, for an in-flight IMAP sign-in, set while discovery and registration run and the
    // browser is open.
    internal var signingInImap by mutableStateOf(false)
    // The Allodia account's card as the core keeps it (`allodiaCard`), read again on every ALLODIA
    // signal: who is signed in, the sign-in out and what the last one came to
    // (MainActivityAllodia.kt).
    internal var allodiaCard by mutableStateOf(ALLODIA_SIGNED_OUT)
    // The last sign-out page opened, so each is opened once.
    internal var allodiaEndSessionOpened = 0uL
    // What the person's other devices have to say about this device's accounts, as the core keeps
    // it (`allodia_devices`), read again on every Settings signal. Null until a pass has answered.
    internal var allodiaDevices by mutableStateOf<AllodiaDevices?>(null)
    // This build's shop, and the scope its purchases run in. Play's sheet leaves the app, so
    // neither may belong to a screen that was recomposed while somebody was away
    // (MainActivityAllodiaPurchases.kt).
    internal var allodiaPurchases: AllodiaPurchases? = null
    internal val allodiaPurchaseScope = allodiaPurchaseScope()
    // The subscription section as the core keeps it (`allodiaSubscriptionCard`), read again on
    // every ALLODIA signal, and the last payment page it named that was opened.
    internal var allodiaSubscription by mutableStateOf(ALLODIA_SUBSCRIPTION_HIDDEN)
    internal var allodiaCheckoutOpened = 0uL
    // What buying from this build's shop keeps beside it: the offers, a Play sheet up, and what
    // the last pass found.
    internal var allodiaStore by mutableStateOf(AllodiaStoreUi())
    // Whether the section is on screen, so a return to the app reads it again.
    internal var allodiaSubscriptionOnScreen = false
    // The address an offer from another device put into the setup flow, so it opens with the
    // typing done. Empty for every other way in.
    internal var setupStartEmail by mutableStateOf("")
    // The record behind that address when the flow was opened from an offer, so the setup
    // screen takes the route the other device wrote down rather than re-deriving one.
    internal var setupStartOffer by mutableStateOf<AllodiaAccountOffer?>(null)
    // Set from the moment the redirect lands until the account is added: the token exchange is a
    // network round trip, and without this the card renders its ordinary idle button for a second
    // or two while work is plainly happening. A button you can press during a step that is
    // already running is not just untidy, it invites a second attempt.
    internal var completingJmap by mutableStateOf(false)
    internal val mainHandler = Handler(Looper.getMainLooper())

    // Requests POST_NOTIFICATIONS on Android 13+ (auto-granted below 33) so the background sync
    // worker can raise new-mail notifications. Fire-and-forget: the worker re-checks the grant at
    // post time, so a denial simply means no notifications rather than a broken flow.
    //
    // Widened from private: called from MainActivityScreen.kt's MainScreen, the extracted setContent
    // tree.
    internal fun maybeRequestNotificationPermission() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            ActivityCompat.requestPermissions(
                this,
                arrayOf(Manifest.permission.POST_NOTIFICATIONS),
                NOTIFICATION_PERMISSION_REQUEST,
            )
        }
    }

    // The OS broadcasts ACTION_TIMEZONE_CHANGED when the device zone changes at runtime;
    // we report the new zone to the core, which asks about it as a notice. Registered at
    // runtime (onResume) and unregistered (onPause), never via the manifest. Detection is
    // shared Rust (deviceTimeZone()), region-aware and consistent across all clients.
    private val timeZoneChangeReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: AndroidIntent?) {
            app?.dispatch(Intent.ReportDeviceTimeZone(deviceTimeZone()))
        }
    }

    // Rust calls `surfaceChanged` from an internal runtime thread; hop to the main thread
    // before touching Compose state, then pull the fresh immutable snapshot. Which pull answers
    // which signal is MainActivityObserver.kt's `pullFor`.
    internal val observer = object : Observer {
        override fun surfaceChanged(surface: CoreSurface) {
            mainHandler.post {
                val app = app ?: return@post
                // The active zone can move on any signal (a change accepted from its notice
                // among them), so the timezone snapshot is refreshed on every one.
                timeZone = app.timezoneSettings()
                pullFor(surface, app)
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        // Each resume tells the core the app is at the front, which reads every account's automatic
        // reply again as often as it allows (AutomaticRepliesUi.kt).
        lifecycle.addObserver(ForegroundReturns { app?.appReturnedToForeground() })
        val plan = prepareBoot()
        setContent { MainScreen(plan.showcase) }
        if (plan.showcase) {
            // Nothing stored, nothing dialed: the seeded in-memory dataset stands in for accounts.
            connectShowcase(ShowcaseMode.seedLocale(this))
        } else {
            // The stored (or dev-override) configs drive the initial connect; each dev mode gets its own
            // isolated store so JMAP/IMAP harness data and real accounts never mix. Same `devMode` that
            // selected the configs picks the subdir, so store isolation always matches the account set.
            connect(plan.configs, dataSubdir = devDataSubdir(plan.devMode), devMode = plan.devMode)
        }
    }

    override fun onResume() {
        super.onResume()
        logUiInfo("activity resumed")
        // Every sign-in whose browser can close without a callback (Microsoft/Google/Allodia
        // Custom Tabs; JMAP's own-task tab is handled inside, not cleared) resets its spinner if
        // the redirect never came back. MainActivityAccounts.kt, beside the flows it cleans up.
        cancelAbandonedSignIns()
        // Back from the checkout browser, a store's page or anywhere else: the subscription on
        // screen may have moved meanwhile.
        if (allodiaSubscriptionOnScreen) refreshAllodiaSubscription()
        // Runtime registration (not the manifest): catch OS zone changes while we're visible.
        registerReceiver(timeZoneChangeReceiver, IntentFilter(AndroidIntent.ACTION_TIMEZONE_CHANGED))
        // A zone change while we were paused dropped its broadcast, so re-report the current
        // device zone now to catch anything missed (a no-op until the account has connected).
        app?.dispatch(Intent.ReportDeviceTimeZone(deviceTimeZone()))
    }

    override fun onPause() {
        super.onPause()
        logUiInfo("activity paused")
        unregisterReceiver(timeZoneChangeReceiver)
    }

    override fun onStop() {
        super.onStop()
        logUiInfo("activity stopped")
        // A stopped app may be ended without being asked, so a setting still being written is
        // finished here, on this thread: work handed to another dies with the process.
        app?.finishSavingSettings()
    }

    override fun onDestroy() {
        logUiInfo(
            "activity destroyed (finishing=$isFinishing, changing_config=$isChangingConfigurations)",
        )
        closeAllodiaPurchases()
        super.onDestroy()
    }

    // Everything the OS can hand a running app arrives here (singleTask, so a second launch is
    // delivered rather than starting a second instance). The routing itself sits beside the other
    // intent helpers in MainActivityBoot.kt.
    override fun onNewIntent(intent: AndroidIntent) {
        super.onNewIntent(intent)
        setIntent(intent)
        routeNewIntent(intent)
    }
}
