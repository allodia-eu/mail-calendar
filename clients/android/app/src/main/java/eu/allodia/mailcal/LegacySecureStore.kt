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
import java.io.IOException
import java.nio.ByteBuffer
import java.security.GeneralSecurityException
import java.util.Base64
import org.json.JSONArray
import org.json.JSONException

internal class LegacySecureStore(
    context: Context,
    private val masterKey: Sealer = KeystoreSealer(MASTER_KEY_ALIAS),
) : LegacyAccounts {
    private val appContext = context.applicationContext

    private val file = PreferencesFile(appContext, PREFS_FILE)

    override fun exists(): Boolean = file.exists()

    // One entry per account under "account:<id>"; the JSON id array under "account-index" is only
    // their order, so an account it does not name comes after those it does.
    override fun read(): List<StoredAccount> {
        val entries = entries()
        val stored = entries.keys.filter { it.startsWith(ACCOUNT_PREFIX) }.map { it.removePrefix(ACCOUNT_PREFIX) }
        val index = try {
            val array = JSONArray(entries["account-index"].orEmpty())
            (0 until array.length()).map { array.getString(it) }
        } catch (_: JSONException) {
            emptyList()
        }
        return (index.filter { it in stored } + stored.sorted()).distinct()
            .map { StoredAccount(it, entries[ACCOUNT_PREFIX + it].orEmpty()) }
    }

    // The file also holds the Tink keysets the entries were encrypted under, so this takes them too.
    override fun delete() {
        appContext.deleteSharedPreferences(PREFS_FILE)
    }

    // Every entry by its name, a value that is damaged as null. The Keystore is asked only for the
    // two keysets; what follows runs in this process, where [unlessDamaged] tells the data's own
    // failures, which are final, from the rest.
    private fun entries(): Map<String, String?> {
        DeterministicAeadConfig.register()
        AeadConfig.register()
        val sealed = file.texts()
        val names = primitive(sealed[NAMES_KEYSET], DeterministicAead::class.java)
        val values = primitive(sealed[VALUES_KEYSET], Aead::class.java)
        val stored = sealed - NAMES_KEYSET - VALUES_KEYSET
        val entries = stored.entries.mapNotNull { (sealedName, sealedValue) ->
            val name = unlessDamaged {
                names.decryptDeterministically(decode(sealedName), PREFS_FILE.toByteArray()).decodeToString()
            } ?: return@mapNotNull null
            name to unlessDamaged { text(values.decrypt(decode(sealedValue), sealedName.toByteArray())) }
        }.toMap()
        if (stored.isNotEmpty() && entries.isEmpty()) throw IOException("no entry of the legacy store has a readable name")
        if (entries.size < stored.size) {
            logUiWarn("secure store: ${stored.size - entries.size} damaged name(s) in the legacy store, whose entries are lost")
        }
        return entries
    }

    // A keyset is sealed under the Keystore's master key. Tink kept one as it is on a device whose
    // Keystore did not work when the store was made, so that is tried before giving up.
    private fun <P : Any> primitive(stored: String?, kind: Class<P>): P {
        if (stored == null) throw VaultUnreadable("it holds no keyset")
        val keyset = unlessDamaged {
            Hex.decode(stored).also { BinaryKeysetReader.withBytes(it).readEncrypted() }
        } ?: throw VaultUnreadable("its keyset is damaged")
        return try {
            KeysetHandle.read(BinaryKeysetReader.withBytes(keyset), MasterKeyAead()).getPrimitive(kind)
        } catch (e: Exception) {
            unlessDamaged {
                CleartextKeysetHandle.read(BinaryKeysetReader.withBytes(keyset)).getPrimitive(kind)
            } ?: throw e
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
        const val NAMES_KEYSET = "__androidx_security_crypto_encrypted_prefs_key_keyset__"
        const val VALUES_KEYSET = "__androidx_security_crypto_encrypted_prefs_value_keyset__"

        fun decode(text: String): ByteArray = Base64.getDecoder().decode(text)

        // A stored text is its type (0), its length in bytes and the bytes.
        fun text(value: ByteArray): String {
            require(value.size >= 2 * Int.SIZE_BYTES) { "too short for a text" }
            val buffer = ByteBuffer.wrap(value)
            require(buffer.getInt() == 0) { "not a text" }
            val length = buffer.getInt()
            require(length in 0..buffer.remaining()) { "a text of another length" }
            return ByteArray(length).also(buffer::get).decodeToString()
        }
    }
}

/**
 * What [read] gives, or null when the data it reads is damaged. Any other failure, such as running
 * out of memory or a class missing from the build, says nothing about the data and is thrown on.
 */
internal fun <T : Any> unlessDamaged(read: () -> T): T? = try {
    read()
} catch (_: IllegalArgumentException) {
    null
} catch (_: IOException) {
    null
} catch (_: GeneralSecurityException) {
    null
}
