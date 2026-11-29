// The selected account's reply as the core's form holds it (docs/automatic-replies.md rules 5 to
// 11): the switch, the start and the end (each a day and a time), the subject, the message (a
// preview that opens the composer, AutomaticReplyEditor.kt), who it goes to, why Save is held, Save
// and Discard. A field the record leaves out is not drawn; each edit is one `AutomaticReplyChange`,
// sent as it is made, and only Save writes.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.AutomaticRepliesIntent
import uniffi.mailcal_bindings.AutomaticReplyBound
import uniffi.mailcal_bindings.AutomaticReplyChange
import uniffi.mailcal_bindings.AutomaticReplyForm
import uniffi.mailcal_bindings.AutomaticReplyMoment

@Composable
internal fun AutomaticRepliesForm(form: AutomaticReplyForm, ui: AutomaticRepliesUi) {
    val ctx = LocalContext.current
    val tag = AUTOMATIC_REPLIES_TAG
    // The message's editor is open; it closes itself on Done or Close.
    var writing by rememberSaveable { mutableStateOf(false) }
    if (writing) AutomaticReplyMessageEditor(form.message, ui) { writing = false }
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
            ControlSwitchRow(
                title = L10n.automatic_replies_switch(ctx),
                note = L10n.automatic_replies_sending_now(ctx).takeIf { form.sendingNow },
                on = form.enabled,
                control = form.switch,
                tag = "$tag-switch",
            ) { ui.change(AutomaticReplyChange.SetEnabled(it)) }
            form.start?.let { AutomaticReplyMomentRow(AutomaticReplyBound.START, it, ui) }
            form.end?.let { AutomaticReplyMomentRow(AutomaticReplyBound.END, it, ui) }
            form.subject?.let { subject ->
                ControlLiveTextField(
                    text = subject.text,
                    label = L10n.automatic_replies_subject(ctx),
                    control = subject.control,
                    tag = "$tag-subject",
                    supporting = L10n.automatic_replies_subject_hint(ctx),
                ) { ui.change(AutomaticReplyChange.SetSubject(it)) }
            }
            ControlPreviewField(
                label = L10n.automatic_replies_message(ctx),
                preview = remember(form.message.body) { replyMessagePreview(form.message.body) },
                placeholder = L10n.automatic_replies_message_placeholder(ctx),
                control = form.message.control,
                tag = "$tag-message",
            ) { writing = true }
            form.audience?.let { picker ->
                Spacer(modifier = Modifier.height(8.dp))
                ControlDropdown(
                    title = L10n.automatic_replies_audience(ctx),
                    labels = picker.offered.map { AutomaticRepliesWords.audience(ctx, it) },
                    selected = picker.offered.indexOf(picker.selected),
                    control = picker.control,
                    tag = "$tag-audience",
                ) { index -> picker.offered.getOrNull(index)?.let { ui.change(AutomaticReplyChange.SetAudience(it)) } }
            }
        }
    }
    form.refusal?.let {
        Text(
            AutomaticRepliesWords.refusal(ctx, it),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.error,
            modifier = Modifier.padding(top = 8.dp).testTag("$tag-refusal"),
        )
    }
    Spacer(modifier = Modifier.height(12.dp))
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        form.discard?.let {
            ControlButton(label = L10n.automatic_replies_discard(ctx), control = it, tag = "$tag-discard", outlined = true) {
                ui.onIntent(AutomaticRepliesIntent.Discard)
            }
        }
        ControlButton(label = L10n.automatic_replies_save(ctx), control = form.save, tag = "$tag-save") {
            ui.onIntent(AutomaticRepliesIntent.Save)
        }
    }
}

/**
 * One end of the window under its title: its day, and beside a day its time, each opening its
 * picker. A day sends `SetDate` and a time `SetTime` for [bound], each keeping the other.
 */
@Composable
private fun AutomaticReplyMomentRow(bound: AutomaticReplyBound, moment: AutomaticReplyMoment, ui: AutomaticRepliesUi) {
    val ctx = LocalContext.current
    val use24Hour = LocalUse24Hour.current
    val tag = "$AUTOMATIC_REPLIES_TAG-${bound.name.lowercase()}"
    Column(modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        Text(AutomaticRepliesWords.bound(ctx, bound), style = MaterialTheme.typography.labelLarge)
        Row(verticalAlignment = Alignment.CenterVertically) {
            ControlDayButton(
                day = moment.date,
                shown = AutomaticRepliesWords.day(ctx, bound, moment, catalogLocale(ctx)),
                label = AutomaticRepliesWords.dayLabel(ctx, bound),
                clear = AutomaticRepliesWords.none(ctx, bound),
                control = moment.control,
                tag = "$tag-date",
            ) { ui.change(AutomaticReplyChange.SetDate(bound, it)) }
            val time = moment.time?.takeIf { moment.date != null }
            if (time != null) {
                ControlTimeButton(
                    time = time,
                    shown = AutomaticRepliesWords.clock(time, use24Hour),
                    label = AutomaticRepliesWords.timeLabel(ctx, bound),
                    use24Hour = use24Hour,
                    control = moment.control,
                    tag = "$tag-time",
                ) { ui.change(AutomaticReplyChange.SetTime(bound, it)) }
            }
        }
    }
}
