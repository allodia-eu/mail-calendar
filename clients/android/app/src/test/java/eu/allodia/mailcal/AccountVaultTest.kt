// The account vault's layout and its one-time move out of the legacy store. The Keystore is not
// available on the JVM, so a software AES-GCM key stands in for it: what is pinned here is the
// order, the replacement, the migration's sequencing and what an unreadable vault costs, all of
// which decide whether a user keeps their accounts across this release.
package eu.allodia.mailcal

import android.content.Context
import android.content.SharedPreferences
import java.io.File
import java.io.IOException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.spec.GCMParameterSpec
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment

internal const val RESERVED = "reserved"

/** The core's answers, for a suite that never loads it. */
internal val RESERVED_ENTRIES = ReservedEntries({ it == RESERVED }, { it == RESERVED })

@RunWith(RobolectricTestRunner::class)
class AccountVaultTest {
    private lateinit var prefs: SharedPreferences
    private val sealer = SoftwareSealer()
    private val legacy = FakeLegacy()
    private val discarded = mutableListOf<String>()
    private val migrated = mutableListOf<Int>()
    private var onDisk: () -> Map<String, String> =
        PreferencesFile(RuntimeEnvironment.getApplication(), "account-vault-test")::texts

    @Before
    fun setUp() {
        prefs = RuntimeEnvironment.getApplication()
            .getSharedPreferences("account-vault-test", Context.MODE_PRIVATE)
        prefs.edit().clear().commit()
    }

    private fun vault(sealer: Sealer = this.sealer) = AccountVault(
        prefs,
        sealer,
        legacy,
        { onDisk() },
        onDiscard = { discarded += it },
        onMigrated = { migrated += it },
        reserved = RESERVED_ENTRIES,
    )

    @Test
    fun anEmptyVaultHoldsNoAccounts() {
        assertEquals(emptyList<StoredAccount>(), vault().accounts())
    }

    @Test
    fun accountsKeepTheOrderTheyWereAddedIn() {
        vault().save("b", "config-b")
        vault().save("a", "config-a")
        vault().save("c", "config-c")

        assertEquals(listOf("b", "a", "c"), vault().accounts().map { it.id })
    }

    @Test
    fun savingAStoredAccountReplacesItInPlace() {
        vault().save("a", "old")
        vault().save("b", "config-b")
        vault().save("a", "new")

        assertEquals(
            listOf(StoredAccount("a", "new"), StoredAccount("b", "config-b")),
            vault().accounts(),
        )
    }

    @Test
    fun removingAnAccountLeavesTheOthers() {
        vault().save("a", "config-a")
        vault().save("b", "config-b")
        vault().remove("a")

        assertEquals(listOf(StoredAccount("b", "config-b")), vault().accounts())
    }

    @Test
    fun neitherTheIdsNorTheConfigsAreStoredReadably() {
        vault().save("someone@example.eu", "password = \"hunter2\"")

        val onDisk = prefs.all.toString()
        assertFalse(onDisk, onDisk.contains("someone@example.eu"))
        assertFalse(onDisk, onDisk.contains("hunter2"))
    }

    @Test
    fun theLegacyStoreIsMovedInOnceAndThenDeleted() {
        legacy.accounts = listOf(StoredAccount("a", "config-a"), StoredAccount("b", "config-b"))

        assertEquals(legacy.accounts, vault().accounts())
        assertFalse(legacy.exists())
        assertEquals(listOf(2), migrated)

        // Read from the vault from now on, not from the store the migration emptied.
        assertEquals(listOf("a", "b"), vault().accounts().map { it.id })
        assertEquals(1, legacy.reads)
    }

    @Test
    fun aLegacyStoreThatCanNeverBeReadIsGivenUpOnOnce() {
        legacy.accounts = listOf(StoredAccount("a", "config-a"))
        legacy.failure = VaultUnreadable("its key is missing")

        assertEquals(emptyList<StoredAccount>(), vault().accounts())
        assertFalse(legacy.exists())
        assertEquals(1, discarded.size)
        assertTrue(migrated.isEmpty())

        // The app starts clean and a new account is stored as on a first run.
        vault().save("b", "config-b")
        assertEquals(listOf("b"), vault().accounts().map { it.id })
        assertEquals(1, discarded.size)
    }

