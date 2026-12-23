// The Compose tree onCreate hands to setContent, split out of MainActivity.kt: which top-level
// screen is showing (welcome, a message file, add-account, diagnostics, settings, or the running
// app's mail/calendar/contacts tabs, an open message being the Mail tab's), the composer over any of
// them, the standing prompts (an unfiled copy, a server found on another site, an invitation reply)
// that can be raised from any of them, and the "your name" step an account's arrival raises.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.mailcal_bindings.PreferenceIntent
import uniffi.mailcal_bindings.TimeFormat
import uniffi.mailcal_bindings.launchStatusAfterMs

// [showcase] is whether this is a screenshot (documentation) launch, decided once in
// MainActivityBoot.kt's prepareBoot() before setContent runs.
@Composable
internal fun MainActivity.MainScreen(showcase: Boolean) {
            AppTheme(appearance = appearance) {
              // The page every editor writes on follows the dark-messages preference as the core
              // last said it, and its sun/moon sets it (ComposerPage.kt).
              val core = app
              val darkMessages = displaySettings?.darkMessageBackground
              val composerPage = remember(core, darkMessages) {
                  if (core != null && darkMessages != null) {
                      ComposerPageHost(darkMessages, core::composerBackgroundChoice)
                  } else {
                      null
                  }
              }
              // Mail and calendar render times through the same ambient setting, so the app can
              // never disagree with itself about whether it is 14:05 or 2:05 PM.
              androidx.compose.runtime.CompositionLocalProvider(
                  LocalUse24Hour provides (
                      displaySettings?.let { it.timeFormat == TimeFormat.TWENTY_FOUR_HOUR } ?: LocalUse24Hour.current
                  ),
                  LocalComposerPage provides composerPage,
              ) {
                // Ask for notification permission (Android 13+) only once at least one account
                // exists, a returning user is asked on this launch, a first-time user right after
                // their first account connects (needsSetup → false). Prompting on the empty setup
                // screen is premature. Idempotent + re-checks at post time, so a denial never crashes.
                //
                // It also waits for the usage-statistics question to be settled, so the two asks
                // never stack. That is not just about a first run: a *returning* user upgrading
                // into this version already has accounts (needsSetup is false at launch), so
                // without this guard the system dialog would open straight on top of the welcome
                // screen.
                //
                // A showcase run never asks: it reports needsSetup = false (it seeds its own
                // accounts), and on a device that hasn't granted the permission yet the system
                // dialog would land right on top of the screenshot being taken.
                LaunchedEffect(needsSetup, analyticsConsent?.asked) {
                    if (!needsSetup && !showcase && analyticsConsent?.asked == true) {
                        maybeRequestNotificationPermission()
                    }
                }
                // A message file handed over opens once the core is: at once in a running app, and
                // after the launch status on a cold start (MessageFileIntake.kt).
                LaunchedEffect(app, pendingMessageFile) {
                    val core = app ?: return@LaunchedEffect
                    val uri = pendingMessageFile ?: return@LaunchedEffect
                    pendingMessageFile = null
                    openMessageFile(core, uri)
                }
                Surface(modifier = Modifier.fillMaxSize()) {
                    val ctx = LocalContext.current
                    val instance = app
                    val opened = openedMessage
                    val messageFile = openedMessageFiles.lastOrNull()
                    val launching = launch
                    val failure = launching?.failure
                    when {
                        // First boot: welcome the user and ask the one question, before setup and
                        // before anything else. The gate is the core's, not the UI's, `asked`
                        // also covers a returning user upgrading into this version, who has
                        // accounts already but has never been asked. The showcase and the demo
                        // report it settled (they have no store to record an answer in), so no
                        // screenshot run ever sees this.
                        instance != null && analyticsConsent?.asked == false -> WelcomeScreen(
                            payloadPreview = { instance.analyticsPayloadPreview() },
                            // The decision raises SETTINGS, whose pull takes this screen down.
                            onGetStarted = { share ->
                                instance.setPreference(PreferenceIntent.SetAnalyticsConsent(share))
                            },
                        )
                        // A message from a file or an attachment over whatever the app was showing,
                        // which stays as it was beneath it; back closes it. It needs no account, so
                        // it shows over setup too.
                        instance != null && messageFile != null ->
                            Box(modifier = Modifier.fillMaxSize().systemBarsPadding()) {
                                MessageFileContent(instance, messageFile)
                            }
                        // A notification tapped while another account is being added: the message
                        // shows over the form, which keeps what was typed, and Back returns to it.
                        // Outside the tab scaffold, so it clears the system bars itself.
                        instance != null && addingAccount && !needsSetup && opened != null ->
                            Box(modifier = Modifier.fillMaxSize().systemBarsPadding()) {
                                ReadingTabContent(instance, opened)
                            }
                        // First run (no account yet) or adding another: collect + validate the
                        // config in the form, then connect it as a new account via the shared
                        // addAccount path. A build error returns inline; a failed connect comes
                        // back via `addError` shown on the form.
                        instance != null && (needsSetup || addingAccount) ->
                            AccountSetupTabContent(instance, ctx)
                        // The Diagnostics screen, checked BEFORE Settings so it wins while both
                        // flags are true. The debug toggle raises/lowers the LIVE core's log
                        // ceiling; the persisted choice is applied at the next boot (connect /
                        // showcase / background worker) via DiagnosticsPrefs.bootLogLevel.
                        instance != null && showingDiagnostics -> DiagnosticsScreen(
                            onSetLogLevel = { instance.setLogLevel(it) },
                            onBack = { showingDiagnostics = false },
                        )
                        // The unified Settings screen, swapped in over the mailbox.
                        instance != null && showingSettings && !settingsOverComposer -> SettingsTabContent(instance)
                        instance != null -> MailboxTabContent(instance)
                        failure != null -> LaunchFailureView(
                            failure = failure,
                            retrying = launching.retrying,
                            retryFailed = launching.retryFailed,
                            onRetry = launching::retry,
                        )
                        else -> LaunchStatus(launchStatusAfterMs().toLong())
                    }
                    // The composer, over whichever screen raised it: a reply from the reading view,
                    // a new message from the list and an Outbox edit open the same one.
                    if (instance != null) {
                        ComposerPane(instance)
                        if (settingsOverComposer) SettingsOverComposer(instance)
                    }
                    // The account connected: ask what to call its sender. Rendered here rather
                    // than inside the setup screen because that screen is gone by now, and the
                    // browser sign-ins never showed it (docs/sending.md).
                    SenderNameStepDialog(
                        account = senderNamePrompt,
                        suggest = { id ->
                            // A provider round trip, so off the main thread; an account with no
                            // server-side name simply answers empty.
                            withContext(Dispatchers.IO) {
                                instance?.suggestedSenderName(id).orEmpty()
                            }
                        },
                        // Each added account is asked in turn (MainActivitySetupFlow.kt).
                        onSave = { id, name ->
                            instance?.setAccountSenderName(id, name)
                            askNextSenderName()
                        },
                        onDismiss = { askNextSenderName() },
                    )
                    // A calendar or address book server found on another site: asked from the
                    // calendar, the contacts list or the account's page, so drawn over all three.
                    ServerChangeDialog(accountSettings.serverChange) { allowServerChange(it) }
                }
              }
            }
        }
