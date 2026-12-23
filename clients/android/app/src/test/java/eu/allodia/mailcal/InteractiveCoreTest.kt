// One core for the process, however many activities it sees, and whom its signals reach.
package eu.allodia.mailcal

import java.util.concurrent.CountDownLatch
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit.SECONDS
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertThrows
import org.junit.Test
import uniffi.mailcal_bindings.Observer
import uniffi.mailcal_bindings.Surface

class InteractiveCoreTest {
    private val cores = InteractiveCore<Any>()

    private class Activity : Observer {
        val signals = mutableListOf<Surface>()

        override fun surfaceChanged(surface: Surface) {
            signals += surface
        }
    }

    @Test
    fun `an activity made anew takes the core there is`() {
        assertNull(cores.current())
        val first = cores.over("files", ::Any)

        assertSame(first, cores.over("files", ::Any))
        assertSame(first, cores.current())
        assertNotSame(first, cores.over("files/dev", ::Any))
    }

    @Test
    fun `an activity that starts while the core is still opening waits for it`() {
        val opened = AtomicInteger()
        val opening = CountDownLatch(1)
        val answers = LinkedBlockingQueue<Any>()
        val launch = {
            answers += cores.over("files") {
                opened.incrementAndGet()
                opening.countDown()
                Thread.sleep(100)
                Any()
            }
        }
        thread(block = launch)
        opening.await(10, SECONDS)
        thread(block = launch)

        assertSame(answers.poll(10, SECONDS), answers.poll(10, SECONDS))
        assertEquals(1, opened.get())
    }

    @Test
    fun `a core that did not open is opened by the next attempt`() {
        assertThrows(IllegalStateException::class.java) {
            cores.over("files") { error("the store is damaged") }
        }
        assertNull(cores.current())
        cores.over("files", ::Any)
    }

    @Test
    fun `signals reach the last activity, also when the one before it ends later`() {
        val (before, after) = Activity() to Activity()
        cores.signals.reach(before)
        cores.signals.surfaceChanged(Surface.NOTICES)
        cores.signals.reach(after)
        cores.signals.leave(before)
        cores.signals.surfaceChanged(Surface.SETTINGS)
        cores.signals.leave(after)
        cores.signals.surfaceChanged(Surface.MAILBOX_LIST)

        assertEquals(listOf(Surface.NOTICES), before.signals)
        assertEquals(listOf(Surface.SETTINGS), after.signals)
    }
}
