// DEBUG-only (src/debug, never in a release build): the app killed while it writes a credential to
// an [AccountVault], and what the next launch finds (docs/credential-record.md, "What a host
// provides"). `scripts/dev/vault-kill.sh` drives it.
package eu.allodia.mailcal

import android.app.Instrumentation
import android.content.Context
import android.os.Bundle
import android.os.Process
import java.io.File
import java.io.FileOutputStream
import java.security.KeyStore
import java.util.concurrent.locks.LockSupport

/**
 * `MAILCAL_VAULT_KILL` turns a launch into one round of the check. It says what the last round's
 * kill left, then writes until it kills itself, before the Application starts. The manifest gives it
 * a process name of its own, in which no provider and so no WorkManager starts either.
 *
 * - `replace:<µs>` replaces a stored value over and over; `first:<µs>` saves one where none was.
 * - `measure` times 50 replacements. `end` says what the last kill left and removes the vault.
 */
class VaultKillCheck : Instrumentation() {
    /** The round's mode, then a `<` before each write and a `>` after it. */
    private val trail by lazy { File(targetContext.filesDir, NAME) }
    private var discarded = false

    override fun onCreate(arguments: Bundle) {
        try {
            if (trail.exists()) say(left(trail.readText()))
            trail.delete()
            val request = arguments.getString("MAILCAL_VAULT_KILL").orEmpty().split(":")
            when (request[0]) {
                "measure" -> measure()
                "end" -> remove()
                "replace", "first" -> write(request[0], killedAfter = request[1].toLong())
                else -> say("error unknown request $request")
            }
        } catch (e: Exception) {
            say("error $e")
        }
        Process.killProcess(Process.myPid())
    }

    /** What the app stores accounts in, over a file and a key of the check's own. */
    private fun vault() = AccountVault(
        prefs = targetContext.getSharedPreferences(NAME, Context.MODE_PRIVATE),
        sealer = KeystoreSealer(NAME),
        legacy = object : LegacyAccounts {
            override fun exists() = false
            override fun read() = emptyList<StoredAccount>()
            override fun delete() = Unit
        },
        onDisk = PreferencesFile(targetContext, NAME)::texts,
        onDiscard = { discarded = true },
        onMigrated = {},
    )

    /** 4 KiB that say in every few bytes which write they are of. */
    private fun value(write: Int) = "$write ".repeat(4096).take(4096)

    private fun left(last: String): String {
        val first = last.startsWith("first")
        val marks = last.count { it in "<>" }
        val write = (marks + 1) / 2
        val inside = marks % 2 == 1
        // Asked before the vault is: opening it puts the previous file back.
        val cutOff = File(targetContext.dataDir, "shared_prefs/$NAME.xml.bak").exists()
        val stored = vault().accounts().singleOrNull()?.config
        val found = when {
            stored == value(write) && (!first || marks > 0) -> "new"
            stored == value(write - 1) && !first && inside -> "old"
            stored == null && first && marks < 2 -> "absent"
            else -> "OTHER ${stored?.let { "${it.length} characters from ${it.take(8)}" } ?: "nothing"}"
        }
        return "${if (first) "first" else "replace"} ${if (inside) "inside" else "between"} $found" +
            (if (cutOff) ", cut off in the file write" else "") + if (discarded) ", its file discarded" else ""
    }

    private fun write(mode: String, killedAfter: Long) {
        // Several, because the first writes of a process take longer than the ones `measure` times.
        for (write in -9..0) vault().save(NAME, value(write))
        if (mode == "first") targetContext.deleteSharedPreferences(NAME)
        trail.writeText("$mode ")
        val marks = FileOutputStream(trail, true)
        Thread {
            LockSupport.parkNanos(killedAfter * 1000)
            Process.killProcess(Process.myPid())
        }.start()
        for (write in 1..Int.MAX_VALUE) {
            marks.write('<'.code)
            vault().save(NAME, value(write))
            marks.write('>'.code)
            while (mode == "first") LockSupport.park()
        }
    }

    private fun measure() {
        val times = (0..50).map { write ->
            val start = System.nanoTime()
            vault().save(NAME, value(write))
            (System.nanoTime() - start) / 1000
        }.drop(1).sorted()
        say("a write takes ${times[25]} µs, at most ${times[49]}")
    }

    private fun remove() {
        targetContext.deleteSharedPreferences(NAME)
        KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.deleteEntry(NAME)
    }

    private fun say(line: String) = sendStatus(0, Bundle().apply { putString(NAME, line) })

    private companion object {
        /** The check's file, key and entry. No account is stored under it. */
        const val NAME = "vault-kill"
    }
}
