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
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment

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

        assertFalse("no retry has failed yet", launch.retryFailed)
        launch.retry()
        launch.retry()
        assertTrue(launch.retrying)
        assertEquals(LaunchFailure.AccountsUnreadable, launch.failure)
        assertEquals("one attempt at a time", 1, background.size)
        work()
        assertFalse(launch.retrying)
        assertTrue(launch.retryFailed)
        assertEquals(LaunchFailure.AccountsUnreadable, launch.failure)

        read = { listOf("config-a", "config-b") }
        launch.retry()
        assertTrue("it stays while another attempt runs", launch.retryFailed)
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
    fun aStoreWithNoMailAccountIsAFirstRunAndOneDamagedAmongOthersIsNot() {
        for ((configs, firstRun) in listOf(
            emptyList<String>() to true,
            listOf(RESERVED) to true,
            listOf("", "config-a") to false,
        )) {
            setup.clear()
            read = { configs }
            launch.start()
            work()
            assertEquals("$configs", listOf(firstRun), setup)
        }
    }

    /** Opened on nothing but what it could not read, the app would be an empty mailbox. */
    @Test
    fun aDamagedMailAccountOffersRetryAndADamagedReservedEntrySetup() {
        var stored = listOf(StoredAccount("a", ""), StoredAccount(RESERVED, RESERVED))
        read = { stored.also(RESERVED_ENTRIES::requireMailAccount).map { it.config } }
        launch.start()
        work()
        assertEquals(LaunchFailure.AccountsUnreadable, launch.failure)
        assertTrue(setup.isEmpty())
        assertTrue(opened.isEmpty())

        stored = listOf(StoredAccount(RESERVED, ""))
        launch.retry()
        work()
        assertNull(launch.failure)
        assertEquals(listOf(true), setup)
        assertEquals(listOf(listOf("")), opened)
    }

    /** Another attempt would open a second core over the same store. */
    @Test
    fun aCoreThatCouldNotBeMadeReadyIsClosed() {
        var closed = 0
        val core = AutoCloseable { closed++ }

        core.readiedBy { }
        assertEquals(0, closed)
        assertThrows(IllegalStateException::class.java) { core.readiedBy { error("no resolver") } }
        assertEquals(1, closed)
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
