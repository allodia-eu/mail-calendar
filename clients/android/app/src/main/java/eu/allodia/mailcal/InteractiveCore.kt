// The one core the app's screens use. Android ends an activity and makes another in the same process
// (a language chosen in Settings, a launch after the task was closed), and two interactive cores
// over one data directory are not supported (docs/credential-record.md, section 4). So the core is
// the process's, and an activity takes the one there is. Generic, so the JVM suite can reach it.
package eu.allodia.mailcal

import uniffi.mailcal_bindings.Observer
import uniffi.mailcal_bindings.Surface

internal class InteractiveCore<T : Any> {
    private class Held<T>(val dataDir: String, val core: T)

    @Volatile
    private var held: Held<T>? = null

    /** What the core signals to, for as long as it lives. */
    val signals = CoreSignals()

    /** The core there is, for the background pass to use rather than open its own. */
    fun current(): T? = held?.core

    /** The core over [dataDir], which [open] opens when there is none. Blocks while it does. */
    @Synchronized
    fun over(dataDir: String, open: () -> T): T {
        held?.takeIf { it.dataDir == dataDir }?.let { return it.core }
        return open().also { held = Held(dataDir, it) }
    }
}

/** Passes the core's signals to the activity there is, which need not be the one that opened it. */
internal class CoreSignals : Observer {
    @Volatile
    private var activity: Observer? = null

    @Synchronized
    fun reach(observer: Observer) {
        activity = observer
    }

    /** Lets go of [observer], unless another activity has taken its place. */
    @Synchronized
    fun leave(observer: Observer) {
        if (activity === observer) activity = null
    }

    override fun surfaceChanged(surface: Surface) {
        activity?.surfaceChanged(surface)
    }
}
