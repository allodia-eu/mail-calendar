package eu.allodia.mailcal

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.mailcal_bindings.SelectedRow

// The question before deleting for good (docs/command-bar.md, rule 6).
@RunWith(RobolectricTestRunner::class)
class PurgeQuestionTest {
    private val ctx = ApplicationProvider.getApplicationContext<Context>()
    private val message = SelectedRow.Message("acct-1", "m1")
    private val conversation = SelectedRow.Thread("acct-1", "t1")

    @Test
    fun it_names_what_goes_and_what_stays_in_another_folder() {
        val cases = listOf(
            listOf(message) to L10n.delete_permanently_message(ctx),
            listOf(conversation) to L10n.delete_permanently_conversation(ctx),
            listOf(message, message) to L10n.delete_permanently_message_many(ctx, 2),
            listOf(conversation, message) to L10n.delete_permanently_conversations(ctx, 2),
        )
        for ((rows, goes) in cases) {
            assertEquals(goes, purgeMessage(ctx, rows, staysElsewhere = false))
            val stays = if (rows == listOf(message)) {
                L10n.delete_permanently_message_elsewhere(ctx)
            } else {
                "$goes ${L10n.delete_permanently_also_elsewhere(ctx)}"
            }
            assertEquals(stays, purgeMessage(ctx, rows, staysElsewhere = true))
        }
    }
}
