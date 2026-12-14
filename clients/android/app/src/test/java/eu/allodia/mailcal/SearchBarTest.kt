// The search chrome: what it tells the core, what it offers the user, and how you get out of it
// (docs/search.md).
//
// The system back gesture used to leave the app with the search still running in the core, so
// returning showed stale results with no search field in sight ("leaving search doesn't restore my
// inbox"); two tests below hold that shut.
package eu.allodia.mailcal

import android.content.Context
import androidx.activity.compose.LocalOnBackPressedDispatcherOwner
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.text.TextRange
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import uniffi.mailcal_bindings.SearchDate
import uniffi.mailcal_bindings.SearchHorizon
import uniffi.mailcal_bindings.SearchScope
import uniffi.mailcal_bindings.SearchScopeMenu

private fun ctx(): Context = RuntimeEnvironment.getApplication()

@RunWith(RobolectricTestRunner::class)
class SearchBarTest {
    @get:Rule val compose = createComposeRule()

    private val core = FakeSearchCore()
    private val queries get() = core.queries

    private fun state() = SearchBarState(core)

    @Test
    fun a_keystroke_does_not_search_on_its_own_but_emptying_the_field_clears_at_once() {
        val state = state()
        state.type("report")
        // Typing alone dispatches nothing, SearchField debounces it. A search costs the core a
        // full-text query per account plus a store read per hit, so one per letter stacked seven
        // of them to type "monitor".
        assertEquals(emptyList<String?>(), queries)
        assertEquals("report", state.query)

        // A field with nothing in it is not a search for "", it is no search, and it takes
        // effect immediately rather than after a pause.
        state.type("")
        assertEquals(listOf<String?>(null), queries)
    }

    @Test
    fun a_burst_of_typing_costs_one_search_once_it_settles() {
        val state = state()
        state.openSearch()
        compose.mainClock.autoAdvance = false
        compose.setContent { SearchField(state = state) }

        // Three letters in quick succession: each cancels the pending dispatch.
        listOf("r", "re", "rep").forEach { text ->
            compose.runOnUiThread { state.type(text) }
            compose.mainClock.advanceTimeBy(50)
        }
        assertEquals(emptyList<String?>(), queries)

        // Typing settles: exactly one search, for what is actually in the field.
        compose.mainClock.advanceTimeBy(400)
        assertEquals(listOf<String?>("rep"), queries)
    }

    @Test
    fun coming_back_to_the_field_does_not_re_run_a_search_the_core_already_applies() {
        val state = state()
        state.openSearch()
        state.type("report")
        state.commitQuery()
        assertEquals(listOf<String?>("report"), queries)

        // The debounce effect is keyed on the query, so it re-arms every time SearchField enters
        // composition, and the state outlives that screen (MainActivity holds it). Returning from
        // a message must not cost a second full-text query per account.
        state.commitQuery()
        assertEquals(listOf<String?>("report"), queries)

        // A query that actually moved is still a search.
        state.type("reports")
        state.commitQuery()
        assertEquals(listOf<String?>("report", "reports"), queries)
    }

    @Test
    fun clearing_and_retyping_the_same_query_searches_again() {
        val state = state()
        state.openSearch()
        state.type("report")
        state.commitQuery()
        state.clearQuery()
        state.type("report")
        state.commitQuery()

        // The core dropped the search when the field emptied, so asking for it again is not a
        // repeat, it is the only way the results come back.
        assertEquals(listOf<String?>("report", null, "report"), queries)
    }

    @Test
    fun the_search_key_runs_the_query_and_the_core_remembers_it() {
        val state = state()
        state.openSearch()
        state.type("from:dennis")
        state.submit()
        // Submitted, not merely typed: only a submitted search becomes a recent one (rule 11).
        assertEquals(listOf("from:dennis"), core.submitted)

        // The debounce that follows has nothing left to do.
        state.commitQuery()
        assertEquals(emptyList<String?>(), queries)

        // A blank field submits nothing.
        state.type("")
        state.submit()
        assertEquals(listOf("from:dennis"), core.submitted)
    }

