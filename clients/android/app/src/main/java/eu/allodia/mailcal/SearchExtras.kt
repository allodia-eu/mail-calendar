// Around the search field (docs/search.md): the scope menu under it (rule 4), the recent searches
// it offers while empty (rules 11 and 12), and the search form whose fields become the query
// (rule 13). Which scopes there are, which searches are recent and what a form means are the
// core's; this draws them.
package eu.allodia.mailcal

import android.content.Context
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExposedDropdownMenu
import androidx.compose.material3.ExposedDropdownMenuAnchorType
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.SearchDate
import uniffi.mailcal_bindings.SearchForm
import uniffi.mailcal_bindings.SearchScope
import uniffi.mailcal_bindings.searchDates

/** A scope's name, in the menu and on the chip that opens it. */
internal fun searchScopeLabel(ctx: Context, scope: SearchScope): String = when (scope) {
    SearchScope.CURRENT_FOLDER -> L10n.search_scope_current_folder(ctx)
    SearchScope.SUBFOLDERS -> L10n.search_scope_subfolders(ctx)
    SearchScope.CURRENT_MAILBOX -> L10n.search_scope_current_mailbox(ctx)
    SearchScope.ALL_MAILBOXES -> L10n.search_scope_all_mailboxes(ctx)
}

/** A date preset's name, in the form's Date. */
internal fun searchDateLabel(ctx: Context, date: SearchDate): String = when (date) {
    SearchDate.ANY -> L10n.search_date_any(ctx)
    SearchDate.TODAY -> L10n.search_date_today(ctx)
    SearchDate.LAST7_DAYS -> L10n.search_date_last_7_days(ctx)
    SearchDate.LAST30_DAYS -> L10n.search_date_last_30_days(ctx)
    SearchDate.LAST12_MONTHS -> L10n.search_date_last_12_months(ctx)
}

// The scope menu, a chip under the field naming the scope in force. Offered from the first
// keystroke, so narrowing never means retyping the query.
@Composable
internal fun SearchScopeRow(state: SearchBarState, modifier: Modifier = Modifier) {
    val ctx = LocalContext.current
    val menu = state.scopes
    if (menu.offered.isEmpty()) return
    var expanded by remember { mutableStateOf(false) }
    Box(modifier = modifier.padding(horizontal = 16.dp)) {
        AssistChip(
            onClick = { expanded = true },
            label = { Text(searchScopeLabel(ctx, menu.chosen), maxLines = 1) },
            trailingIcon = {
                Icon(
                    painter = painterResource(R.drawable.ic_arrow_drop_down),
                    contentDescription = null,
                )
            },
            modifier = Modifier.testTag("search-scope"),
        )
        DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            menu.offered.forEach { scope ->
                DropdownMenuItem(
                    text = { Text(searchScopeLabel(ctx, scope)) },
                    leadingIcon = { RadioButton(selected = scope == menu.chosen, onClick = null) },
                    onClick = {
                        expanded = false
                        state.selectScope(scope)
                    },
                )
            }
        }
    }
}

// The recent searches, newest first, shown in place of the list while the field is open and empty.
// A tap runs one; its × removes it from the device.
@Composable
internal fun RecentSearchList(state: SearchBarState, modifier: Modifier = Modifier) {
    val ctx = LocalContext.current
    val keyboard = LocalSoftwareKeyboardController.current
    Column(modifier = modifier.verticalScroll(rememberScrollState())) {
        state.recent.forEach { query ->
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable {
                        keyboard?.hide()
                        state.pick(query)
                    }
                    .padding(start = 16.dp, end = 4.dp)
                    .testTag("recent-search"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_history),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(modifier = Modifier.width(16.dp))
                Text(
                    text = query,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                IconButton(onClick = { state.forget(query) }) {
                    Icon(
                        painter = painterResource(R.drawable.ic_close),
                        contentDescription = L10n.search_recent_forget(ctx),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
    }
}

// The search form, a sheet over the list. It opens on what the field holds (the core reads the
// query back into fields), and its Search writes the fields into the field as a query and runs it.
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SearchFormSheet(state: SearchBarState) {
    val form = state.form ?: return
    val ctx = LocalContext.current
    // Open in full: half-way, the sheet hides its own Search button.
    ModalBottomSheet(
        onDismissRequest = state::dismissForm,
        sheetState = rememberFullSheetState(),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 24.dp, vertical = 8.dp),
        ) {
            val menu = state.scopes
            if (menu.offered.isNotEmpty()) {
                Choice(
                    label = L10n.search_scope_menu(ctx),
                    chosen = menu.chosen,
                    options = menu.offered,
                    name = { searchScopeLabel(ctx, it) },
                    onPick = state::selectScope,
                    tag = "search-form-scope",
                )
            }
            FormField(L10n.search_form_from(ctx), form.from, "search-form-from", people = true) {
                state.editForm(form.copy(from = it))
            }
            FormField(L10n.search_form_to(ctx), form.to, "search-form-to", people = true) {
                state.editForm(form.copy(to = it))
            }
            FormField(L10n.search_form_subject(ctx), form.subject, "search-form-subject") {
                state.editForm(form.copy(subject = it))
            }
            FormField(L10n.search_form_keywords(ctx), form.keywords, "search-form-keywords") {
                state.editForm(form.copy(keywords = it))
            }
            Choice(
                label = L10n.search_form_date(ctx),
                chosen = form.date,
                options = searchDates(),
                name = { searchDateLabel(ctx, it) },
                onPick = { state.editForm(form.copy(date = it)) },
                tag = "search-form-date",
            )
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(L10n.search_form_has_files(ctx), modifier = Modifier.weight(1f))
                Switch(
                    checked = form.hasAttachment,
                    onCheckedChange = { state.editForm(form.copy(hasAttachment = it)) },
                    modifier = Modifier.testTag("search-form-has-files"),
                )
            }
            val keyboard = LocalSoftwareKeyboardController.current
            Button(
                onClick = {
                    keyboard?.hide()
                    state.submitForm()
                },
                modifier = Modifier
                    .align(Alignment.End)
                    .padding(vertical = 8.dp)
                    .testTag("search-form-search"),
            ) { Text(L10n.search_form_search(ctx)) }
            Spacer(modifier = Modifier.height(16.dp))
        }
    }
}

@Composable
private fun FormField(
    label: String,
    value: String,
    tag: String,
    people: Boolean = false,
    onChange: (String) -> Unit,
) {
    val ctx = LocalContext.current
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        label = { Text(label) },
        singleLine = true,
        supportingText = if (people) {
            { Text(L10n.search_form_people_hint(ctx)) }
        } else {
            null
        },
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 4.dp)
            .testTag(tag),
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun <T> Choice(
    label: String,
    chosen: T,
    options: List<T>,
    name: (T) -> String,
    onPick: (T) -> Unit,
    tag: String,
) {
    var expanded by remember { mutableStateOf(false) }
    ExposedDropdownMenuBox(
        expanded = expanded,
        onExpandedChange = { expanded = it },
        modifier = Modifier.padding(vertical = 4.dp),
    ) {
        OutlinedTextField(
            value = name(chosen),
            onValueChange = {},
            readOnly = true,
            label = { Text(label) },
            trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(expanded = expanded) },
            modifier = Modifier
                .menuAnchor(ExposedDropdownMenuAnchorType.PrimaryNotEditable)
                .fillMaxWidth()
                .testTag(tag),
        )
        ExposedDropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            options.forEach { option ->
                DropdownMenuItem(
                    text = { Text(name(option)) },
                    onClick = {
                        expanded = false
                        onPick(option)
                    },
                )
            }
        }
    }
}
