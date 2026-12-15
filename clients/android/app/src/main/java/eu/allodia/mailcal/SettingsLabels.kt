// Settings → Labels (docs/labels.md rules 13 to 20), drawn from the core's `LabelsPage`: the
// account picker, the selected account's state or its labels with exactly the controls each row
// offers, New label, and what the last change came to. Every control is the record's, drawn
// through the control components (docs/waiting.md), and sends a `LabelsIntent`; a control the
// record leaves out is not drawn. Its dialogs are LabelDialogs.kt's.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.LabelRow
import uniffi.mailcal_bindings.LabelsIntent
import uniffi.mailcal_bindings.LabelsKept
import uniffi.mailcal_bindings.LabelsListState
import uniffi.mailcal_bindings.LabelsPage

internal const val LABELS_TAG = "labels"

/** A row's tag, by the label's id, which stays the same across reads. */
internal fun labelRowTag(id: String) = "$LABELS_TAG-row-$id"

/** The dialog the page has open: a name, a colour or a question. */
private sealed interface LabelsDialog {
    data object New : LabelsDialog

    data class Rename(val label: LabelRow) : LabelsDialog

    data class Colour(val label: LabelRow) : LabelsDialog

    data class Delete(val label: LabelRow) : LabelsDialog
}

@Composable
internal fun LabelsCategory(ui: LabelsUi) {
    // Quick work draws nothing disabled on this page (docs/waiting.md rule 8).
    CompositionLocalProvider(LocalHeldLookAfterMs provides ui.heldLookAfterMs) { LabelsPageContent(ui) }
}

@Composable
private fun LabelsPageContent(ui: LabelsUi) {
    val ctx = LocalContext.current
    val opened by rememberUpdatedState(ui.onOpened)
    val closed by rememberUpdatedState(ui.onClosed)
    DisposableEffect(Unit) {
        opened()
        onDispose { closed() }
    }
    var dialog by remember { mutableStateOf<LabelsDialog?>(null) }
    val page = ui.page ?: return
    // A lasting outcome is a line, said by the announcer; a transient one a snackbar, which says
    // itself and takes no room on the page.
    val said = page.outcome?.let { LabelsWords.said(ctx, it) }
    val lasting = said?.takeIf { !it.transient }
    OutcomeAnnouncer(lasting, "$LABELS_TAG-announcer")
    OutcomeSnackbar(said, "$LABELS_TAG-snackbar")
    if (page.state == LabelsListState.NO_ACCOUNTS) {
        SettingsNote(L10n.labels_no_accounts(ctx), "$LABELS_TAG-no-accounts")
        return
    }
    ControlDropdown(
        title = L10n.labels_account(ctx),
        labels = page.accounts.map { LabelsWords.account(ctx, it) },
        selected = page.accounts.indexOfFirst { it.accountId == page.selected },
        control = page.picker,
        tag = "$LABELS_TAG-account",
    ) { index -> page.accounts.getOrNull(index)?.let { ui.onIntent(LabelsIntent.SelectAccount(it.accountId)) } }
    Spacer(modifier = Modifier.height(8.dp))
    lasting?.let { OutcomeText(it, "$LABELS_TAG-outcome") }
    when (page.state) {
        LabelsListState.NO_ACCOUNTS -> Unit
        LabelsListState.LOADING -> Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.padding(vertical = 8.dp).testTag("$LABELS_TAG-loading"),
        ) {
            CircularProgressIndicator(modifier = Modifier.size(18.dp))
            Spacer(modifier = Modifier.width(8.dp))
            Text(L10n.labels_loading(ctx), style = MaterialTheme.typography.bodyMedium)
        }
        LabelsListState.NOT_CONNECTED -> SettingsNote(L10n.labels_not_connected(ctx), "$LABELS_TAG-not-connected")
        LabelsListState.NOT_OFFERED -> SettingsNote(L10n.labels_not_offered(ctx), "$LABELS_TAG-not-offered")
        LabelsListState.FAILED -> SettingsGroupCard(L10n.labels_read_failed(ctx), null) {
            // Reads the store again; held with the page while a read or a change runs.
            ControlButton(
                label = L10n.labels_try_again(ctx),
                control = page.picker,
                tag = "$LABELS_TAG-try-again",
            ) { ui.onIntent(LabelsIntent.Refresh) }
        }
        LabelsListState.LISTED -> LabelsList(page, ui) { dialog = it }
    }
    dialog?.let { LabelsDialogs(it, page, ui) { dialog = null } }
}

