// What is stored as the app leaves the screen, and which part of it the main thread waits for.
package eu.allodia.mailcal

import java.util.concurrent.CountDownLatch
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit.SECONDS
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class LeavingTheScreenTest {
    private val calls = LinkedBlockingQueue<Pair<String, Thread>>()

    private fun leaving(storeUnsavedSignIns: () -> Boolean) = LeavingTheScreen(
        finishSavingSettings = { calls.add("settings" to Thread.currentThread()) },
        storeUnsavedSignIns = {
            calls.add("sign-ins" to Thread.currentThread())
            storeUnsavedSignIns()
        },
    )

    @Test
    fun `the settings are written first, on the calling thread, and then the sign-ins on another`() {
        for (stored in listOf(true, false)) {
            leaving { stored }.store()

            assertEquals("settings" to Thread.currentThread(), calls.poll(10, SECONDS))
            val (call, thread) = checkNotNull(calls.poll(10, SECONDS)) { "the sign-ins were not stored" }
            assertEquals("sign-ins", call)
            assertNotEquals(Thread.currentThread(), thread)
        }
    }

    @Test
    fun `a secure store that does not answer holds the main thread up for nothing`() {
        val returned = CountDownLatch(1)
        val answers = LinkedBlockingQueue<Boolean>()

        leaving { returned.await(10, SECONDS).also(answers::add) }.store()
        returned.countDown()

        assertTrue("the caller waited for the store", checkNotNull(answers.poll(20, SECONDS)))
    }
}
