// The whole secure store over a Keystore that can fail: what a failure costs, for the vault and for
// the store an earlier release kept, which here is written by the library that release used.
// Only a key that is gone, or data that does not match its key, may cost the stored accounts, as on
// a device restored from a backup (docs/boot-sequence.md); any other failure costs nothing.
@file:Suppress("DEPRECATION") // The legacy library, which is what wrote the store being read here.

package eu.allodia.mailcal

import android.content.Context
import android.content.SharedPreferences
import androidx.security.crypto.EncryptedSharedPreferences
import androidx.security.crypto.MasterKeys
import java.io.File
import java.io.IOException
import java.security.GeneralSecurityException
import org.json.JSONArray
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment

private const val LEGACY_FILE = "mailcal-secure"
private const val LEGACY_KEY = "_androidx_security_master_key_"
private const val VAULT_KEY = "mailcal-account-vault"

@RunWith(RobolectricTestRunner::class)
class SecureStoreKeystoreTest {
    private val context: Context = RuntimeEnvironment.getApplication()
    private val legacyFile = File(context.dataDir, "shared_prefs/$LEGACY_FILE.xml")
    private val vaultFile = PreferencesFile(context, "mailcal-accounts")

    @Before
    fun setUp() = FakeAndroidKeyStore.install()

    @After
    fun tearDown() = FakeAndroidKeyStore.remove()

    private fun legacy(): SharedPreferences = EncryptedSharedPreferences.create(
        LEGACY_FILE,
        MasterKeys.getOrCreate(MasterKeys.AES256_GCM_SPEC),
        context,
        EncryptedSharedPreferences.PrefKeyEncryptionScheme.AES256_SIV,
        EncryptedSharedPreferences.PrefValueEncryptionScheme.AES256_GCM,
    )

    private fun storeLegacy(vararg ids: String, index: String = JSONArray(ids).toString()) {
        val edit = legacy().edit().putString("account-index", index)
        ids.forEach { edit.putString("account:$it", "config-$it é") }
        assertTrue(edit.commit())
    }

    @Test
    fun theLegacyStoresAccountsAreMovedIn() {
        storeLegacy("b", "a")

        assertEquals(listOf("config-b é", "config-a é"), SecureStore.configs(context))
        assertFalse(legacyFile.exists())
        assertEquals(listOf("config-b é", "config-a é"), SecureStore.configs(context))
    }

    @Test
    fun aKeystoreThatFailsWhileTheLegacyStoreIsMovedCostsNothing() {
        storeLegacy("a", "b")

        FakeAndroidKeyStore.busy = true
        assertThrows(Exception::class.java) { SecureStore.configs(context) }
        assertThrows(Exception::class.java) { SecureStore.save(context, "c", "config-c") }
        assertThrows(Exception::class.java) { SecureStore.remove(context, "a") }
        assertTrue("the legacy store was deleted", legacyFile.exists())

        FakeAndroidKeyStore.busy = false
        assertEquals(listOf("config-a é", "config-b é"), SecureStore.configs(context))
    }

    /** Opening the store with the library that wrote it replaced its key when the Keystore failed. */
    @Test
    fun aKeystoreThatFailsWhileTheLegacyStoreIsMovedLeavesItsKeyAsItWas() {
        storeLegacy("a")
        val key = FakeAndroidKeyStore.keys.getValue(LEGACY_KEY)

        FakeAndroidKeyStore.busy = true
        runCatching { SecureStore.configs(context) }

        assertSame(key, FakeAndroidKeyStore.keys[LEGACY_KEY])
    }

    /** SharedPreferences keeps in memory what it could not write, and answers from it. */
    @Test
    fun aMoveThatCouldNotBeWrittenIsMadeAgainInTheSameProcess() {
        storeLegacy("a", "b")
        val directory = legacyFile.parentFile!!

        directory.setWritable(false)
        assertThrows(IOException::class.java) { SecureStore.configs(context) }
        directory.setWritable(true)

        assertEquals(listOf("config-a é", "config-b é"), SecureStore.configs(context))
        assertTrue("the vault is only in memory", AccountVault.KEY_VAULT in vaultFile.texts())
        assertFalse(legacyFile.exists())
    }

