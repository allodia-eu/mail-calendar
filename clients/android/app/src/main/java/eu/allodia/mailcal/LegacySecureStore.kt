// The store accounts were kept in before [AccountVault]: a preferences file written by
// androidx.security-crypto's EncryptedSharedPreferences. It is read once, to move its accounts into
// the vault, and then deleted.
//
// Read through Tink, which that library is built on, and never through the library itself: opening
// a store with it can write. `MasterKeys.getOrCreate` asks `containsAlias`, which answers false when
// the Keystore merely failed, and then generates a new key over the one the accounts are sealed
// under. A keyset it does not find it generates and saves too.
package eu.allodia.mailcal

import android.content.Context
import com.google.crypto.tink.Aead
import com.google.crypto.tink.BinaryKeysetReader
import com.google.crypto.tink.CleartextKeysetHandle
import com.google.crypto.tink.DeterministicAead
import com.google.crypto.tink.KeysetHandle
import com.google.crypto.tink.aead.AeadConfig
import com.google.crypto.tink.daead.DeterministicAeadConfig
import com.google.crypto.tink.subtle.Hex
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import java.util.Base64
import org.json.JSONArray

internal class LegacySecureStore(
    context: Context,
    private val masterKey: Sealer = KeystoreSealer(MASTER_KEY_ALIAS),
) : LegacyAccounts {
    private val appContext = context.applicationContext

    // Checked on disk: opening it through SharedPreferences would cache it in the process, and
    // the cached copy outlives the delete below.
    override fun exists(): Boolean = files().any(File::exists)

    // One entry per account under "account:<id>"; the JSON id array under "account-index" is only
    // their order, so an account it does not name comes after those it does.
    override fun read(): List<StoredAccount> {
        val entries = entries()
        val stored = entries.keys.filter { it.startsWith(ACCOUNT_PREFIX) }.map { it.removePrefix(ACCOUNT_PREFIX) }
        val index = runCatching {
            val array = JSONArray(entries["account-index"].orEmpty())
            (0 until array.length()).map { array.getString(it) }
        }.getOrDefault(emptyList())
        return (index.filter { it in stored } + stored.sorted()).distinct()
            .map { StoredAccount(it, entries[ACCOUNT_PREFIX + it].orEmpty()) }
    }

    // The file also holds the Tink keysets the entries were encrypted under, so this takes them too.
    override fun delete() {
        appContext.deleteSharedPreferences(PREFS_FILE)
    }

    // The file, and the copy the platform keeps of it while it writes and restores from.
    private fun files() = listOf("xml", "xml.bak").map { File(appContext.dataDir, "shared_prefs/$PREFS_FILE.$it") }

    // Every entry by its name, a value that is damaged as null. The Keystore is asked only for the
    // two keysets; what follows runs in this process, where a failure is the data's and is final.
    private fun entries(): Map<String, String?> {
        DeterministicAeadConfig.register()
        AeadConfig.register()
        val sealed = appContext.getSharedPreferences(PREFS_FILE, Context.MODE_PRIVATE).all
        val names = primitive(sealed[NAMES_KEYSET], DeterministicAead::class.java)
        val values = primitive(sealed[VALUES_KEYSET], Aead::class.java)
        return (sealed - NAMES_KEYSET - VALUES_KEYSET).entries.mapNotNull { (sealedName, sealedValue) ->
            val name = runCatching {
                names.decryptDeterministically(decode(sealedName), PREFS_FILE.toByteArray()).decodeToString()
            }.getOrNull() ?: return@mapNotNull null
            val value = runCatching {
                text(values.decrypt(decode(sealedValue as String), sealedName.toByteArray()))
            }.getOrNull()
            name to value
        }.toMap()
    }

    // A keyset is sealed under the Keystore's master key. Tink kept one as it is on a device whose
    // Keystore did not work when the store was made, so that is tried before giving up.
    private fun <P : Any> primitive(stored: Any?, kind: Class<P>): P {
        if (stored !is String) {
            // A file SharedPreferences could not read looks like one with nothing in it.
            if (files().any { it.exists() && KEYSETS in it.readText() }) {
                throw IOException("the legacy store's file could not be read")
            }
            throw VaultUnreadable("it holds no keyset")
        }
        val keyset = runCatching {
            Hex.decode(stored).also { BinaryKeysetReader.withBytes(it).readEncrypted() }
        }.getOrNull() ?: throw VaultUnreadable("its keyset is damaged")
        return try {
            KeysetHandle.read(BinaryKeysetReader.withBytes(keyset), MasterKeyAead()).getPrimitive(kind)
        } catch (e: Exception) {
            runCatching {
                CleartextKeysetHandle.read(BinaryKeysetReader.withBytes(keyset)).getPrimitive(kind)
            }.getOrNull() ?: throw e
        }
    }

    private inner class MasterKeyAead : Aead {
        override fun encrypt(plaintext: ByteArray, associatedData: ByteArray?): ByteArray =
            throw UnsupportedOperationException("the legacy store is only read")

        override fun decrypt(ciphertext: ByteArray, associatedData: ByteArray?): ByteArray =
            masterKey.open(ciphertext, associatedData ?: ByteArray(0))
    }

    private companion object {
        const val PREFS_FILE = "mailcal-secure"
        const val ACCOUNT_PREFIX = "account:"
        const val MASTER_KEY_ALIAS = "_androidx_security_master_key_"
        const val KEYSETS = "__androidx_security_crypto_encrypted_prefs_"
        const val NAMES_KEYSET = "${KEYSETS}key_keyset__"
        const val VALUES_KEYSET = "${KEYSETS}value_keyset__"

        fun decode(text: String): ByteArray = Base64.getDecoder().decode(text)

        // A stored text is its type (0), its length in bytes and the bytes.
        fun text(value: ByteArray): String {
            val buffer = ByteBuffer.wrap(value)
            check(buffer.getInt() == 0) { "not a text" }
            return ByteArray(buffer.getInt()).also(buffer::get).decodeToString()
        }
    }
}