    @Test
    fun aLegacyStoreThatMightBeReadLaterIsKeptAndNothingIsWritten() {
        legacy.accounts = listOf(StoredAccount("a", "config-a"))
        legacy.failure = IOException("keystore busy")

        assertThrows(IOException::class.java) { vault().accounts() }
        assertThrows(IOException::class.java) { vault().save("b", "config-b") }
        assertThrows(IOException::class.java) { vault().remove("a") }
        assertTrue(legacy.exists())
        assertTrue(prefs.all.isEmpty())
        assertTrue(discarded.isEmpty())

        legacy.failure = null
        assertEquals(listOf("a"), vault().accounts().map { it.id })
    }

    /** SharedPreferences answers a file it failed to read as an empty one. */
    @Test
    fun aVaultThePreferencesDoNotShowIsReadFromItsFile() {
        vault().save("a", "config-a")
        val file = onDisk
        val written = file()
        prefs.edit().clear().commit()

        onDisk = { throw IOException("no file descriptors left") }
        assertThrows(IOException::class.java) { vault().accounts() }
        assertThrows(IOException::class.java) { vault().save("b", "config-b") }
        assertTrue(prefs.all.isEmpty())

        onDisk = { file() + written }
        vault().save("b", "config-b")
        onDisk = file
        assertEquals(listOf("a", "b"), vault().accounts().map { it.id })
    }

    @Test
    fun aMoveCutOffInItsWriteIsMadeAgain() {
        legacy.accounts = listOf(StoredAccount("a", "config-a"))
        tornFile()

        assertEquals(listOf("a"), vault().accounts().map { it.id })
        assertTrue(discarded.isEmpty())
    }

    // The vault's file as a first write that was cut off leaves it, under a name not loaded yet.
    private fun tornFile() {
        val app = RuntimeEnvironment.getApplication()
        File(app.dataDir, "shared_prefs/torn.xml").apply {
            parentFile!!.mkdirs()
            writeText("""<map><string name="vault">c2Vh""")
        }
        prefs = app.getSharedPreferences("torn", Context.MODE_PRIVATE)
        onDisk = PreferencesFile(app, "torn")::texts
    }

    @Test
    fun aVaultCutOffInItsFirstWriteIsDiscardedOnce() {
        tornFile()

        repeat(2) { assertEquals(emptyList<StoredAccount>(), vault().accounts()) }
        assertEquals(1, discarded.size)
        vault().save("a", "config-a")
        assertEquals(listOf("a"), vault().accounts().map { it.id })
    }

    @Test
    fun aDamagedVaultIsDiscarded() {
        prefs.edit().putString(AccountVault.KEY_VAULT, "not base64!").commit()

        assertEquals(emptyList<StoredAccount>(), vault().accounts())
        assertEquals(1, discarded.size)
    }

    /** What was refused is told to the core as not stored, so it may not come back as if it were. */
    @Test
    fun aSaveThatCouldNotBeWrittenIsNotReadBack() {
        vault().save("a", "config-a")
        val written = onDisk()
        prefs.edit().putString(AccountVault.KEY_VAULT, "only in memory").commit()

        onDisk = { written }
        assertEquals(listOf("a"), vault().accounts().map { it.id })
        assertTrue(discarded.isEmpty())
    }

    /** Its entries may still be whole, and moving them in would let the store be deleted. */
    @Test
    fun aLegacyStoreWithNoMailAccountLeftToReadIsNotMovedIn() {
        val damaged = StoredAccount("a", "")
        for ((accounts, moves) in listOf(
            listOf(damaged) to false,
            listOf(damaged, StoredAccount(RESERVED, RESERVED)) to false,
            listOf(damaged, StoredAccount("b", "config-b")) to true,
            listOf(StoredAccount(RESERVED, "")) to true,
        )) {
            legacy.accounts = accounts
            if (moves) {
                assertEquals(accounts.map { it.config }, vault().configs())
            } else {
                assertThrows("$accounts", IOException::class.java) { vault().configs() }
                assertThrows("$accounts", IOException::class.java) { vault().save("b", "config-b") }
                assertTrue("the legacy store was deleted", legacy.exists())
                assertFalse("the vault was written", AccountVault.KEY_VAULT in onDisk())
            }
            prefs.edit().clear().commit()
        }
    }

