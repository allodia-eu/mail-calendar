// A SearchCore that records what the search chrome asked of the core, and answers its reads with
// what a test set.
package eu.allodia.mailcal

import uniffi.mailcal_bindings.SearchDate
import uniffi.mailcal_bindings.SearchForm
import uniffi.mailcal_bindings.SearchScope

internal class FakeSearchCore : SearchCore {
    /** Every `search` call: a query typed, or null for leaving search. */
    val queries = mutableListOf<String?>()
    val submitted = mutableListOf<String>()
    val forgotten = mutableListOf<String>()
    val scopes = mutableListOf<SearchScope>()
    var recentSearches = listOf<String>()

    /** What `queryOf` answers for any form. */
    var written = ""
    val formsAsked = mutableListOf<String>()

    override fun search(query: String?) {
        queries += query
    }

    override fun submit(query: String) {
        submitted += query
    }

    override fun forget(query: String) {
        forgotten += query
        recentSearches = recentSearches - query
    }

    override fun setScope(scope: SearchScope) {
        scopes += scope
    }

    override fun recent(): List<String> = recentSearches

    override fun formOf(query: String): SearchForm {
        formsAsked += query
        return emptyForm().copy(keywords = query)
    }

    override fun queryOf(form: SearchForm): String = written
}

internal fun emptyForm() = SearchForm("", "", "", "", SearchDate.ANY, false)
