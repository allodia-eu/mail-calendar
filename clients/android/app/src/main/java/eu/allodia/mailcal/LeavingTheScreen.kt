// What the app stores as it leaves the screen, where the system may end it without asking
// (docs/waiting.md, rule 7; docs/credential-record.md, section 4). Out of MainActivity, and over
// functions rather than the core, so the JVM suite can reach it.
package eu.allodia.mailcal

import kotlin.concurrent.thread
import uniffi.mailcal_bindings.MailcalApp

internal class LeavingTheScreen(
    /** Finishes a setting still being written, on the disk. */
    private val finishSavingSettings: () -> Unit,
    /** Offers the secure store what it refused earlier; whether every sign-in is stored now. */
    private val storeUnsavedSignIns: () -> Boolean,
) {
    constructor(app: MailcalApp) : this(app::finishSavingSettings, app::storeUnsavedSignIns)

    /**
     * Waits for the settings alone, which would die with the process on another thread. The sign-ins
     * run that risk, because the Keystore may take seconds, or not answer.
     */
    fun store() {
        finishSavingSettings()
        thread(name = "mailcal-store-sign-ins") {
            if (!storeUnsavedSignIns()) {
                logUiWarn("a renewed sign-in could not be saved; its account may ask to sign in again")
            }
        }
    }
}
