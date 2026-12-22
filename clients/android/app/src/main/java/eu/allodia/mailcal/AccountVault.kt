// Every stored account's config (endpoints and credentials: an IMAP password, a refresh token) as
// one sealed document: a JSON array of `{id, config}` in the order the accounts were added, so the
// switcher keeps add-order. Sealing is the [Sealer]'s job, which in the app is the Android Keystore
// ([KeystoreSealer]); keeping it behind an interface is what lets the JVM suite, which has no
// Keystore, pin the layout and the migration.
//
// One document rather than one entry per account, so the account ids are sealed along with the
// configs rather than readable as preference keys, and a save or a removal is a single write.
package eu.allodia.mailcal

import android.content.SharedPreferences
import java.io.IOException
import java.util.Base64
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

internal data class StoredAccount(val id: String, val config: String)

internal interface Sealer {
    fun seal(plaintext: ByteArray, associatedData: ByteArray): ByteArray

    /** Throws [VaultUnreadable] when [sealed] can never be opened again, anything else when it might. */
    fun open(sealed: ByteArray, associatedData: ByteArray): ByteArray
}

/**
 * A store that cannot be opened on this device, now or later: its key is gone, as it is on a device
 * restored from a backup (the Keystore is never backed up), or does not match the data. It is the
 * one failure that discards what is stored (docs/boot-sequence.md). Every other one may pass, so it
 * is thrown to the caller with everything left as it was.
 */
internal class VaultUnreadable(reason: String) : Exception(reason)

/** The store this app kept accounts in before the vault, read once and then deleted. */
internal interface LegacyAccounts {
    fun exists(): Boolean

    /**
     * Every account it holds, one that is damaged with an empty config. Throws [VaultUnreadable]
     * when it can never be read again, anything else when it might.
     */
    fun read(): List<StoredAccount>

    fun delete()
}

internal class AccountVault(
    private val prefs: SharedPreferences,
    private val sealer: Sealer,
    private val legacy: LegacyAccounts,
    /** What the file under [prefs] holds, for when [prefs] could not read it. */
    private val onDisk: () -> Map<String, String>,
    private val onDiscard: (reason: String) -> Unit,
    private val onMigrated: (accounts: Int) -> Unit,
) {
    /** Every stored account. Throws when it cannot tell what is stored, which is not "nothing". */
    fun accounts(): List<StoredAccount> {
        migrate()
        val plaintext = try {
            val stored = stored() ?: return emptyList()
            val sealed = try {
                Base64.getDecoder().decode(stored)
            } catch (_: IllegalArgumentException) {
                throw VaultUnreadable("it is damaged")
            }
            sealer.open(sealed, ASSOCIATED_DATA)
        } catch (e: VaultUnreadable) {
            // Nothing can open it again, so keeping it only means failing the same way at every
            // launch. The user adds their accounts again.
            onDiscard("the vault can never be opened again: ${e.message}")
            commit(prefs.edit().remove(KEY_VAULT))
            return emptyList()
        }
        return try {
            val array = JSONArray(plaintext.toString(Charsets.UTF_8))
            (0 until array.length()).map { i ->
                val entry = array.getJSONObject(i)
                StoredAccount(entry.getString("id"), entry.getString("config"))
            }
        } catch (_: JSONException) {
            // Without the cause, whose message quotes the accounts and would reach the log.
            throw IOException("the account vault does not hold a list of accounts")
        }
    }

    /** Stores [config] under [id], replacing it in place when the account is already stored. */
    fun save(id: String, config: String) {
        val current = accounts()
        val replaced = current.map { if (it.id == id) StoredAccount(id, config) else it }
        write(if (current.any { it.id == id }) replaced else current + StoredAccount(id, config))
    }

    fun remove(id: String) {
        write(accounts().filterNot { it.id == id })
    }

    // The vault as stored, or null when there is none. SharedPreferences answers a file it could
    // not read as an empty one, and the next write would then replace every account in it.
    private fun stored(): String? = prefs.getString(KEY_VAULT, null) ?: onDisk()[KEY_VAULT]

    // Moves the legacy store's accounts in when the vault has none yet, then deletes it. One that
    // can never be read again is given up on, as such a vault is. One that could not be read this
    // time is left alone, and so is the vault: nothing is written from a read that failed.
    private fun migrate() {
        if (!legacy.exists()) return
        val vaulted = try {
            stored() != null
        } catch (_: VaultUnreadable) {
            // Cut off in its first write, which is this move: the legacy store is still whole.
            false
        }
        if (!vaulted) {
            val accounts = try {
                legacy.read()
            } catch (e: VaultUnreadable) {
                onDiscard("the legacy store can never be read again: ${e.message}")
                null
            }
            if (accounts != null) {
                write(accounts)
                onMigrated(accounts.size)
            }
        }
        legacy.delete()
    }

    private fun write(accounts: List<StoredAccount>) {
        val array = JSONArray()
        accounts.forEach { array.put(JSONObject().put("id", it.id).put("config", it.config)) }
        val sealed = sealer.seal(array.toString().toByteArray(Charsets.UTF_8), ASSOCIATED_DATA)
        commit(prefs.edit().putString(KEY_VAULT, Base64.getEncoder().encodeToString(sealed)))
    }

    // `commit`, not `apply`: the caller reports this write to the core as done, and a migration
    // deletes the legacy store only once the vault is on disk.
    private fun commit(editor: SharedPreferences.Editor) {
        if (!editor.commit()) throw IOException("the account vault could not be written")
    }

    internal companion object {
        const val KEY_VAULT = "vault"

        // Binds the ciphertext to what it is, so a sealed value cannot be passed off as another.
        private val ASSOCIATED_DATA = "mailcal-account-vault/1".toByteArray(Charsets.UTF_8)
    }
}
