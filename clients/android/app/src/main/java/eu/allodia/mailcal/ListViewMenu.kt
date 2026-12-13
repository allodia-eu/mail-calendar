// The mail list's filter and sort menu, and the chip of a filter in force (docs/list-view.md).
//
// Nothing is decided here. Each item of the core's menu carries what choosing it asks for, so a
// pick sends exactly that, and the next snapshot redraws the ticks.
package eu.allodia.mailcal

import android.content.Context
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.InputChip
import androidx.compose.material3.InputChipDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.ListDirectionLabel
import uniffi.mailcal_bindings.ListFilter
import uniffi.mailcal_bindings.ListSortKey
import uniffi.mailcal_bindings.ListViewMenu

/**
 * The menu's button and the menu, read top to bottom: the filters, the sort keys, then the chosen
 * key's two directions. Tinted while a filter is in force.
 */
@Composable
internal fun ListViewMenuButton(menu: ListViewMenu, filtered: Boolean, onPick: (Intent) -> Unit) {
    val ctx = LocalContext.current
    var open by remember { mutableStateOf(false) }
    val pick = { intent: Intent ->
        open = false
        onPick(intent)
    }
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.testTag("list-view-menu")) {
            Icon(
                painter = painterResource(R.drawable.ic_filter_list),
                contentDescription = L10n.list_view_menu(ctx),
                tint = if (filtered) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            Heading(L10n.list_view_filter_by(ctx))
            menu.filters.forEach { item ->
                Choice(ListViewWords.filter(ctx, item.filter), item.checked, ListViewWords.glyph(item.filter)) {
                    pick(Intent.SetListFilter(item.choose))
                }
            }
            HorizontalDivider()
            Heading(L10n.list_view_sort_by(ctx))
            menu.sortKeys.forEach { item ->
                Choice(ListViewWords.key(ctx, item.key), item.checked) { pick(Intent.SetListSort(item.choose)) }
            }
            HorizontalDivider()
            menu.directions.forEach { item ->
                Choice(ListViewWords.direction(ctx, item.label), item.checked) { pick(Intent.SetListSort(item.choose)) }
            }
        }
    }
}

@Composable
private fun Heading(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.labelMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
    )
}

/** One item: its glyph when it has one, and a tick while the core marks it checked. */
@Composable
private fun Choice(text: String, checked: Boolean, glyph: Int? = null, onClick: () -> Unit) {
    DropdownMenuItem(
        text = { Text(text) },
        onClick = onClick,
        leadingIcon = glyph?.let { { Icon(painterResource(it), contentDescription = null) } },
        trailingIcon = if (checked) {
            { Icon(painterResource(R.drawable.ic_check), contentDescription = null) }
        } else {
            null
        },
        modifier = Modifier.semantics { selected = checked },
    )
}

/** The filter in force: its glyph, its name and a ×. One press shows all the mail again. */
@Composable
internal fun ListFilterChip(filter: ListFilter, onClear: () -> Unit, modifier: Modifier = Modifier) {
    val ctx = LocalContext.current
    val name = ListViewWords.filter(ctx, filter)
    InputChip(
        selected = true,
        onClick = onClear,
        label = { Text(name) },
        leadingIcon = {
            Icon(
                painterResource(ListViewWords.glyph(filter)),
                contentDescription = null,
                modifier = Modifier.size(InputChipDefaults.IconSize),
            )
        },
        trailingIcon = {
            Icon(
                painterResource(R.drawable.ic_close),
                contentDescription = null,
                modifier = Modifier.size(InputChipDefaults.IconSize),
            )
        },
        modifier = modifier
            .testTag("list-filter-chip")
            .semantics {
                contentDescription = name
                onClick(label = L10n.list_filter_clear(ctx)) {
                    onClear()
                    true
                }
            },
    )
}

/** The chip's own strip under the bar: the bar has no room beside the button for a finger's chip. */
@Composable
internal fun ListFilterChipStrip(filter: ListFilter, onClear: () -> Unit) {
    Row(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp)) {
        ListFilterChip(filter = filter, onClear = onClear)
    }
}

/** The words and glyphs of the list's filters, keys and directions. */
internal object ListViewWords {
    fun filter(ctx: Context, filter: ListFilter): String = when (filter) {
        ListFilter.UNREAD -> L10n.list_filter_unread(ctx)
        ListFilter.FLAGGED -> L10n.list_filter_flagged(ctx)
        ListFilter.TO_ME -> L10n.list_filter_to_me(ctx)
        ListFilter.HAS_FILES -> L10n.list_filter_has_files(ctx)
    }

    /** The glyph the list's own rows and actions use for the same thing (docs/icons.md). */
    fun glyph(filter: ListFilter): Int = when (filter) {
        ListFilter.UNREAD -> R.drawable.ic_mail
        ListFilter.FLAGGED -> R.drawable.ic_star
        ListFilter.TO_ME -> R.drawable.ic_account_circle
        ListFilter.HAS_FILES -> R.drawable.ic_attachment
    }

    fun key(ctx: Context, key: ListSortKey): String = when (key) {
        ListSortKey.DATE -> L10n.list_sort_date(ctx)
        ListSortKey.FROM -> L10n.list_sort_from(ctx)
        ListSortKey.SUBJECT -> L10n.list_sort_subject(ctx)
        ListSortKey.SIZE -> L10n.list_sort_size(ctx)
        ListSortKey.IMPORTANCE -> L10n.list_sort_importance(ctx)
        ListSortKey.FLAG -> L10n.list_sort_flag(ctx)
    }

    fun direction(ctx: Context, label: ListDirectionLabel): String = when (label) {
        ListDirectionLabel.OLDEST_ON_TOP -> L10n.list_order_oldest_on_top(ctx)
        ListDirectionLabel.NEWEST_ON_TOP -> L10n.list_order_newest_on_top(ctx)
        ListDirectionLabel.A_ON_TOP -> L10n.list_order_a_on_top(ctx)
        ListDirectionLabel.Z_ON_TOP -> L10n.list_order_z_on_top(ctx)
        ListDirectionLabel.SMALLEST_ON_TOP -> L10n.list_order_smallest_on_top(ctx)
        ListDirectionLabel.LARGEST_ON_TOP -> L10n.list_order_largest_on_top(ctx)
        ListDirectionLabel.LOW_ON_TOP -> L10n.list_order_low_on_top(ctx)
        ListDirectionLabel.HIGH_ON_TOP -> L10n.list_order_high_on_top(ctx)
        ListDirectionLabel.UNFLAGGED_ON_TOP -> L10n.list_order_unflagged_on_top(ctx)
        ListDirectionLabel.FLAGGED_ON_TOP -> L10n.list_order_flagged_on_top(ctx)
    }
}