@Composable
private fun LabelsDialogs(dialog: LabelsDialog, page: LabelsPage, ui: LabelsUi, onClose: () -> Unit) {
    val ctx = LocalContext.current
    val account = page.selected ?: return onClose()
    when (dialog) {
        LabelsDialog.New -> LabelNameDialog(
            title = L10n.labels_new(ctx),
            confirm = L10n.labels_create(ctx),
            initial = "",
            colours = page.colours,
            initialColour = null,
            check = { name -> ui.nameCheck(account, name, null) },
            onConfirm = { name, colour -> ui.onIntent(LabelsIntent.Create(name, colour)) },
            onClose = onClose,
        )
        is LabelsDialog.Rename -> LabelNameDialog(
            title = L10n.labels_rename(ctx),
            confirm = L10n.labels_rename(ctx),
            initial = dialog.label.look.name,
            colours = emptyList(),
            initialColour = null,
            check = { name -> ui.nameCheck(account, name, dialog.label.look.id) },
            onConfirm = { name, _ -> ui.onIntent(LabelsIntent.Rename(dialog.label.look.id, name)) },
            onClose = onClose,
        )
        is LabelsDialog.Colour -> LabelColourDialog(
            label = dialog.label,
            colours = page.colours,
            onPick = { colour -> ui.onIntent(LabelsIntent.Recolour(dialog.label.look.id, colour)) },
            onClose = onClose,
        )
        is LabelsDialog.Delete -> ConfirmDialog(
            title = L10n.labels_delete_title(ctx, dialog.label.look.name),
            message = LabelsWords.deleteMessage(ctx, page.deleteNote),
            action = L10n.labels_delete_confirm(ctx),
            tag = "$LABELS_TAG-delete",
            destructive = true,
        ) { yes ->
            onClose()
            if (yes) ui.onIntent(LabelsIntent.Delete(dialog.label.look.id))
        }
    }
}

/** The selected account's labels, sorted by the core, with Refresh and New label. */
@Composable
private fun LabelsList(page: LabelsPage, ui: LabelsUi, open: (LabelsDialog) -> Unit) {
    val ctx = LocalContext.current
    if (page.kept == LabelsKept.DEVICE) SettingsNote(L10n.labels_kept_on_device(ctx), "$LABELS_TAG-kept")
    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
        ControlTextButton(
            label = L10n.labels_refresh(ctx),
            control = page.picker,
            tag = "$LABELS_TAG-refresh",
        ) { ui.onIntent(LabelsIntent.Refresh) }
    }
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
            if (page.labels.isEmpty() && page.creating.isEmpty()) SettingsNote(L10n.labels_empty(ctx), "$LABELS_TAG-empty")
            page.labels.forEachIndexed { index, label ->
                key(label.look.id) {
                    if (index > 0) HorizontalDivider()
                    LabelRowView(label, open)
                }
            }
            page.creating.forEachIndexed { index, name ->
                key("creating-$name") {
                    if (page.labels.isNotEmpty() || index > 0) HorizontalDivider()
                    WaitingName(name, "$LABELS_TAG-creating-$index")
                }
            }
        }
    }
    page.add?.let { add ->
        Spacer(modifier = Modifier.height(12.dp))
        ControlButton(
            label = L10n.labels_new(ctx),
            control = add,
            tag = "$LABELS_TAG-new",
        ) { open(LabelsDialog.New) }
    }
}

/** A label asked for and not made yet: its name, and that it waits for the account. */
@Composable
private fun WaitingName(name: String, tag: String) {
    val ctx = LocalContext.current
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp).testTag(tag),
    ) {
        Text(name, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f, fill = false))
        Spacer(modifier = Modifier.width(8.dp))
        CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
        Spacer(modifier = Modifier.width(6.dp))
        Text(
            L10n.labels_waiting(ctx),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** One label: its chip, that it waits where it does, and the controls the record offers. */
@Composable
private fun LabelRowView(label: LabelRow, open: (LabelsDialog) -> Unit) {
    val ctx = LocalContext.current
    val tag = labelRowTag(label.look.id)
    Column(modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp).testTag(tag)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            LabelChip(label.look, "$tag-chip")
            if (label.waiting) {
                Spacer(modifier = Modifier.width(8.dp))
                CircularProgressIndicator(modifier = Modifier.size(16.dp).testTag("$tag-waiting"), strokeWidth = 2.dp)
                Spacer(modifier = Modifier.width(6.dp))
                Text(
                    L10n.labels_waiting(ctx),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        if (listOf(label.rename, label.recolour, label.delete).all { it == null }) return
        Row(verticalAlignment = Alignment.CenterVertically) {
            label.rename?.let {
                ControlTextButton(L10n.labels_rename(ctx), it, "$tag-rename", icon = R.drawable.ic_edit) {
                    open(LabelsDialog.Rename(label))
                }
            }
            label.recolour?.let {
                ControlTextButton(L10n.labels_colour(ctx), it, "$tag-colour") { open(LabelsDialog.Colour(label)) }
            }
            Spacer(modifier = Modifier.weight(1f))
            label.delete?.let {
                ControlIconButton(R.drawable.ic_delete, L10n.labels_delete(ctx), it, "$tag-delete", destructive = true) {
                    open(LabelsDialog.Delete(label))
                }
            }
        }
    }
}