    @Test
    fun aVaultLeftBesideTheLegacyStoreIsMovedAgainWhenItDoesNotOpen() {
        storeLegacy("a")
        val legacy = legacyFile.readBytes()
        SecureStore.configs(context)
        legacyFile.writeBytes(legacy)
        FakeAndroidKeyStore.keys.remove(VAULT_KEY)

        assertEquals(listOf("config-a é"), SecureStore.configs(context))
        assertFalse(legacyFile.exists())
    }

    // Rewrites what the legacy file holds beside its keysets.
    private fun damageLegacy(entry: (name: String, value: String) -> String) {
        val entries = Regex("""<string name="([^"]+)">([^<]*)</string>""")
        legacyFile.writeText(
            entries.replace(legacyFile.readText()) { match ->
                val (name, value) = match.destructured
                if ("keyset" in name) match.value else entry(name, value)
            },
        )
    }

    @Test
    fun aLegacyStoreOfWhichNothingCanBeReadIsKept() {
        for (damage in listOf<(String, String) -> String>(
            { name, _ -> """<string name="$name">AAAA</string>""" },
            { name, value -> """<string name="AAAA${name.drop(4)}">$value</string>""" },
        )) {
            storeLegacy("a", "b")
            damageLegacy(damage)
            assertThrows(IOException::class.java) { SecureStore.configs(context, RESERVED_ENTRIES) }
            assertTrue("the legacy store was deleted", legacyFile.exists())
            context.deleteSharedPreferences(LEGACY_FILE)
        }
    }

    @Test
    fun aDamagedLegacyAccountIsHandedOnAsUnreadable() {
        storeLegacy("a", "b", "c")
        var entries = 0
        damageLegacy { name, value ->
            // Two of the index and the three accounts, whichever come first.
            """<string name="$name">${if (entries++ < 2) "AAAA" else value}</string>"""
        }
        val configs = SecureStore.configs(context, RESERVED_ENTRIES)
        assertEquals(3, configs.size)
        assertTrue("$configs", "" in configs && configs.any(String::isNotEmpty))
    }

    /** Running out of memory, or a class missing from the build, says nothing about the data. */
    @Test
    fun onlyTheDatasOwnFailuresAreTakenForDamage() {
        for (failure in listOf(IOException(), GeneralSecurityException(), IllegalArgumentException())) {
            assertNull(unlessDamaged { throw failure })
        }
        for (failure in listOf(OutOfMemoryError(), NoClassDefFoundError(), IllegalAccessException())) {
            assertThrows(failure.javaClass) { unlessDamaged { throw failure } }
        }
    }

    @Test
    fun aLegacyStoreWhoseKeyIsGoneIsGivenUpOn() {
        storeLegacy("a")
        FakeAndroidKeyStore.keys.clear()

        assertEquals(emptyList<String>(), SecureStore.configs(context))
        assertFalse(legacyFile.exists())
    }

    @Test
    fun aLegacyStoreThatDoesNotMatchItsKeyIsGivenUpOn() {
        storeLegacy("a")
        FakeAndroidKeyStore.keys.remove(LEGACY_KEY)
        MasterKeys.getOrCreate(MasterKeys.AES256_GCM_SPEC)

        assertEquals(emptyList<String>(), SecureStore.configs(context))
        assertFalse(legacyFile.exists())
    }

    @Test
    fun aDamagedLegacyIndexCostsTheOrderAndNoAccount() {
        storeLegacy("a", "b", index = "not a list")
        assertEquals(setOf("config-a é", "config-b é"), SecureStore.configs(context).toSet())
    }

    @Test
    fun aKeystoreThatFailsOverTheVaultCostsNothing() {
        SecureStore.save(context, "a", "config-a")

        FakeAndroidKeyStore.busy = true
        assertThrows(Exception::class.java) { SecureStore.configs(context) }
        assertThrows(Exception::class.java) { SecureStore.save(context, "b", "config-b") }

        FakeAndroidKeyStore.busy = false
        assertEquals(listOf("config-a"), SecureStore.configs(context))
    }

    @Test
    fun aVaultWhoseKeyIsGoneIsGivenUpOn() {
        SecureStore.save(context, "a", "config-a")
        FakeAndroidKeyStore.keys.remove(VAULT_KEY)
        assertEquals(emptyList<String>(), SecureStore.configs(context))
    }
}
