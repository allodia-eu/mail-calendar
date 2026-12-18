// The mailbox search chrome: the expanding search field and the state tying it to the core. The
// scope menu, the recent searches and the search form are in SearchExtras.kt. Split out of
// MailboxScreen.kt so the behaviour can be tested without composing the whole screen (AGENTS.md:
// put the logic in a plain class, not a knot of remembers).
//
// The core owns the search: the query, the scope and its menu, which searches are recent, and what
// a form's fields mean as a query (docs/search.md). This owns only how they are offered.
package eu.allodia.mailcal

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import uniffi.mailcal_bindings.SearchForm
import uniffi.mailcal_bindings.SearchHorizon
import uniffi.mailcal_bindings.SearchScope
import uniffi.mailcal_bindings.SearchScopeMenu

// How long typing has to pause before the query is dispatched. A search is not free, the core
// runs a full-text query per account, resolves every hit from the store, and re-projects the list,
// which on a real multi-account device is roughly a second. Dispatching per keystroke stacked
// seven of those to type "monitor", each fighting the others for the same store. One per pause
// costs the user 250 ms and the device one search.
private const val SEARCH_DEBOUNCE_MS = 250L

/** What the search chrome asks of the core. The activity answers it through the app. */
internal interface SearchCore {
    /** Run [query] as typed, or leave search when it is null. */
    fun search(query: String?)

    /** Run [query] now and remember it (docs/search.md, rule 11). */
    fun submit(query: String)

    fun forget(query: String)

    fun setScope(scope: SearchScope)

    /** The recent searches, newest first. A read of what the core holds in memory. */
    fun recent(): List<String>

    /** What the search form's fields hold for [query]. */
    fun formOf(query: String): SearchForm

    /** The query a filled-in form stands for. */
    fun queryOf(form: SearchForm): String
}

// The search chrome's state: whether the field is showing, what is typed, the recent searches it
// offers while empty, and the form while it is open.
internal class SearchBarState(private val core: SearchCore) {
    var open by mutableStateOf(false)
        private set
    var query by mutableStateOf("")
        private set
    var recent by mutableStateOf(emptyList<String>())
        private set

    /** The search form's fields while the form is open, null otherwise. */
    var form by mutableStateOf<SearchForm?>(null)
        private set

    /** The scopes to offer and the one in force, as the last snapshot said. */
    var scopes by mutableStateOf(SearchScopeMenu(emptyList(), SearchScope.CURRENT_MAILBOX))
        private set

    /** A new snapshot: its scope menu. */
    fun showScopes(menu: SearchScopeMenu) {
        scopes = menu
    }

    // What the core was last asked for. The debounce effect in [SearchField] is keyed on the
    // query, so it re-arms every time the field enters composition, and this state outlives the
    // mailbox screen (MainActivity holds it): without this, coming back from a message would
    // re-run a search the core is already applying.
    private var dispatched: String? = null

    // A press on a label asked the core to search and the answer has not come yet: the next
    // snapshot that says a search is in force opens the field on it.
    private var awaitingLabelSearch = false

    /** A label was pressed: the field follows the core's search once it is in force. */
    fun expectLabelSearch() {
        awaitingLabelSearch = true
    }

    /**
     * A new snapshot's search in force (`MailcalApp.searchInForce`). After a label press it opens the
     * field showing the core's own query, marked as dispatched so the debounce does not run it again.
     * Leaving search leaves through [close], as for any search.
     */
    fun followCore(inForce: String?) {
        if (!awaitingLabelSearch || inForce == null) return
        awaitingLabelSearch = false
        open = true
        recent = core.recent()
        query = inForce
        dispatched = inForce
    }

    /** The recent searches show while the field is open and empty, and there are some. */
    val showsRecent: Boolean get() = open && query.isEmpty() && recent.isNotEmpty()

    /** The magnifier was tapped: reveal the field, offering the recent searches. */
    fun openSearch() {
        open = true
        recent = core.recent()
    }

    /** A keystroke. A blank field is not a search, so it clears rather than querying for "".
     *  A non-blank one is *not* dispatched here, [SearchField] debounces it (see
     *  [commitQuery]), so a burst of typing costs one search rather than one per letter. */
    fun type(text: String) {
        awaitingLabelSearch = false
        query = text
        if (text.isBlank()) clearQuery()
    }

    /** Dispatch what is currently typed, called once typing has settled. */
    fun commitQuery() {
        if (query.isBlank() || query == dispatched) return
        dispatched = query
        core.search(query)
    }

    /** The keyboard's search key: run what is typed now, and have the core remember it. */
    fun submit() {
        if (query.isBlank()) return
        run(query)
    }

    /** A recent search picked: it goes into the field and runs. */
    fun pick(recentQuery: String) {
        query = recentQuery
        run(recentQuery)
    }

    /** A recent search's remove button. */
    fun forget(recentQuery: String) {
        recent = recent - recentQuery
        core.forget(recentQuery)
    }

