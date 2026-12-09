// The scheduling assistant on the activity (docs/scheduling-assistant.md): the snapshot and the
// rooms read again on the SCHEDULING signal, and the door the event editor sends its intents
// through. Every intent returns at once, and the reads leave the main thread, one at a time so a
// slow one cannot land after a newer one.
package eu.allodia.mailcal

import java.util.concurrent.Executors
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.MailcalApp
import uniffi.mailcal_bindings.heldLookAfterMs

private val schedulingPulls = Executors.newSingleThreadExecutor { task ->
    Thread(task, "scheduling-pull").apply { isDaemon = true }
}

/** Reads the snapshot and the rooms again, off the main thread, and hands them to the editor. */
internal fun MainActivity.pullScheduling(app: MailcalApp) {
    val session = scheduling.session
    schedulingPulls.execute {
        val snapshot = app.schedulingSnapshot()
        val rooms = app.schedulingRooms()
        mainHandler.post { scheduling.apply(session, snapshot, rooms) }
    }
}

/** The scheduling assistant, sending through [app]. */
internal fun MainActivity.schedulingFor(app: MailcalApp): SchedulingHost {
    scheduling.dispatch = { app.dispatch(Intent.Scheduling(it)) }
    scheduling.heldLookAfterMs = heldLookAfterMs().toLong()
    return scheduling
}
