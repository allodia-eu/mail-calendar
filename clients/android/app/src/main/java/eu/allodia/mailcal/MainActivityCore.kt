package eu.allodia.mailcal

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.SystemClock
import android.util.Log
import kotlin.concurrent.thread
import uniffi.mailcal_bindings.AccountCredentialStore
import uniffi.mailcal_bindings.CredentialStoreException
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.MailcalApp
import uniffi.mailcal_bindings.SendStatus
import uniffi.mailcal_bindings.ShowcaseLocale
import uniffi.mailcal_bindings.SnapshotRow
import uniffi.mailcal_bindings.ThreadMessage
import uniffi.mailcal_bindings.ThreadRow
import uniffi.mailcal_bindings.deviceTimeZone

private const val TAG = "Mailcal"

internal fun logUiInfo(message: String) {
    Log.i(TAG, message)
    FileLog.append("INFO", "android-ui", message)
}

// A failure worth a support engineer's attention. Distinct from [logUiInfo] because the whole
// point of the rotating file log is that a user can attach it to a support request, and a
// failure that only ever reached logcat is invisible the moment the user closes the app, which
// is exactly when they decide to report it. Same privacy rule as everywhere else: reasons and
// identifiers, never message content, addresses, or credentials (docs/logging.md).
internal fun logUiWarn(message: String) {
    Log.w(TAG, message)
    FileLog.append("WARN", "android-ui", message)
}

// What stopped the launch: the app has nothing to show until it is dealt with.
internal fun logUiError(message: String) {
    Log.e(TAG, message)
    FileLog.append("ERROR", "android-ui", message)
}

// The OS secure store, as the core sees it: the *only* way an account's credential is written or
// erased on this device. The core calls it when an account is added, when a refresh token rotates,
// when a grant is re-authorised, and when an account is removed. Uses the application context so
// it outlives the activity.
//
// One class for every provider family: there were three of these, with identical bodies, behind
// three identical FFI ports. That is what made forgetting one cheap, and the cold background
// worker forgot all three for as long as it existed.
//
// Both methods throw rather than swallowing, the core decides what a refused write means, and it
// decides differently depending on what it was doing (a failed add is rolled back; a failed
// rotation cannot be). Reporting `Ok` on a write that did not happen is what the old, return-less
// port made unavoidable.
internal class SecureStoreCredentialStore(context: Context) : AccountCredentialStore {
    private val appContext = context.applicationContext

    override fun persist(accountId: String, configToml: String) {
        try {
            SecureStore.save(appContext, accountId, configToml)
        } catch (e: Exception) {
            throw CredentialStoreException.Store(e.message ?: "the Android Keystore refused the write")
        }
    }

    override fun delete(accountId: String) {
        try {
            SecureStore.remove(appContext, accountId)
        } catch (e: Exception) {
            throw CredentialStoreException.Store(e.message ?: "the Android Keystore refused the erase")
        }
    }
}

// The isolated engine-store subdirectory a debug launch mode uses, or null for a normal one. One
// place, so the store the core opens and the preferences file read ahead of it (the launch
// appearance) can never name different directories. Every harness mode has one: a null here is
// also what lets a launch sync its accounts to the person's Allodia account.
internal fun devDataSubdir(devMode: String?): String? = when (devMode) {
    "stalwart" -> "dev"
    "stalwart-multi" -> "dev-multi"
    "stalwart-imap" -> "dev-imap"
    DEV_LINKED -> "dev-linked"
    else -> null
}

// Where the engine store and preferences.toml live for this launch, creating the directory if the
// dev subdir does not exist yet.
internal fun MainActivity.engineDataDir(dataSubdir: String?): String =
    if (dataSubdir != null) {
        java.io.File(filesDir, dataSubdir).apply { mkdirs() }.absolutePath
    } else {
        filesDir.absolutePath
    }

// The launch over the stored (or dev-override) accounts. The `devMode` that selected the accounts
// picks the store's subdirectory too, so harness data and real accounts never mix. On the main
// thread, so the core signals to the activity that was made last.
internal fun MainActivity.launchOver(plan: MainActivityBootPlan): Launch {
    MailcalApplication.interactiveCore.signals.reach(observer)
    return Launch(
        background = { work -> thread(name = "mailcal-connect", block = work) },
        main = { work -> mainHandler.post(work) },
        read = plan.accounts,
        onRead = { firstRun -> needsSetup = firstRun },
        open = { configs -> connect(configs, devDataSubdir(plan.devMode), plan.devMode) },
    )
}

