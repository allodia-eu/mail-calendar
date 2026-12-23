// What an activity finds in a core that was running before it, and what it leaves behind when the
// next one takes its place (InteractiveCore.kt).
package eu.allodia.mailcal

import android.net.ConnectivityManager
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import uniffi.mailcal_bindings.CalendarWriteStatus
import uniffi.mailcal_bindings.ContactWriteStatus
import uniffi.mailcal_bindings.ControlState
import uniffi.mailcal_bindings.MailcalApp
import uniffi.mailcal_bindings.NoHandle
import uniffi.mailcal_bindings.RequestedRefresh
import uniffi.mailcal_bindings.SendStatus
import uniffi.mailcal_bindings.SyncProgressSnapshot

@RunWith(RobolectricTestRunner::class)
class ActivityMadeAnewTest {
    private val withdrawn = testOpening(composition = "withdrawn")
    private val idle = ControlState(enabled = true, running = false)
    private val downloading = SyncProgressSnapshot(
        active = true,
        fetched = 1uL,
        total = 2uL,
        accounts = emptyList(),
        throttled = emptyList(),
        requestedRefresh = RequestedRefresh(mail = idle, calendar = idle, contacts = idle),
    )

    /** A core that has signalled all of this already, to the activity before. */
    private val running = object : MailcalApp(NoHandle) {
        override fun composeRequest() = withdrawn
        override fun sendStatus() = SendStatus.SENDING
        override fun syncProgress() = downloading
        override fun calendarWriteStatus() = CalendarWriteStatus.NOT_SAVED
        override fun contactWriteStatus() = ContactWriteStatus.UNCONFIRMED
    }

    private fun activity(): MainActivity =
        Robolectric.buildActivity(MainActivity::class.java).get()

    @Test
    fun `an activity made anew shows what the running core holds`() {
        val cores = InteractiveCore<MailcalApp>()
        cores.over("files") { running }
        val activity = activity()

        activity.pullHeld(cores.over("files") { error("a second core was opened") })

        assertEquals(withdrawn, activity.withdrawnMessage)
        assertTrue("the composer is not on its way", activity.composerBusy)
        assertEquals(SendStatus.SENDING, activity.sendStatus)
        assertEquals(downloading, activity.syncProgress)
        assertEquals(CalendarWriteStatus.NOT_SAVED, activity.calendarWriteStatus)
        assertEquals(ContactWriteStatus.UNCONFIRMED, activity.contactWrites.status)
    }

    @Test
    fun `an activity that ends watches the network no longer`() {
        val network = shadowOf(
            ApplicationProvider.getApplicationContext<android.content.Context>()
                .getSystemService(ConnectivityManager::class.java),
        )
        val activity = activity()
        activity.observeNetworkReachability()
        assertEquals(1, network.networkCallbacks.size)

        activity.stopObservingNetwork()

        assertEquals(0, network.networkCallbacks.size)
    }
}
