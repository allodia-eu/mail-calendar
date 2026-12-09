// What a delete from a contact's detail asks, and what it finally dispatches (docs/contacts.md §3,
// "A delete asks first, naming the account"). The dialog only draws these decisions.
package eu.allodia.mailcal

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.mailcal_bindings.Intent

@RunWith(RobolectricTestRunner::class)
class ContactDeleteTest {
    private fun ctx(): Context = ApplicationProvider.getApplicationContext()

    private val work = ContactCardChoice(account = "work-id", card = "c-work", label = "eva@work.test")
    private val home = ContactCardChoice(account = "home-id", card = "c-home", label = "eva@home.test")

    @Test
    fun `one card skips the question and goes straight to a confirmation naming its account`() {
        val writes = ContactWriteState()
        writes.beginDelete("eva", listOf(work))
        assertNull("one card is not a question", writes.cardChoice)
        val question = writes.deleteQuestion!!
        assertEquals("Delete this contact from eva@work.test?", question.title(ctx()))
        assertEquals(
            "It is removed from eva@work.test on the server, and from every device that uses it.",
            question.message(ctx()),
        )
    }

    @Test
    fun `several cards ask which account first, then confirm the one picked`() {
        val writes = ContactWriteState()
        writes.beginDelete("eva", listOf(home, work))
        assertNull("nothing is confirmed before the user picks", writes.deleteQuestion)
        val question = writes.cardChoice!!
        assertEquals(ContactCardPurpose.DELETE, question.purpose)
        assertEquals(
            "Which account do you want to delete this contact from?",
            question.prompt(ctx()),
        )
        assertEquals(listOf(home, work), question.cards)

        assertNull("a delete's pick opens no editor", writes.pickCard(work))
        assertNull(writes.cardChoice)
        assertEquals(ContactDeleteQuestion("eva", work), writes.deleteQuestion)
    }

    @Test
    fun `an edit's pick still opens the editor on that card`() {
        val writes = ContactWriteState()
        writes.cardChoice = ContactCardQuestion(ContactCardPurpose.EDIT, listOf(home, work))
        writes.person = "eva"
        assertEquals(home, writes.pickCard(home))
        assertNull(writes.deleteQuestion)
    }

    @Test
    fun `delete dispatches the one card it named, and cancel dispatches nothing`() {
        val writes = ContactWriteState()
        writes.beginDelete("eva", listOf(work))
        assertNull(writes.answerDelete(delete = false))
        assertNull("cancel closes the question", writes.deleteQuestion)

        writes.beginDelete("eva", listOf(work))
        assertEquals(
            Intent.DeleteContact(person = "eva", account = "work-id", card = "c-work"),
            writes.answerDelete(delete = true),
        )
        assertNull(writes.deleteQuestion)
    }

    @Test
    fun `a person nothing here can write raises no question`() {
        val writes = ContactWriteState()
        writes.beginDelete("eva", emptyList())
        assertNull(writes.cardChoice)
        assertNull(writes.deleteQuestion)
    }
}