// Opens the core over [configs]. Blocks; throws when it cannot be opened.
private fun MainActivity.openCore(
    configs: List<String>,
    dataSubdir: String?,
    devMode: String?,
    deviceZone: String,
): MailcalApp =
    MailcalApp.newAccounts(
        MailcalApplication.interactiveCore.signals,
        // The core's log sink, shared with the background-sync worker (CoreLogger).
        CoreLogger,
        // INFO by default keeps the rotating file log useful over a long window; the
        // Diagnostics screen's "include more detail" toggle persists DEBUG and this
        // re-applies the choice at boot (the live toggle uses setLogLevel).
        DiagnosticsPrefs.bootLogLevel(this),
        configs,
        engineDataDir(dataSubdir),
        deviceZone,
        // Reported raw; the core coarsens them, and sends nothing until the user opts in.
        DeviceFacts.of(this),
        // The secure-store writer, handed over HERE rather than set on the returned core.
        // This constructor starts dialing before it returns, and the first OAuth refresh
        // followed 6 ms later on a real launch, while this thread was still inside the
        // call. The setters this replaces ran in the mainHandler.post below, so whether a
        // rotation half a second later was saved came down to whether the main thread got
        // a turn first (docs/provider-oauth.md rule 5).
        if (devMode == DEV_LINKED) DevLinkedCredentialStore else SecureStoreCredentialStore(this),
    ).readiedBy { core ->
        // The notifications choice an older install kept on its own, handed to the core before
        // any pass of this core can announce mail. Only into the real store: a dev account's
        // isolated one is not where the person's choice belongs.
        if (dataSubdir == null) NotificationsChoiceImport.run(this) { core.setPreference(it) }
        // The DNS setup uses, so a calendar server found through an SRV record can be looked
        // for again when it stops answering. Until it is set, the core does not look again.
        core.setDnsResolver(AndroidMxResolver(this))
        // Where this device remembers what it has synced with the account service, which is
        // what lets the core run a pass. None in a dev-account launch, whose accounts are
        // canned harness ones: sending those up would put a harness mailbox on the
        // developer's own phone.
        val allodiaSyncAllowed = dataSubdir == null
        if (allodiaSyncAllowed) installAllodiaSyncStore(core)
    }

// Puts the process's core on screen, on the caller's background thread. The first activity opens it
// over every stored account's config, and IMAP login blocks; one made anew in the same process
// takes the core there is. Throws when the core cannot be opened.
private fun MainActivity.connect(configs: List<String>, dataSubdir: String?, devMode: String?) {
    val activity = this
    val deviceZone = deviceTimeZone()
    val connected = MailcalApplication.interactiveCore.over(engineDataDir(dataSubdir)) {
        openCore(configs, dataSubdir, devMode, deviceZone)
    }
    activity.mainHandler.post {
        // Ended while the core opened: the next activity takes the core.
        if (activity.isDestroyed) return@post
        activity.app = connected
        // This activity's search is closed, and the one before it may have left one running.
        connected.dispatch(Intent.Search(null))
        // A boot outage keeps the failed accounts as placeholders, and the core says it as
        // a notice, pulled once below so it shows before any surface signal fires.
        connected.dispatch(Intent.ReportDeviceTimeZone(deviceZone))
        activity.timeZone = connected.timezoneSettings()
        activity.quoteSettings = connected.quoteSettings()
        activity.swipeSettings = connected.swipeSettings()
        activity.sendAccountSetting = connected.sendAccountSetting()
        activity.advancedPage = connected.advancedPage()
        activity.notificationsPage = connected.notificationsPage()
        activity.displaySettings = connected.displaySettings()
        activity.signatures = connected.signaturesPage()
        activity.pullWritingStyle(connected)
        // Is the usage-statistics question settled? `asked == false` puts the welcome
        // screen up. Pulled here rather than in onCreate because it needs the core.
        activity.analyticsConsent = connected.analyticsConsent()
        // Who is signed in to an Allodia account, if anyone. A local read of what boot
        // restored from the secure store, it never asks the service, so it costs the
        // connect nothing and Settings has an answer before it is first opened.
        activity.seeAllodia(connected)
        // This build's shop, opened here rather than when the card is first drawn: a
        // renewal, a deferred payment clearing, or a purchase made on another device
        // arrives on the shop's own callback, and nothing is listening until it is open.
        activity.startAllodiaPurchases(connected)
        // The retention signal, once per launch. A no-op until the user opts in, and on
        // the very first launch the opt-in itself reports the session, so consenting is
        // never a launch we fail to count.
        connected.reportAppOpened()
        activity.observeNetworkReachability()
        activity.refreshAccountsSnapshot()
        activity.pullNotices()
        activity.pullHeld(connected)
        // Render the primed cached snapshot right away, so the last-synced mail shows
        // instantly, even offline, when the RefreshMail below short-circuits (its rebuild
        // signal is what the list otherwise waits for, and the boot prime's own signal
        // fired before `app` was set).
        activity.reload()
        activity.followListFeed(connected)
        // Drain any notification deep-link that arrived before the Rust app was ready
        // (cold start from a per-message notification tap).
        activity.pendingNotificationOpen?.let { (accountId, messageKey) ->
            activity.pendingNotificationOpen = null
            activity.openMessageByKey(connected, accountId, messageKey)
        }
        connected.dispatch(Intent.RefreshMail)
    }
    // Still on the connect thread, which is where this belongs: it talks to the provider.
    // A harness account is injected as a stored config, so the step that asks what to call
    // its sender never runs (MainActivityDevAccount.kt).
    try {
        seedHarnessSenderNames(connected, devMode)
    } catch (e: Exception) {
        // The core is on screen by now, so this may not end the launch it belongs to.
        logUiWarn("harness: no sender name was seeded: ${e.message}")
    }
}