    /** The field's clear (×) button: empty the query but stay in search, ready for the next one.
     *  The core resets the scope with it, and the recent searches come back. */
    fun clearQuery() {
        awaitingLabelSearch = false
        query = ""
        dispatched = null
        core.search(null)
        recent = core.recent()
    }

    /** Leave search entirely, the back arrow and the system back gesture alike. */
    fun close() {
        open = false
        form = null
        clearQuery()
    }

    /** A scope picked in the menu or the form. */
    fun selectScope(scope: SearchScope) {
        core.setScope(scope)
    }

    /** The form button: the form opens on what the field holds. */
    fun openForm() {
        form = core.formOf(query)
    }

    fun editForm(edited: SearchForm) {
        if (form != null) form = edited
    }

    fun dismissForm() {
        form = null
    }

    /** The form's Search: its query goes into the field and runs. */
    fun submitForm() {
        val filled = form ?: return
        form = null
        val written = core.queryOf(filled)
        query = written
        if (written.isBlank()) clearQuery() else run(written)
    }

    private fun run(text: String) {
        dispatched = text
        core.submit(text)
    }
}

// The expanded search field: a back arrow out of search, the input, a clear button and the form
// button. Sits in the top bar in place of the account switcher while `state.open`.
//
// The back arrow is not the only way out: `BackHandler` claims the system back gesture too. Without
// it, back backgrounded the app while the core kept searching, so returning showed stale results
// with no search field in sight, the "leaving search doesn't restore my inbox" report.
@Composable
internal fun SearchField(state: SearchBarState, modifier: Modifier = Modifier) {
    val ctx = LocalContext.current
    val keyboard = LocalSoftwareKeyboardController.current
    // Focus the field the moment search opens, so the keyboard comes up without a second tap.
    val focusRequester = remember { FocusRequester() }
    LaunchedEffect(state.open) {
        if (state.open) focusRequester.requestFocus()
    }
    // Debounced dispatch: each keystroke re-keys this effect, cancelling the pending one, so the
    // core is asked once, when the typing stops. Clearing and closing stay immediate (they are
    // not queries, and a user who leaves search should not watch it think first).
    LaunchedEffect(state.query) {
        if (state.query.isBlank()) return@LaunchedEffect
        delay(SEARCH_DEBOUNCE_MS)
        state.commitQuery()
    }
    // The field keeps its own cursor. A query put in from elsewhere (a recent search, the form)
    // replaces the text with the cursor at its end; a plain string would leave the cursor where it
    // was, inside the new query.
    var field by remember { mutableStateOf(TextFieldValue(state.query, TextRange(state.query.length))) }
    if (field.text != state.query) field = TextFieldValue(state.query, TextRange(state.query.length))
    BackHandler(enabled = state.open) {
        if (state.form != null) state.dismissForm() else state.close()
    }
    Row(modifier = modifier, verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = state::close) {
            Icon(
                painter = painterResource(R.drawable.ic_arrow_back),
                contentDescription = L10n.action_close(ctx),
            )
        }
        OutlinedTextField(
            value = field,
            onValueChange = {
                field = it
                state.type(it.text)
            },
            modifier = Modifier
                .weight(1f)
                .focusRequester(focusRequester),
            singleLine = true,
            placeholder = { Text(L10n.search_placeholder(ctx)) },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            // A search run puts the keyboard away, as the platform's own search fields do.
            keyboardActions = KeyboardActions(
                onSearch = {
                    keyboard?.hide()
                    state.submit()
                },
            ),
            trailingIcon = {
                if (state.query.isNotBlank()) {
                    IconButton(onClick = state::clearQuery) {
                        Icon(
                            painter = painterResource(R.drawable.ic_close),
                            contentDescription = L10n.search_clear(ctx),
                        )
                    }
                }
            },
        )
        IconButton(onClick = state::openForm) {
            Icon(
                painter = painterResource(R.drawable.ic_filter_list),
                contentDescription = L10n.search_options(ctx),
            )
        }
    }
}

// How far back the results reach, the sync depth of the accounts the scope searched. Search
// reads what is on the device and nothing else, so an empty result means "not in the last three
// months" far more often than "no such message"; saying which is the whole point of the line.
internal fun searchHorizonLabel(ctx: Context, horizon: SearchHorizon): String = when (horizon) {
    is SearchHorizon.AllTime -> L10n.search_horizon_all(ctx)
    is SearchHorizon.Months -> L10n.search_horizon_months(ctx, horizon.months.toInt())
}

// The horizon line under the scope menu, with a route to the setting that changes it. A
// statement the user cannot act on is half the value, so the whole row is tappable and lands in
// Settings, where the depth lives.
@Composable
internal fun SearchHorizonNotice(
    horizon: SearchHorizon?,
    onOpenSettings: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val ctx = LocalContext.current
    if (horizon == null) return
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clickable(onClick = onOpenSettings)
            .padding(horizontal = 16.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = searchHorizonLabel(ctx, horizon),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.weight(1f),
        )
        Text(
            text = L10n.search_horizon_change(ctx),
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.primary,
        )
    }
}
