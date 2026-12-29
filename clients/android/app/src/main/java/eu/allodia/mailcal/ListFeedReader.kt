// The loop that waits on the core's list feed (docs/list-feed.md).
package eu.allodia.mailcal

import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.mailcal_bindings.ListFeedInterface
import uniffi.mailcal_bindings.ListFeedSeen
import uniffi.mailcal_bindings.ListFeedUpdate

/**
 * Reads the list feed of the process's one core, for one activity at a time: the core remembers
 * one window handed out, so two readers would each be sent whole windows in turn. Called on the
 * main thread.
 */
internal class ListFeedReader {
    private var reading: Job? = null

    /**
     * Waits for updates off the main thread until [scope] ends, and hands each to [draw] in the
     * [drawing] context. The next wait starts once it was drawn, so a burst arrives as one update.
     * [open] answers null in a core that offers no feed.
     */
    fun <F> follow(
        scope: CoroutineScope,
        open: () -> F?,
        seen: () -> ListFeedSeen,
        drawing: CoroutineContext = Dispatchers.Main,
        draw: (ListFeedUpdate) -> Unit,
    ) where F : ListFeedInterface, F : AutoCloseable {
        val before = reading
        reading = scope.launch(Dispatchers.Default) {
            before?.cancelAndJoin()
            val feed = open() ?: return@launch
            try {
                while (true) {
                    val update = feed.next(seen()) ?: break
                    withContext(drawing) { draw(update) }
                }
            } finally {
                feed.stop()
                feed.close()
            }
        }
    }
}