    /** Asking again would answer the same, so the app opens on account setup, which replaces it. */
    @Test
    fun aVaultHoldingOnlyADamagedAccountIsReadAndSigningInReplacesIt() {
        vault().save("a", "")
        assertEquals(listOf(""), vault().configs())

        vault().save("a", "config-a")
        assertEquals(listOf(StoredAccount("a", "config-a")), vault().accounts())
    }

    /** Their values are gone for good, so all they would do is raise the notice at every launch. */
    @Test
    fun theLastMailAccountTakesTheDamagedOnesWithIt() {
        legacy.accounts = listOf(
            StoredAccount("a", ""),
            StoredAccount("b", "config-b"),
            StoredAccount("c", "config-c"),
            StoredAccount(RESERVED, RESERVED),
        )
        vault().remove("b")
        assertEquals(listOf("a", "c", RESERVED), vault().accounts().map { it.id })
        vault().remove("c")
        assertEquals(listOf(RESERVED), vault().configs())
    }

    @Test
    fun theLegacyStoreIsNotDeletedUntilTheVaultIsWritten() {
        legacy.accounts = listOf(StoredAccount("a", "config-a"))

        runCatching { vault(FailingSealer).accounts() }

        assertTrue(legacy.exists())
    }

    @Test
    fun aLegacyStoreLeftBesideAWrittenVaultIsDeletedWithoutOverwritingIt() {
        vault().save("new", "config-new")
        legacy.accounts = listOf(StoredAccount("old", "config-old"))

        assertEquals(listOf("new"), vault().accounts().map { it.id })
        assertFalse(legacy.exists())
        assertEquals(0, legacy.reads)
    }

    @Test
    fun aVaultNothingCanOpenIsDiscardedOnce() {
        vault().save("a", "config-a")

        assertEquals(emptyList<StoredAccount>(), vault(UnreadableSealer).accounts())
        assertEquals(1, discarded.size)

        // Gone, so the next launch starts clean rather than failing the same way again.
        assertEquals(emptyList<StoredAccount>(), vault(UnreadableSealer).accounts())
        assertEquals(1, discarded.size)
    }

    @Test
    fun aVaultThatMightOpenLaterIsKept() {
        vault().save("a", "config-a")

        runCatching { vault(FailingSealer).accounts() }

        assertEquals(listOf("a"), vault().accounts().map { it.id })
        assertTrue(discarded.isEmpty())
    }

    private class SoftwareSealer : Sealer {
        private val key = KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()

        override fun seal(plaintext: ByteArray, associatedData: ByteArray): ByteArray {
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, key)
            cipher.updateAAD(associatedData)
            return cipher.iv + cipher.doFinal(plaintext)
        }

        override fun open(sealed: ByteArray, associatedData: ByteArray): ByteArray {
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, sealed, 0, 12))
            cipher.updateAAD(associatedData)
            return cipher.doFinal(sealed, 12, sealed.size - 12)
        }
    }

    private object UnreadableSealer : Sealer {
        override fun seal(plaintext: ByteArray, associatedData: ByteArray) = plaintext

        override fun open(sealed: ByteArray, associatedData: ByteArray): ByteArray =
            throw VaultUnreadable("the vault key is missing")
    }

    private object FailingSealer : Sealer {
        override fun seal(plaintext: ByteArray, associatedData: ByteArray): ByteArray =
            throw IOException("keystore busy")

        override fun open(sealed: ByteArray, associatedData: ByteArray): ByteArray =
            throw IOException("keystore busy")
    }

    private class FakeLegacy : LegacyAccounts {
        var accounts: List<StoredAccount>? = null
        var failure: Exception? = null
        var reads = 0

        override fun exists() = accounts != null

        override fun read(): List<StoredAccount> {
            failure?.let { throw it }
            reads++
            return accounts.orEmpty()
        }

        override fun delete() {
            accounts = null
        }
    }
}
