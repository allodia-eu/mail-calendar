// The rule editor (docs/mail-rules.md rules 12 to 21), drawn from the core's `RuleEditor` while it
// holds one open, as a full screen of its own: the rule in a sentence, then its fields
// (RuleEditorContent.kt). Save and Cancel are the record's controls; a save that would delete mail
// for good asks first, as the record's `saveAsks` says. Nothing about the rule is kept here.
//
// A full-screen Dialog, as the signature editor is: a rule's rows do not fit a phone-sized alert.
// The system back button reaches onDismissRequest, so back cancels exactly as the close button does.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import uniffi.mailcal_bindings.RuleEditor
import uniffi.mailcal_bindings.RuleSaveQuestion
import uniffi.mailcal_bindings.RulesIntent

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun RuleEditorDialog(editor: RuleEditor, ui: RulesUi) {
    val ctx = LocalContext.current
    val cancel = { if (editor.cancel.enabled) ui.onIntent(RulesIntent.Cancel) }
    Dialog(
        onDismissRequest = cancel,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        SystemBarsMatchTheme()
        Surface(modifier = Modifier.fillMaxSize().testTag(RULE_EDITOR_TAG)) {
            Scaffold(
                modifier = Modifier.imePadding(),
                topBar = {
                    TopAppBar(
                        title = {
                            Text(if (editor.isNew) L10n.rules_editor_new_title(ctx) else L10n.rules_editor_edit_title(ctx))
                        },
                        navigationIcon = {
                            ControlIconButton(
                                icon = R.drawable.ic_close,
                                label = L10n.rules_cancel(ctx),
                                control = editor.cancel,
                                tag = "$RULE_EDITOR_TAG-cancel",
                                iconSize = 24.dp,
                            ) { ui.onIntent(RulesIntent.Cancel) }
                        },
                        actions = { RuleSaveButton(editor, ui) },
                    )
                },
            ) { padding ->
                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(padding)
                        .verticalScroll(rememberScrollState())
                        .padding(horizontal = 16.dp),
                ) {
                    RuleEditorContent(editor, ui)
                    Spacer(modifier = Modifier.height(24.dp))
                }
            }
        }
    }
}

/**
 * Save: sent unconfirmed where the editor asks nothing; where it asks (`saveAsks`), asked first and
 * sent confirmed once the person answers yes.
 */
@Composable
internal fun RuleSaveButton(editor: RuleEditor, ui: RulesUi) {
    val ctx = LocalContext.current
    var asking by remember { mutableStateOf<RuleSaveQuestion?>(null) }
    ControlIconButton(
        icon = R.drawable.ic_check,
        label = L10n.rules_save(ctx),
        control = editor.save,
        tag = "$RULE_EDITOR_TAG-save",
        iconSize = 24.dp,
    ) {
        val question = editor.saveAsks
        if (question == null) ui.onIntent(RulesIntent.Save(confirmed = false)) else asking = question
    }
    when (asking) {
        RuleSaveQuestion.DELETES_MAIL -> ConfirmDialog(
            title = L10n.rules_delete_permanently_confirm_title(ctx),
            message = L10n.rules_action_delete_warning(ctx),
            action = L10n.rules_delete_permanently_confirm(ctx),
            tag = "$RULE_EDITOR_TAG-save-asks",
            destructive = true,
        ) { yes ->
            asking = null
            if (yes) ui.onIntent(RulesIntent.Save(confirmed = true))
        }
        null -> Unit
    }
}
