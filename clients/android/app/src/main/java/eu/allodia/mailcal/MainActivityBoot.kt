// Boot-time setup and intent handling, split out of MainActivity.kt: the pre-Compose part of
// onCreate (edge-to-edge, the rotating file log, a cold-start deep-link/mailto extraction, the
// dev-account override, the showcase dataset dispatch) and the two intent readers onNewIntent
// shares with it.
package eu.allodia.mailcal

import android.content.Intent as AndroidIntent
import android.content.pm.ApplicationInfo
import android.net.Uri
import android.os.Build
import androidx.activity.enableEdgeToEdge
import uniffi.mailcal_bindings.MailtoPrefill
import uniffi.mailcal_bindings.isReservedConfig
import uniffi.mailcal_bindings.parseMailtoUri
import uniffi.mailcal_bindings.storedAccountIsReadable
import uniffi.mailcal_bindings.storedAppearance

// What onCreate needs after `setContent`, to start the launch: where the account configs come from,
// whether this is a showcase (screenshot) launch, and the decoded dev-account override (null on a
// release build or a `personal`/unset launch).
internal class MainActivityBootPlan(
    // Reads the secure store, so it blocks and may throw: for a background thread (Launch.kt).
    val accounts: () -> List<String>,
    val showcase: Boolean,
    val devMode: String?,
)

