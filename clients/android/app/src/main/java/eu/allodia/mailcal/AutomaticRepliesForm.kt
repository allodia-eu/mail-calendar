// The selected account's reply as the core's form holds it (docs/automatic-replies.md rules 5 to
// 11): the switch, the days, the subject, the message, who it goes to, why Save is held, Save and
// Discard. A field the record leaves out is not drawn; each edit is one `AutomaticReplyChange`, sent
// as it is made, and only Save writes.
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
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.AutomaticRepliesIntent
import uniffi.mailcal_bindings.AutomaticReplyChange
import uniffi.mailcal_bindings.AutomaticReplyForm

@Composable
internal fun AutomaticRepliesForm(form: AutomaticReplyForm, ui: AutomaticRepliesUi) {
    val ctx = LocalContext.current
    val locale = catalogLocale(ctx)
    val use24Hour = LocalUse24Hour.current
    val tag = AUTOMATIC_REPLIES_TAG
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
            ControlSwitchRow(
                title = L10n.automatic_replies_switch(ctx),
                note = L10n.automatic_replies_sending_now(ctx).takeIf { form.sendingNow },
                on = form.enabled,
                control = form.switch,
                tag = "$tag-switch",
            ) { ui.change(AutomaticReplyChange.SetEnabled(it)) }
            form.firstDay?.let { day ->
                ControlDayPicker(
                    title = L10n.automatic_replies_first_day(ctx),
                    day = day.date,
                    shown = AutomaticRepliesWords.firstDay(ctx, day, locale, use24Hour),
                    clear = L10n.automatic_replies_no_first_day(ctx),
                    control = day.control,
                    tag = "$tag-first-day",
                ) { ui.change(AutomaticReplyChange.SetFirstDay(it)) }
            }
            form.lastDay?.let { day ->
                ControlDayPicker(
                    title = L10n.automatic_replies_last_day(ctx),
                    day = day.date,
                    shown = AutomaticRepliesWords.lastDay(ctx, day, locale, use24Hour),
                    clear = L10n.automatic_replies_no_last_day(ctx),
                    control = day.control,
                    tag = "$tag-last-day",
                ) { ui.change(AutomaticReplyChange.SetLastDay(it)) }
            }
            form.subject?.let { subject ->
                ControlLiveTextField(
                    text = subject.text,
                    label = L10n.automatic_replies_subject(ctx),
                    control = subject.control,
                    tag = "$tag-subject",
                    supporting = L10n.automatic_replies_subject_hint(ctx),
                ) { ui.change(AutomaticReplyChange.SetSubject(it)) }
            }
            ControlLiveTextField(
                text = form.message.text,
                label = L10n.automatic_replies_message(ctx),
                control = form.message.control,
                tag = "$tag-message",
                minLines = 4,
                supporting = form.message.formatting?.let { AutomaticRepliesWords.formatting(ctx, it) },
            ) { ui.change(AutomaticReplyChange.SetMessage(it)) }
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
