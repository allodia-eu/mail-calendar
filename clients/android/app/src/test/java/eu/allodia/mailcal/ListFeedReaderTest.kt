// The loop that waits on the list feed: one at a time over the process's one core, and one that
// lets go of the feed however it ends.
package eu.allodia.mailcal

import kotlin.coroutines.EmptyCoroutineContext
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Test
import uniffi.mailcal_bindings.ListFeedInterface
import uniffi.mailcal_bindings.ListFeedSeen
import uniffi.mailcal_bindings.ListFeedUpdate

class ListFeedReaderTest {
    private val events = Channel<String>(Channel.UNLIMITED)
    private val list = FedMailList()
    private val reader = ListFeedReader()

    private inner class Feed(val name: String) : ListFeedInterface, AutoCloseable {
        val updates = Channel<ListFeedUpdate>(Channel.UNLIMITED)

        override suspend fun next(seen: ListFeedSeen): ListFeedUpdate? {
            events.send("$name next ${seen.list}")
            return updates.receiveCatching().getOrNull()
        }

        // Says so before it ends the wait, so a caller's stop is always told ahead of the reader's.
        override fun stop() {
            events.trySend("$name stop")
            updates.close()
        }

        override fun close() {
            events.trySend("$name close")
        }
    }

    private fun follow(scope: CoroutineScope, feed: Feed?) =
        reader.follow(scope, { feed }, list::seen, EmptyCoroutineContext) { update ->
            list.take(update)
            events.trySend("drawn")
        }

    private suspend fun expect(vararg expected: String) =
        assertEquals(expected.toList(), List(expected.size) { withTimeout(5_000) { events.receive() } })

    @Test
    fun `each call says what was drawn, and a stopped feed is let go of`() = runBlocking {
        val scope = CoroutineScope(Dispatchers.Default)
        val feed = Feed("a")
        follow(scope, feed)
        expect("a next null")
        feed.updates.send(window(4, "ab"))
        expect("drawn", "a next 4")
        feed.stop()
        expect("a stop", "a stop", "a close")
        scope.cancel()
    }

    @Test
    fun `the end of the screen ends the wait and lets go of the feed`() = runBlocking {
        val scope = CoroutineScope(Dispatchers.Default)
        follow(scope, Feed("a"))
        expect("a next null")
        scope.cancel()
        expect("a stop", "a close")
    }

    @Test
    fun `the next activity waits only once the one before it has let go`() = runBlocking {
        val scope = CoroutineScope(Dispatchers.Default)
        follow(scope, Feed("a"))
        expect("a next null")
        follow(scope, Feed("b"))
        expect("a stop", "a close", "b next null")
        scope.cancel()
    }

    @Test
    fun `a core that offers no feed is left alone`() = runBlocking {
        follow(this, null)
        // Ends only once the loop has: nothing goes on waiting.
    }
}
