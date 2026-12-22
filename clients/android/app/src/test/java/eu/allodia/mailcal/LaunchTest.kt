// What a launch does with a secure store that cannot be read, and with a core that does not open
// (docs/boot-sequence.md): Retry, and never the first add-an-account screen, which would read as
// the accounts being gone.
package eu.allodia.mailcal

import android.content.Context
import java.io.IOException
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment

private const val RESERVED = "reserved"

@RunWith(RobolectricTestRunner::class)
class LaunchTest {
    private val context: Context = RuntimeEnvironment.getApplication()

    // Work handed to the background thread, held until [work] runs it.
    private val background = ArrayDeque<() -> Unit>()
    private val setup = mutableListOf<Boolean>()
    private val opened = mutableListOf<List<String>>()
    private var read: () -> List<String> = { listOf("config-a") }
    private var refusal: Exception? = null

    private val launch = Launch(
        background = background::addLast,
        main = { it() },
        read = { read() },
        onRead = { setup += it },
        open = { configs ->
            refusal?.let { throw it }
            opened += configs
        },
        isReserved = { it == RESERVED },
    )

    @Before
    fun installKeystore() = FakeAndroidKeyStore.install()

    @After
    fun removeKeystore() = FakeAndroidKeyStore.remove()

    private fun work() = background.removeFirst()()

    @Test
    fun theStoreIsReadOnTheBackgroundThread() {
        read = { error("read by the caller of start") }
        launch.start()
        read = { listOf("config-a") }
        work()

        assertEquals(listOf(listOf("config-a")), opened)
        assertEquals(listOf(false), setup)
        assertNull(launch.failure)
    }

    @Test
    fun aStoreThatCannotBeReadOffersRetryAndNeverSetup() {
        read = { throw IOException("keystore busy") }
        launch.start()
        work()

        assertEquals(LaunchFailure.AccountsUnreadable, launch.failure)
        assertTrue("setup was decided on", setup.isEmpty())
        assertTrue("a core was opened", opened.isEmpty())
    }

    @Test
    fun aRetryRunsOnceAtATimeAndKeepsSayingWhyUntilItSucceeds() {
        read = { throw IOException("keystore busy") }
        launch.start()
        work()

        launch.retry()
        launch.retry()
        assertTrue(launch.retrying)
        assertEquals(LaunchFailure.AccountsUnreadable, launch.failure)
        assertEquals("one attempt at a time", 1, background.size)
        work()
        assertFalse(launch.retrying)
        assertEquals(LaunchFailure.AccountsUnreadable, launch.failure)

        read = { listOf("config-a", "config-b") }
        launch.retry()
        work()
        assertNull(launch.failure)
        assertFalse(launch.retrying)
        assertEquals(listOf(listOf("config-a", "config-b")), opened)
        assertEquals(listOf(false), setup)
    }

    @Test
    fun aCoreThatDoesNotOpenSaysItsOwnReasonAndCanBeRetried() {
        refusal = IllegalStateException("the disk is full")
        launch.start()
        work()
        assertEquals(LaunchFailure.CoreFailed("the disk is full"), launch.failure)

        refusal = null
        launch.retry()
        work()
        assertNull(launch.failure)
        assertEquals(1, opened.size)
    }

    @Test
    fun aStoreWithNoMailAccountIsAFirstRunAndADamagedAccountIsNot() {
        for ((configs, firstRun) in listOf(
            emptyList<String>() to true,
            listOf(RESERVED) to true,
            listOf("") to false,
        )) {
            setup.clear()
            read = { configs }
            launch.start()
            work()
            assertEquals("$configs", listOf(firstRun), setup)
        }
    }

    /** The real store over a Keystore that fails once: the accounts are there at Retry. */
    @Test
    fun aKeystoreThatFailsAtLaunchShowsTheAccountsAtRetry() {
        SecureStore.save(context, "a", "config-a")
        read = { SecureStore.configs(context) }
        FakeAndroidKeyStore.busy = true
        launch.start()
        work()
        assertEquals(LaunchFailure.AccountsUnreadable, launch.failure)
        assertTrue(setup.isEmpty())

        FakeAndroidKeyStore.busy = false
        launch.retry()
        work()
        assertEquals(listOf(listOf("config-a")), opened)
        assertEquals(listOf(false), setup)
    }

    /** A device restored from a backup has the vault and not its key, which no retry brings back. */
    @Test
    fun aRestoredDeviceOpensOnSetup() {
        SecureStore.save(context, "a", "config-a")
        FakeAndroidKeyStore.keys.clear()
        read = { SecureStore.configs(context) }
        launch.start()
        work()

        assertNull(launch.failure)
        assertEquals(listOf(true), setup)
    }
}
