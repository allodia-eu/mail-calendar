// What a mail list costs crossing from the core into Kotlin: whole, as a window of rows, and as the
// changes to the window already held. A measurement, on a branch that ships nothing.
//
//     adb shell am start -S -n <package>/eu.allodia.mailcal.MainActivity --es list_crossing Sync
//
// times that one case on the main thread, in place of the app's screen, so no account is opened. It
// adds one JSON line per call to `list-crossing.jsonl` in the app's external files directory, in the
// fields `scripts/dev/list-crossing.py sum` reads. Counts and durations of a generated mailbox.
package eu.allodia.mailcal

import android.os.Debug
import android.os.Looper
import android.os.Process
import android.util.Log
import android.view.View
import android.view.WindowManager
import androidx.lifecycle.lifecycleScope
import java.io.File
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.mailcal_bindings.CrossingCase
import uniffi.mailcal_bindings.ListChanges
import uniffi.mailcal_bindings.ListCrossing
import uniffi.mailcal_bindings.ListCrossingCase
import uniffi.mailcal_bindings.ListOp
import uniffi.mailcal_bindings.SnapshotRow

private const val TAG = "MailcalCrossing"
private const val EXTRA = "list_crossing"
private const val PACED_ROUNDS = 40
private const val TIGHT_ROUNDS = 200

/** The app gets at most one list signal in this time. */
private const val PACE_MS = 250L

internal object ListCrossingTrace {
    private class Probe(val call: String, val run: () -> Any)

    /** What the app holds between two signals: the last answer stays alive until the next is here. */
    @Volatile private var shown: Any? = null

    /** Whether this launch is a measurement, which it then starts. */
    fun takesOver(activity: MainActivity): Boolean {
        val name = activity.intent.getStringExtra(EXTRA) ?: return false
        MailSyncScheduler.cancel(activity)
        activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        activity.setContentView(View(activity))
        activity.lifecycleScope.launch {
            try {
                val lines = measure(activity.cacheDir, name)
                val output = File(activity.getExternalFilesDir(null), "list-crossing.jsonl")
                output.appendText(lines.joinToString("\n", postfix = "\n"))
                Log.i(TAG, "done: $name, ${lines.size} lines")
            } catch (left: CancellationException) {
                Log.e(TAG, "failed: the screen was closed")
                throw left
            } catch (@Suppress("TooGenericExceptionCaught") failure: Throwable) {
                Log.e(TAG, "failed: $name", failure)
            }
        }
        return true
    }

    private suspend fun measure(cache: File, name: String): List<String> {
        val which = CrossingCase.entries.first { it.name.replace("_", "").equals(name, ignoreCase = true) }
        // Seeding is the one long step, and no part of what is timed.
        val lists = withContext(Dispatchers.IO) {
            val dir = File(cache, "crossing-${System.nanoTime()}").apply { mkdirs() }
            try {
                ListCrossing(dir.path)
            } finally {
                dir.deleteRecursively()
            }
        }
        val ready = lists.prepare(which)
        // Let the launch settle, so the first call does not compete with it.
        delay(3_000)
        val lines = time(ready, name)
        // Last, because it makes the calls the first samples are the first of.
        val made = apply(ready.changes(), ArrayList(ready.held().rows))
        check(made == ready.window().rows) { "the changes made another list" }
        val diffs = List(20) { line(name, "diff", false, it, ready.diffNanos().toLong(), 0, 0) }
        return lines + diffs
    }

    private suspend fun time(ready: ListCrossingCase, name: String): List<String> {
        val before = ready.held().rows
        var rows = ArrayList<SnapshotRow>()
        val probes = mutableListOf(
            Probe("whole") { ready.whole() },
            Probe("window") { ready.window() },
            Probe("changes") { apply(ready.changes(), rows) },
            Probe("pane") { ready.wholeWithoutRows() },
        )
        val lines = ArrayList<String>()
        for (index in 0 until PACED_ROUNDS + TIGHT_ROUNDS) {
            val paced = index < PACED_ROUNDS
            val round = if (paced) index else index - PACED_ROUNDS
            probes.shuffle()
            for (probe in probes) {
                if (paced) delay(PACE_MS)
                check(Looper.getMainLooper().isCurrentThread) { "a call left the main thread" }
                // The list the changes apply to, as it was before them. Its rows are shared.
                rows = ArrayList(before)
                val collections = stat("art.gc.gc-count")
                val allocated = stat("art.gc.bytes-allocated")
                val start = System.nanoTime()
                val answer = probe.run()
                val nanos = System.nanoTime() - start
                val bytes = stat("art.gc.bytes-allocated") - allocated
                val collected = stat("art.gc.gc-count") - collections
                shown = answer
                lines += line(name, probe.call, paced, round, nanos, bytes, collected)
            }
        }
        return lines
    }

    /** One of the runtime's own counters, which count the whole process. */
    private fun stat(name: String): Long = Debug.getRuntimeStat(name)?.toLongOrNull() ?: 0

    private fun line(
        case: String, call: String, paced: Boolean, round: Int, nanos: Long, bytes: Long, collections: Long,
    ): String {
        val us = String.format(Locale.ROOT, "%.1f", nanos / 1000.0)
        return """{"process":${Process.myPid()},"case":"$case","call":"$call","paced":$paced,""" +
            """"round":$round,"us":$us,"bytes":$bytes,"collections":$collections}"""
    }

    private fun apply(changes: ListChanges, rows: ArrayList<SnapshotRow>): List<SnapshotRow> {
        for (op in changes.ops) {
            when (op) {
                is ListOp.Remove -> rows.removeAt(op.at.toInt())
                is ListOp.Insert -> rows.add(op.at.toInt(), op.row)
                is ListOp.Replace -> rows[op.at.toInt()] = op.row
            }
        }
        return rows
    }
}
