// What Settings → Automatic replies draws and what it asks of the core (docs/automatic-replies.md).
// The page is the core's record, read again on the AUTOMATIC_REPLIES and SETTINGS signals; the form
// is held in the core, so nothing here is a copy of the reply, and no rule about it is decided here.
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import uniffi.mailcal_bindings.AutomaticRepliesIntent
import uniffi.mailcal_bindings.AutomaticRepliesPage
import uniffi.mailcal_bindings.AutomaticReplyChange

/** The page as last read, held by the activity. */
internal class AutomaticRepliesHolder {
    var page by mutableStateOf<AutomaticRepliesPage?>(null)
}

/** Settings → Automatic replies' record and the calls its screen makes. */
internal class AutomaticRepliesUi(
    val page: AutomaticRepliesPage?,
    // Every intent returns at once; the AUTOMATIC_REPLIES signal draws what it came to.
    val onIntent: (AutomaticRepliesIntent) -> Unit,
    // The page came on screen: the core reads every account's reply again. It has no closing call.
    val onOpened: () -> Unit = {},
    // The page's Sign in again remedy for this account: the account page's own browser sign-in.
    val onSignInAgain: (account: String) -> Unit = {},
    // How long a held control keeps its usual look (docs/waiting.md rule 8): the core's
    // `heldLookAfterMs()`, read by the activity; null draws a held control held at once.
    val heldLookAfterMs: Long? = null,
) {
    /** One edit to the form, sent as it is made. */
    fun change(change: AutomaticReplyChange) = onIntent(AutomaticRepliesIntent.Change(change))
}

/**
 * Tells the core each time the activity resumes, which is each time the app comes to the front
 * (docs/automatic-replies.md rule 4), so the notice that a reply is being sent follows a change made
 * elsewhere. Every resume is told: the core limits how often it actually reads.
 */
internal class ForegroundReturns(private val returned: () -> Unit) : DefaultLifecycleObserver {
    override fun onResume(owner: LifecycleOwner) = returned()
}
