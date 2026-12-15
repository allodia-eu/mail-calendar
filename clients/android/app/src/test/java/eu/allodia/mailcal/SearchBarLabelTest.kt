// A label press and the search field (docs/labels.md rule 29, docs/search.md rule 5): the field
// opens on the core's own query once the snapshot after the press says a search is in force, and
// never runs it a second time; leaving goes the way any search leaves.
package eu.allodia.mailcal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SearchBarLabelTest {
    private val core = FakeSearchCore()
    private val state = SearchBarState(core)

    @Test
    fun a_press_then_a_snapshot_with_a_search_in_force_opens_the_field_on_the_cores_query() {
        state.expectLabelSearch()
        // The snapshot read straight after the dispatch has no search yet.
        state.followCore(null)
        assertFalse(state.open)
        state.followCore("label:kw:work")
        assertTrue(state.open)
        assertEquals("label:kw:work", state.query)
        // Already dispatched: the debounce does not run it again.
        state.commitQuery()
        assertEquals(emptyList<String?>(), core.queries)
    }

    @Test
    fun a_search_in_force_without_a_press_opens_nothing() {
        state.followCore("from:ada")
        assertFalse(state.open)
    }

    @Test
    fun back_leaves_the_search_and_a_later_snapshot_does_not_reopen_it() {
        state.expectLabelSearch()
        state.followCore("label:kw:work")
        state.close()
        assertFalse(state.open)
        assertEquals("", state.query)
        assertEquals(listOf<String?>(null), core.queries)
        state.followCore("label:kw:work")
        assertFalse(state.open)
    }

    @Test
    fun typing_before_the_answer_arrives_cancels_the_wait() {
        state.expectLabelSearch()
        state.type("x")
        state.followCore("label:kw:work")
        assertFalse(state.open)
    }
}
