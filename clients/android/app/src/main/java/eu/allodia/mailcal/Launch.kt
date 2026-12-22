// Reading the stored accounts and opening the core over them, off the main thread, and what stops
// either (docs/boot-sequence.md). The decisions are here rather than in MainActivity, and take
// their threads and the store as parameters, so the JVM suite can reach them.
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import uniffi.mailcal_bindings.isReservedConfig

/** Why the launch ended without a mailbox. */
internal sealed interface LaunchFailure {
    /** The secure store did not answer, so what is stored in it is not known. */
    data object AccountsUnreadable : LaunchFailure

    /** The core did not open, with its reason if it gave one. */
    data class CoreFailed(val reason: String?) : LaunchFailure
}

internal class Launch(
    /** Runs work that may block. */
    private val background: (() -> Unit) -> Unit,
    /** Runs on the main thread, in the order handed over. */
    private val main: (() -> Unit) -> Unit,
    /** The configs to open over. Throws when they could not be read. */
    private val read: () -> List<String>,
    /** On the main thread, before the core opens: whether no mail account is stored. */
    private val onRead: (firstRun: Boolean) -> Unit,
    /** Opens the core over the configs, on the background thread, and puts it on screen. */
    private val open: (List<String>) -> Unit,
    private val isReserved: (String) -> Boolean = ::isReservedConfig,
) {
    /** Why the last attempt ended, until one succeeds. */
    var failure by mutableStateOf<LaunchFailure?>(null)
        private set

    /** Whether an attempt asked for with [retry] is running. */
    var retrying by mutableStateOf(false)
        private set

    /** Whether an attempt asked for with [retry] has failed too, so another may not help either. */
    var retryFailed by mutableStateOf(false)
        private set

    fun start() = background(::attempt)

    /** Starts another attempt, unless one is running. */
    fun retry() {
        if (failure == null || retrying) return
        retrying = true
        start()
    }

    private fun attempt() {
        val configs = try {
            read()
        } catch (e: Exception) {
            logUiError("launch: the stored accounts could not be read, so none was opened: ${described(e)}")
            return end(LaunchFailure.AccountsUnreadable)
        }
        logUiInfo("boot loaded ${configs.size} account config(s)")
        val firstRun = needsMailSetup(configs, isReserved)
        main { onRead(firstRun) }
        try {
            open(configs)
        } catch (e: Exception) {
            val reason = coreErrorText(e)
            logUiError("launch: the core could not be opened: ${reason ?: e.javaClass.simpleName}")
            return end(LaunchFailure.CoreFailed(reason))
        }
        end(null)
    }

    private fun end(with: LaunchFailure?) = main {
        failure = with
        retryFailed = with != null && (retryFailed || retrying)
        retrying = false
    }
}

// The exception and its causes: the Keystore says what went wrong in the innermost one.
private fun described(error: Throwable): String =
    generateSequence(error) { it.cause }.take(4)
        .joinToString(", caused by ") { "${it.javaClass.simpleName} (${it.message})" }

/**
 * This core, once [prepare] has made it ready. A failure closes it before it is thrown on: the next
 * attempt opens another over the same store.
 */
internal fun <T : AutoCloseable> T.readiedBy(prepare: (T) -> Unit): T {
    var ready = false
    try {
        prepare(this)
        ready = true
    } finally {
        if (!ready) close()
    }
    return this
}