// Screenshot only: brings the app up on the in-memory showcase dataset instead of the secure store's
// real accounts, so no personal mail can appear in a store screenshot. Nothing is persisted and no
// network is touched, the mailbox and calendar are served from bundled sample content, seeded in the
// language the chrome renders. Gated by `ShowcaseMode.isOn`, which is inert on a release build.
internal fun MainActivity.connectShowcase(locale: ShowcaseLocale) {
    val activity = this
    val deviceZone = deviceTimeZone()
    // The add-account capture takes the account-less boot: that screen is the one somebody meets
    // before they have a mailbox, and the seeded two-account dataset cannot reach it, because the
    // offer it carries is made only on a first run (docs/onboarding.md). The four `setup*`
    // documentation screens are NOT this: they photograph the detection flow, which is a later add,
    // and keep the seeded boot.
    val firstRun = ShowcaseMode.screen(activity) == ShowcaseScreen.ADD_ACCOUNT
    logUiInfo(
        if (firstRun) {
            "MAILCAL_SHOWCASE set, bringing up the account-less $locale showcase (the first-run screen)"
        } else {
            "MAILCAL_SHOWCASE set, bringing up the in-memory $locale showcase dataset"
        },
    )
    thread(name = "mailcal-showcase") {
        val connected = if (firstRun) {
            MailcalApp.newShowcaseFirstRun(
                activity.observer,
                CoreLogger,
                DiagnosticsPrefs.bootLogLevel(activity),
                deviceZone,
                locale,
            )
        } else {
            MailcalApp.newShowcase(
                activity.observer,
                CoreLogger,
                DiagnosticsPrefs.bootLogLevel(activity),
                deviceZone,
                locale,
                DeviceFacts.of(activity).deviceClass,
            )
        }
        activity.mainHandler.post {
            activity.app = connected
            connected.dispatch(Intent.ReportDeviceTimeZone(deviceZone))
            activity.timeZone = connected.timezoneSettings()
            activity.quoteSettings = connected.quoteSettings()
            activity.swipeSettings = connected.swipeSettings()
            activity.sendAccountSetting = connected.sendAccountSetting()
            activity.advancedPage = connected.advancedPage()
            activity.notificationsPage = connected.notificationsPage()
            activity.displaySettings = connected.displaySettings()
            activity.signatures = connected.signaturesPage()
            activity.pullWritingStyle(connected)
            activity.refreshAccountsSnapshot()
            // Raised while the showcase was built, before anything was listening for the signal.
            activity.pullNotices()
            activity.reload()
            activity.followListFeed(connected)
            // No account, so nothing to sync: the first-run screen draws none of it.
            if (!firstRun) {
                connected.dispatch(Intent.RefreshMail)
            }
            // The calendar screenshot drives to the grid (showingCalendar set pre-setContent); kick
            // its sync here now the core exists, mirroring the real Calendar tap (onShowCalendar) and
            // the Apple/Windows showcase drivers, so the agenda list fills and the grid re-keys.
            val screen = ShowcaseMode.screen(activity)
            if (screen == ShowcaseScreen.CALENDAR || screen == ShowcaseScreen.MEETING) {
                connected.dispatch(Intent.RefreshCalendar)
            }
        }
    }
}

