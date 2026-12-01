// The open message's saveable state (its place on the page, its height, the remote-images choice,
// the opened recipient details) is that message's: kept while another tab is up, and dropped once
// the reader leaves the message, so the next one opens at its top with its images blocked.
//
// Each message keeps it under a key of its own, because `rememberSaveable` restores by its place
// in the composition and ignores its keys: under one key for every message, the state saved for
// one is handed to the next one opened.
package eu.allodia.mailcal

import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.SaveableStateHolder
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue

// The key the open message's state is kept under in the Mail tab's SaveableStateHolder.
internal fun readingStateKey(message: OpenedMessage): String = "${message.account}\n${message.key}"

// Drops the state of the message the reader left: composed whatever the tab shows, so going back
// to the list forgets it too. `open` is the open message's key, null when none is.
//
// A side effect, which runs after every composition that is applied and after a provider leaving it
// has saved its state, so no message shown in between is missed.
@Composable
internal fun ForgetLeftReadingState(holder: SaveableStateHolder, open: String?) {
    var kept by rememberSaveable { mutableStateOf<String?>(null) }
    SideEffect {
        if (kept != open) {
            kept?.let(holder::removeState)
            kept = open
        }
    }
}