    @Test
    fun an_open_empty_field_offers_the_recent_searches_and_typing_hides_them() {
        core.recentSearches = listOf("invoice", "from:dennis")
        val state = state()
        assertFalse(state.showsRecent)

        state.openSearch()
        assertTrue(state.showsRecent)
        assertEquals(listOf("invoice", "from:dennis"), state.recent)

        state.type("inv")
        assertFalse(state.showsRecent)

        // Emptied again, the list comes back, read afresh from the core.
        core.recentSearches = listOf("inv", "invoice", "from:dennis")
        state.type("")
        assertTrue(state.showsRecent)
        assertEquals(listOf("inv", "invoice", "from:dennis"), state.recent)
    }

    @Test
    fun a_recent_search_is_picked_or_forgotten() {
        core.recentSearches = listOf("invoice", "from:dennis")
        val state = state()
        state.openSearch()

        state.forget("invoice")
        assertEquals(listOf("invoice"), core.forgotten)
        assertEquals(listOf("from:dennis"), state.recent)

        state.pick("from:dennis")
        assertEquals("from:dennis", state.query)
        assertEquals(listOf("from:dennis"), core.submitted)
        assertFalse(state.showsRecent)
    }

    @Test
    fun the_recent_list_runs_a_tapped_search_and_removes_one_by_its_button() {
        core.recentSearches = listOf("invoice", "from:dennis")
        val state = state()
        state.openSearch()
        compose.setContent { RecentSearchList(state = state) }
        compose.onAllNodesWithTag("recent-search").assertCountEquals(2)

        // The first row's remove button.
        compose.onAllNodesWithContentDescription(L10n.search_recent_forget(ctx()))[0].performClick()
        compose.waitForIdle()
        assertEquals(listOf("invoice"), core.forgotten)
        compose.onAllNodesWithTag("recent-search").assertCountEquals(1)

        compose.onNodeWithText("from:dennis").performClick()
        assertEquals(listOf("from:dennis"), core.submitted)
    }

    @Test
    fun every_scope_pick_goes_to_the_core_and_the_menu_follows_the_snapshot() {
        val state = state()
        state.openSearch()
        // The unified view's menu: no current mailbox to choose.
        val unified = SearchScopeMenu(
            listOf(SearchScope.CURRENT_FOLDER, SearchScope.SUBFOLDERS, SearchScope.ALL_MAILBOXES),
            SearchScope.ALL_MAILBOXES,
        )
        state.showScopes(unified)
        compose.setContent { SearchScopeRow(state = state) }
        compose.onNodeWithText("All mailboxes").performClick()
        compose.onNodeWithText("Subfolders").performClick()
        // The chip shows the core's answer, not the tap.
        assertEquals(listOf(SearchScope.SUBFOLDERS), core.scopes)
        compose.onNodeWithText("All mailboxes").assertExists()

        // The scope already in force is sent too: in the unified view "all mailboxes" can stand
        // for the current one, and the core decides what a repeat means.
        state.selectScope(SearchScope.ALL_MAILBOXES)
        assertEquals(listOf(SearchScope.SUBFOLDERS, SearchScope.ALL_MAILBOXES), core.scopes)
    }

    @Test
    fun the_form_opens_on_the_field_and_its_search_writes_and_runs_the_query() {
        val state = state()
        state.openSearch()
        state.type("planning")
        state.openForm()
        // The core reads the field back into fields.
        assertEquals(listOf("planning"), core.formsAsked)
        assertEquals("planning", state.form?.keywords)

        state.editForm(emptyForm().copy(from = "bob", date = SearchDate.LAST7_DAYS))
        assertEquals("bob", state.form?.from)

        core.written = "from:bob after:2026-12-07"
        state.submitForm()
        assertNull(state.form)
        assertEquals("from:bob after:2026-12-07", state.query)
        assertEquals(listOf("from:bob after:2026-12-07"), core.submitted)
    }

    @Test
    fun a_query_put_in_from_the_form_leaves_the_cursor_at_its_end() {
        val state = state()
        state.openSearch()
        compose.setContent { SearchField(state = state) }
        compose.onNode(hasSetTextAction()).performTextInput("from:bob planning")
        compose.waitForIdle()

        state.openForm()
        core.written = "planning from:bob after:2026-12-07"
        compose.runOnUiThread { state.submitForm() }
        compose.waitForIdle()

        // Left where it was, the cursor would sit inside the new query and the next letter typed
        // would land in the middle of it.
        val selection = compose.onNode(hasSetTextAction()).fetchSemanticsNode()
            .config[SemanticsProperties.TextSelectionRange]
        assertEquals(TextRange("planning from:bob after:2026-12-07".length), selection)
    }

