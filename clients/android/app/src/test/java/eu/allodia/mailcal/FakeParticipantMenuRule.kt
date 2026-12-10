// A JVM test cannot load the native core, so the menu on a person in the reading header is
// replaced by one that answers as the core does for an ordinary address (the core's own tests pin
// the rule: crates/mailcal-viewmodel/src/participant.rs).
package eu.allodia.mailcal

import org.junit.rules.TestWatcher
import org.junit.runner.Description
import uniffi.mailcal_bindings.MailtoPrefill
import uniffi.mailcal_bindings.ParticipantAction
import uniffi.mailcal_bindings.PeopleFold

internal object FakeParticipantMenu : ParticipantMenu {
    override fun actions(address: String) =
        if (address.isBlank()) emptyList() else listOf(ParticipantAction.COPY_ADDRESS, ParticipantAction.NEW_MESSAGE)

    override fun newMessage(address: String) = MailtoPrefill(address, "", "", "", "")

    // The core's rule (crates/mailcal-viewmodel/src/reading.rs): ten shown, nothing folded for one.
    override fun fold(count: Int) =
        if (count <= 11) PeopleFold(count.toUInt(), 0u) else PeopleFold(10u, (count - 10).toUInt())
}

class FakeParticipantMenuRule : TestWatcher() {
    override fun starting(description: Description) {
        ParticipantMenus.current = FakeParticipantMenu
    }

    override fun finished(description: Description) {
        ParticipantMenus.current = CoreParticipantMenu
    }
}