// Opens a message for reading: records the opened header plus its conversation context (null for
// Opens a message identified only by its account id and provider key (e.g. from a notification
// deep-link). Looks up header fields from the current snapshot rows so the reading-screen header
// is populated if the message is already loaded; falls back to empty strings otherwise (the body
// still arrives via the core's fetch; the header will be blank until a future snapshot includes it).
internal fun MainActivity.openMessageByKey(app: MailcalApp, accountId: String, messageKey: String) {
    val flatRow = rows
        .filterIsInstance<SnapshotRow.Flat>()
        .firstOrNull { it.row.account == accountId && it.row.key == messageKey }
        ?.row
    val opened = OpenedMessage(
        account = accountId,
        key = messageKey,
        subject = flatRow?.subject ?: "",
        from = flatRow?.from ?: "",
        avatar = flatRow?.avatar ?: placeholderAvatar(),
        date = flatRow?.date ?: "",
    )
    // The message is the Mail tab's, so whatever stands in front of the tabs is dismissed first,
    // as a mail link dismisses it, or the tap would look like it did nothing.
    showingDiagnostics = false
    showingSettings = false
    openMessage(app, opened)
}

// a standalone message, the whole thread, newest-first, when opened from a conversation) and
// asks the core to fetch its body. Carrying the conversation through keeps the reading screen's
// older-messages strip alive as the user opens different messages on the same thread.
internal fun MainActivity.openMessage(
    app: MailcalApp,
    opened: OpenedMessage,
    conversation: List<ThreadMessage>? = null,
) {
    openedMessage = opened
    openedConversation = conversation
    reading = null
    // An open message is the Mail tab's; a notification can open one while another tab is up.
    destination = AppDestination.MAIL
    app.dispatch(Intent.OpenMessage(opened.account, opened.key))
}

/**
 * Whether the open message's account has left the mailbox, as one removed from Settings does while
 * the message waits in the Mail tab. An empty list is a mailbox not read yet rather than one with
 * no account: the last account leaving returns the app to setup (MainActivityAccountSettings.kt).
 */
internal fun outlivedItsAccount(opened: OpenedMessage?, accountIds: List<String>): Boolean =
    opened != null && accountIds.isNotEmpty() && opened.account !in accountIds

internal fun MainActivity.closeOpenedMessage() {
    openedMessage = null
    openedConversation = null
    reading = null
}

// The message a tap on a conversation row opens, `head` ([ListedOpening.head]), under the
// conversation's subject; the row's own summary when the conversation carries no messages.
internal fun MainActivity.threadHead(thread: ThreadRow, head: ThreadMessage?): OpenedMessage =
    OpenedMessage(
        account = head?.account ?: thread.account,
        key = head?.key ?: thread.latestKey,
        subject = thread.subject,
        from = head?.from ?: thread.latestFrom,
        avatar = head?.avatar ?: thread.avatar,
        date = head?.date ?: thread.latestDate,
    )

// Watches the device's default network and forwards each change to the core
// (ReportNetworkReachable): offline stops it attempting syncs (and raises the banner), online
// triggers a catch-up refresh that also re-dials any dropped provider connections. The callback
// fires with the current state on registration, so the core learns the initial state too; it's
// kept on the activity for [stopObservingNetwork].
internal fun MainActivity.observeNetworkReachability() {
    val activity = this
    val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return
    val callback = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) = report(true)
        override fun onLost(network: Network) = report(false)

        // Measurement only, deliberately OBSERVE-ONLY, nothing is dispatched into the core.
        // This is the signal the one connectivity bit never carried: whether THIS UID may use the
        // network, as opposed to whether the device has one. See NetworkBlockedLog.kt for why the
        // distinction is the whole bug, and why it must not reach the offline banner.
        override fun onBlockedStatusChanged(network: Network, blocked: Boolean) {
            logNetworkBlocked(activity, blocked)
        }

        private fun report(reachable: Boolean) {
            logNetworkReachability(activity, reachable)
            activity.mainHandler.post {
                activity.app?.dispatch(Intent.ReportNetworkReachable(reachable))
            }
        }
    }
    activity.networkCallback = callback
    cm.registerDefaultNetworkCallback(callback)
    // registerDefaultNetworkCallback fires onAvailable only when a default network exists, and
    // never fires on registration when there is none, so a launch in airplane mode would leave
    // the core thinking it's online. Report the current state once so the offline notice is right.
    val online = cm.getNetworkCapabilities(cm.activeNetwork)
        ?.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) == true
    activity.app?.dispatch(Intent.ReportNetworkReachable(online))
}

// The system holds the callback, and with it the activity, until it is unregistered.
internal fun MainActivity.stopObservingNetwork() {
    val callback = networkCallback ?: return
    networkCallback = null
    getSystemService(ConnectivityManager::class.java)?.unregisterNetworkCallback(callback)
}