    @Test
    fun an_empty_form_leaves_the_search_rather_than_searching_for_nothing() {
        val state = state()
        state.openSearch()
        state.type("planning")
        state.openForm()
        core.written = ""
        state.submitForm()
        assertEquals("", state.query)
        assertEquals(emptyList<String>(), core.submitted)
        assertEquals(null, queries.last())
    }

    @Test
    fun closing_leaves_search_entirely_and_tells_the_core_to_restore_the_folder_view() {
        val state = state()
        state.openSearch()
        state.type("report")
        state.openForm()

        state.close()
        assertFalse(state.open)
        assertNull(state.form)
        assertEquals("", state.query)
        // The trailing `null` is what makes the core drop the search and re-project the list the
        // user came from.
        assertEquals(null, queries.last())
    }

    @Test
    fun the_system_back_gesture_closes_the_form_then_leaves_search_rather_than_the_app() {
        val state = state()
        state.openSearch()
        state.type("report")
        state.openForm()
        lateinit var back: () -> Unit
        compose.setContent {
            val dispatcher = LocalOnBackPressedDispatcherOwner.current!!.onBackPressedDispatcher
            back = { dispatcher.onBackPressed() }
            SearchField(state = state)
        }
        compose.waitForIdle()

        compose.runOnUiThread { back() }
        compose.waitForIdle()
        assertNull(state.form)
        assertTrue(state.open)

        // Without the handler this back press fell through to the activity: the app went to the
        // background with the core still searching, and coming back showed the stale results.
        compose.runOnUiThread { back() }
        compose.waitForIdle()
        assertFalse(state.open)
        assertEquals(null, queries.last())
    }

    @Test
    fun back_is_left_alone_when_the_search_field_is_closed() {
        val state = state()
        lateinit var dispatcherHasCallback: () -> Boolean
        compose.setContent {
            val dispatcher = LocalOnBackPressedDispatcherOwner.current!!.onBackPressedDispatcher
            dispatcherHasCallback = { dispatcher.hasEnabledCallbacks() }
            SearchField(state = state)
        }
        compose.waitForIdle()

        // Nothing to leave, so back stays the activity's, the mailbox must not swallow it.
        assertFalse(dispatcherHasCallback())
    }

    @Test
    fun the_form_button_opens_the_form() {
        val state = state()
        state.openSearch()
        compose.setContent { SearchField(state = state) }
        compose.onNodeWithContentDescription("Search options").performClick()
        assertEquals("", state.form?.keywords)
    }

    @Test
    fun the_scopes_and_dates_have_names() {
        assertEquals("Current folder", searchScopeLabel(ctx(), SearchScope.CURRENT_FOLDER))
        assertEquals("Current mailbox", searchScopeLabel(ctx(), SearchScope.CURRENT_MAILBOX))
        assertEquals("Any time", searchDateLabel(ctx(), SearchDate.ANY))
        assertEquals("Last 7 days", searchDateLabel(ctx(), SearchDate.LAST7_DAYS))
    }

    @Test
    @Config(qualifiers = "nl")
    fun the_scope_names_are_translated() {
        assertEquals("Alle postvakken", searchScopeLabel(ctx(), SearchScope.ALL_MAILBOXES))
        assertEquals("Afgelopen 7 dagen", searchDateLabel(ctx(), SearchDate.LAST7_DAYS))
    }

    @Test
    fun the_horizon_says_how_far_back_the_results_reach() {
        // The month count comes from the core, so the line and the sync-depth setting can never
        // disagree about what this device holds.
        assertEquals(
            "Searching the last 3 months",
            searchHorizonLabel(ctx(), SearchHorizon.Months(3u)),
        )
        assertEquals("Searching all mail", searchHorizonLabel(ctx(), SearchHorizon.AllTime))
    }

    @Test
    @Config(qualifiers = "nl")
    fun the_horizon_is_translated() {
        assertEquals(
            "Zoeken in de laatste 6 maanden",
            searchHorizonLabel(ctx(), SearchHorizon.Months(6u)),
        )
        assertEquals("Zoeken in alle berichten", searchHorizonLabel(ctx(), SearchHorizon.AllTime))
    }
}