// Everything onCreate does before handing control to Compose: draws edge-to-edge, opens the
// rotating file log, captures a cold-start notification/mailto deep-link, resolves the dev-account
// override, picks the launch appearance, and (for a showcase launch) drives straight to the
// screenshot's target screen. Returns what the final connect()/connectShowcase() call below
// setContent needs.
internal fun MainActivity.prepareBoot(): MainActivityBootPlan {

        // Draw edge-to-edge on EVERY Android version, not just the ones that force it.
        //
        // From API 35 the platform enforces edge-to-edge for targetSdk >= 35 and ignores
        // `statusBarColor` outright, so the app already ran this way on Android 15+, and the
        // screens are written for it (see SystemBarInsetsTest). Below 35 the platform still
        // painted the status bar itself, using the AppCompat.Light theme's `colorPrimaryDark`:
        // a grey #757575 band. AppTheme meanwhile asks for DARK status-bar icons because the app
        // behind it is white, dark icons on grey, which on a Galaxy Note 20 (API 33) made the
        // clock and battery genuinely hard to read.
        //
        // Calling this makes the bars transparent everywhere, so the one appearance decision
        // AppTheme makes is correct on every version instead of only the newest ones.
        enableEdgeToEdge()

        // Open the rotating file log first (under app-private internal storage, the same
        // dataDir the engine store uses) so boot diagnostics are captured from the first line.
        FileLog.init(filesDir.absolutePath)
        logUiInfo(
            "activity created (${Build.MANUFACTURER} ${Build.MODEL}, " +
                "Android ${Build.VERSION.RELEASE}, SDK ${Build.VERSION.SDK_INT})",
        )

        // A cold-start from a new-mail notification carries the account + message to open.
        // Store it so connect() can drain it once the Rust app is ready.
        pendingNotificationOpen = notificationDeepLink(intent)
        // A cold start from a tapped mail link (`mailto:`). Assigned directly rather than through
        // openMailLink(): nothing is on screen yet to clear.
        pendingMailto = mailLinkPrefill(intent)
        // A cold start from a share. Unlike the mail link this cannot be assigned directly: the
        // files have to be copied out of the sending app first, so it lands later, through the
        // same path a share arriving at a running app takes.
        if (ShareLaunch.carriesShare(intent?.action)) {
            openShare(intent!!)
        }
        // A cold start from a message file: it opens once the core is (MainActivityScreen.kt).
        pendingMessageFile = messageFileUri(intent)

        // Every stored account's config is read from the OS secure store once the window is up, and
        // all are connected over one engine (Launch.kt). With nothing stored (first run) the app
        // comes up account-less and we render the in-app setup form. The engine store lives in
        // app-private internal storage.
        // A debug launch may override the accounts to target the local Stalwart harness instead of
        // the stored (personal) accounts. Decode the override mode once here (debug builds only;
        // null in normal/release use), it drives both the injected harness configs and the
        // isolated store subdir at connect() below, so the two never disagree. When active, the
        // engine store goes in a separate subdir so test data never mixes with real accounts.
        val devMode = if ((applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0) {
            intent?.getStringExtra("MAILCAL_DEV_ACCOUNT")
        } else {
            null
        }
        // Dev/verification only: point the autodetect JMAP probe at the local Stalwart
        // harness (which the typed domain, e.g. test.local, can't resolve). The core reads
        // this env var under debug/dev-harness builds only. Pair with `adb reverse tcp:28080`.
        if ((applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0) {
            intent?.getStringExtra("MAILCAL_AUTODETECT_WELL_KNOWN_BASE")?.let { base ->
                android.system.Os.setenv("MAILCAL_AUTODETECT_WELL_KNOWN_BASE", base, true)
            }
            // The showcase's staged questions, which the core reads only in a development build
            // (build-and-run.sh's): a calendar server found on another site, both reauth notices,
            // every question as a notice, and the writing assistant offered with what it needs.
            // The list feed is a development build's too (docs/list-feed.md).
            for (staged in listOf(
                "MAILCAL_SHOWCASE_SERVER_CHANGE",
                "MAILCAL_SHOWCASE_REAUTH",
                "MAILCAL_SHOWCASE_QUESTIONS",
                "MAILCAL_OFFER_AI",
                "MAILCAL_LIST_FEED",
            )) {
                intent?.getStringExtra(staged)?.let { android.system.Os.setenv(staged, it, true) }
            }
        }
        val devConfigs = devConfigs(devMode)
        // Before setContent, so the first frame is already in the chosen scheme rather than the
        // device's, the core is minutes of network away and this is one small file on disk.
        val dataDir = engineDataDir(devDataSubdir(devMode))
        appearance = AppearanceMode.atLaunch(this, dataDir)
        AppearanceMode.keepForNextLaunch(this, storedAppearance(dataDir))
        val showcase = ShowcaseMode.isOn(this)
        val context = applicationContext
        val accounts: () -> List<String> = when {
            showcase -> { { emptyList() } }
            // A dev launch connects its canned harness account, plus the one stored entry that is
            // not a mail account (devCarriedOverConfigs), so an Allodia sign-in made in this mode
            // is still there at the next launch.
            devMode == DEV_LINKED -> { { devConfigs.orEmpty() } }
            devConfigs != null -> { { devConfigs + devCarriedOverConfigs(SecureStore.configs(context)) } }
            else -> { { SecureStore.configs(context) } }
        }
        // The showcase seeds its own two accounts, so it never shows the setup form, unless the
        // screenshot being taken is *of* that form.
        //
        // "No MAIL account" rather than "nothing stored": the Allodia grant and the own AI
        // endpoint's key share this store under reserved ids, so somebody who signs in on the
        // first-run screen and quits before adding a mailbox would otherwise be met at the next
        // launch by an empty inbox and no way back to setup (needsMailSetup).
        // The add-account capture is the one showcase run that DOES want the setup form, and wants
        // it as the required first one: the offer above the address field is made once and never
        // again to somebody who already has an account (docs/onboarding.md), and `firstRun` on that
        // screen is this flag (MainActivitySetupTab.kt). Every other showcase run seeds two
        // accounts and shows no form at all.
        needsSetup = showcase && ShowcaseMode.screen(this) == ShowcaseScreen.ADD_ACCOUNT
        if (showcase) {
            // The periodic worker builds its own headless core over the *stored* accounts, so it
            // would sync the developer's real mail and could raise a real new-mail notification:
            // sender and subject and all, over the screenshot. Application.onCreate enqueued it
            // before it could know this was a showcase launch; cancel it now.
            MailSyncScheduler.cancel(this)
            when (ShowcaseMode.screen(this)) {
                ShowcaseScreen.SETTINGS -> showingSettings = true
                // Nothing to drive: this run booted with no account, so `needsSetup` above already
                // puts the required first-run form on screen, card and all. Setting
                // `addingAccount` would be the LATER add, which deliberately makes no offer.
                ShowcaseScreen.ADD_ACCOUNT -> {}
                // One arm for all four: opening the form is the whole drive. Which step the
                // documentation screens land on is decided inside AccountSetupFlow, from
                // `ShowcaseMode.setupSeed` and the core's scripted detection, so this never has
                // to know, and can never disagree with, what the app would really show.
                ShowcaseScreen.SETUP_EMAIL,
                ShowcaseScreen.SETUP_DETECTED, ShowcaseScreen.SETUP_UNTRUSTED,
                ShowcaseScreen.SETUP_MANUAL,
                -> addingAccount = true
                // The grid opens on today's week and pulls its own page from the seeded core, so the
                // flag is all it needs here; connectShowcase kicks the calendar sync once connected.
                // Opening ON the calendar makes it home, so back closes the app from there rather
                // than detouring through a mailbox the run never showed. The meeting screenshot
                // opens its event's detail over the same grid (ShowcaseMode.openingEvent).
                ShowcaseScreen.CALENDAR, ShowcaseScreen.MEETING -> {
                    destination = AppDestination.CALENDAR
                    homeDestination = AppDestination.CALENDAR
                }
                // Both need a loaded row before they can open anything, so they are driven from
                // the mailbox reload (driveShowcaseOpenIfReady) rather than from here.
                ShowcaseScreen.LIST, ShowcaseScreen.REPLY, ShowcaseScreen.INVITATION -> {}
            }
        }

    return MainActivityBootPlan(accounts, showcase, devMode)
}

// Extracts the composer prefill from a mail-link launch, or null when this intent is not one
// (the common case, every OAuth redirect also arrives as ACTION_VIEW). `MailtoLaunch` gates
// the action + scheme; the shared core parses the URI, so the header allowlist and the
// injection defences are identical on every platform (docs/composer-security.md, Gate 12).
internal fun mailLinkPrefill(intent: AndroidIntent?): MailtoPrefill? {
    val data = intent?.data ?: return null
    if (!MailtoLaunch.carriesMailLink(intent.action, data.scheme)) {
        return null
    }
    // The URI is message content end to end, recipients, subject, body. Record THAT one
    // arrived and nothing of what it said (docs/logging.md).
    return parseMailtoUri(data.toString())?.also { logUiInfo("mail link received") }
}

// Opens the composer on a mail link that arrived while the app was running. The mailbox is what
// opens the composer for a link, so whatever was in front of it is dismissed first, otherwise the
// link waits behind the reading view, the calendar, Contacts or Settings and the tap looks like it
// did nothing. `homeDestination` is deliberately left where it was: a mail link is not the user
// choosing which surface the app opens on, so system back must still walk down to the floor
// they picked. A composer already open or on its way is left alone: the link stays pending until
// it closes, so a link can never replace a draft the user is in the middle of.
internal fun MainActivity.openMailLink(prefill: MailtoPrefill) {
    openedMessage = null
    openedConversation = null
    showingDiagnostics = false
    showingSettings = false
    destination = AppDestination.MAIL
    pendingMailto = prefill
}

// What a launch delivered to the already-running activity means, in the order the answers exclude
// each other. Each branch returns, so an intent is acted on once.
//
// Order matters where two could match. A notification tap is checked first because it names a
// message outright; a mail link before a share, because a `mailto:` is not a file and the share
// branch must never see one; a message file, which is a `content:` URI; the OAuth redirects last, since they are the only ones dispatched on
// the URI's scheme and every earlier branch has already declined.
internal fun MainActivity.routeNewIntent(intent: AndroidIntent) {
    // A notification tap while the app is already running: open the message immediately if the
    // Rust app is ready, otherwise queue it for the connect() drain.
    notificationDeepLink(intent)?.let { (accountId, messageKey) ->
        val current = app
        if (current != null) {
            openMessageByKey(current, accountId, messageKey)
        } else {
            pendingNotificationOpen = Pair(accountId, messageKey)
        }
        return
    }
    mailLinkPrefill(intent)?.let { prefill ->
        openMailLink(prefill)
        return
    }
    // A share: staging its files is asynchronous, so this returns straight away and the composer
    // opens when openShare's callback lands.
    if (ShareLaunch.carriesShare(intent.action)) {
        openShare(intent)
        return
    }
    // A message file opens read-only over whatever is on screen, once the core is open.
    messageFileUri(intent)?.let { uri ->
        pendingMessageFile = uri
        return
    }
    val data = intent.data ?: return
    completeOAuthRedirect(data)
}

// Opens a composer for what another app shared, once its files have been copied out of the
// sending app's provider. A share carrying nothing usable is ignored rather than answered with a
// blank composer over whatever the user was doing: they asked to send *those files*.
//
// The surfaces are cleared exactly as a mail link clears them, and for the same reason: a share
// waiting behind Settings or the calendar looks like it did nothing. `homeDestination` is
// left alone, so system back still walks down to the floor the user picked.
internal fun MainActivity.openShare(intent: AndroidIntent) {
    readShare(this, intent) { prefill ->
        if (prefill.isEmpty) {
            logUiInfo("share carried nothing to open a composer with")
            return@readShare
        }
        openedMessage = null
        openedConversation = null
        showingDiagnostics = false
        showingSettings = false
        destination = AppDestination.MAIL
        pendingShare = prefill
    }
}

// The message file a launch hands over to open, or null when this intent is not one.
internal fun messageFileUri(intent: AndroidIntent?): Uri? {
    val data = intent?.data ?: return null
    return data.takeIf { MessageFileLaunch.carriesMessageFile(intent.action, it.scheme) }
}

// Extracts a notification deep-link from an intent, or returns null if the intent was not
// produced by a per-message notification tap. Both extras must be present and non-blank.
internal fun notificationDeepLink(intent: AndroidIntent?): Pair<String, String>? {
    val accountId = intent?.getStringExtra(MailNotifier.EXTRA_ACCOUNT_ID)?.takeIf { it.isNotBlank() }
    val messageKey = intent?.getStringExtra(MailNotifier.EXTRA_MESSAGE_KEY)?.takeIf { it.isNotBlank() }
    return if (accountId != null && messageKey != null) Pair(accountId, messageKey) else null
}

// A Microsoft or Google OAuth redirect returns to onNewIntent (singleTask + the manifest
// intent-filters): if [data] is one of our custom-scheme callbacks, complete that sign-in with
// the captured URL, dispatching by the redirect scheme. The decision is a pure function of the
// scheme and the host (OAuthRedirect) so the JVM suite can assert it, in particular that JMAP and
// the Allodia account, which share the application-id scheme, are told apart by their host.
//
// An existing account's sign-in from Settings or a notice, a separate server's and the Allodia
// account's are the core's, and take the redirect they wait on before any setup flow does; a setup
// flow opening its browser on the same redirect cancelled the core's first
// (MainActivityBrowserSignIn.kt).
internal fun MainActivity.completeOAuthRedirect(data: Uri) {
    if (redirectToSignIn(data)) return
    when (
        OAuthRedirect.of(
            scheme = data.scheme,
            host = data.host,
            googleScheme = GoogleOAuthConfig.REDIRECT_SCHEME,
            microsoftScheme = MicrosoftOAuthConfig.REDIRECT_SCHEME,
            appScheme = JmapOAuthConfig.REDIRECT_SCHEME,
        )
    ) {
        OAuthRedirect.GOOGLE -> completeGoogleLogin(data.toString())
        OAuthRedirect.MICROSOFT -> completeMicrosoftLogin(data.toString())
        // The Allodia account's sign-in is the core's, so one arriving here was cancelled.
        OAuthRedirect.ALLODIA -> logUiWarn("allodia: the browser returned to a sign-in no longer waiting")
        OAuthRedirect.IMAP -> completeImapSignIn(data.toString())
        OAuthRedirect.JMAP -> completeJmapSignIn(data.toString())
        // The answer went to the core through the loopback; this only brings the app back.
        OAuthRedirect.ZOOM_RETURN -> Unit
        null -> Unit
    }
}

/**
 * Whether no config in [configs] is a mail account the core can read, so the app opens on account
 * setup. One that is damaged does not count: signing in to that account again replaces it
 * (docs/boot-sequence.md). [isMailAccount] is the core's answer, passed in so the JVM suite, which
 * never loads the cdylib, can reach this.
 */
internal fun needsMailSetup(configs: List<String>, isMailAccount: (String) -> Boolean = ::isMailAccount): Boolean =
    configs.none(isMailAccount)

// Not one of the entries the core keeps for itself (the Allodia sign-in, an endpoint's key).
internal fun isMailAccount(config: String): Boolean = storedAccountIsReadable(config) && !isReservedConfig(config)
