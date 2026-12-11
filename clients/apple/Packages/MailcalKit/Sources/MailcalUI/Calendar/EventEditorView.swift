// The event editor, one form for both create and edit, matching the flow of the platform calendar
// the user knows: title, all-day, start/end, calendar, location, notes, repeat and invitees, with
// the reminder shown but not yet editable. Presented as a sheet; the calendar picker is a
// nested sheet grouped by account. The state and every decision live in EventEditorState.

import MailcalBindings
import SwiftUI

/// A Save that has been answered "all events" and is waiting on the warning, holding both the
/// payload it will send and the sentence it is putting first.
private struct PendingSeriesSave {
    let args: UpdateArgs
    let warning: SeriesEditWarning
}

struct EventEditorView: View {
    @Binding var editor: EventEditorState
    let calendars: [CalendarRow]
    /// The calendars a new event can be put on, under their accounts (`new_event_calendars`).
    let offered: NewEventCalendars
    let onCancel: () -> Void
    let onCreate: (CreateArgs) -> Void
    let onUpdate: (UpdateArgs) -> Void
    /// What a whole-series save of this payload would cost, the core's decision, asked with the
    /// edit in hand. A closure so the editor stays a pure form with no reach into the app.
    let warningFor: (UpdateArgs) -> SeriesEditWarning?
    /// The invitee field's completions, the composer's own; `nil` offers none.
    var suggestionsFor: ((String) async -> RecipientSuggestions)?
    /// Where the scheduling assistant reads and sends (docs/scheduling-assistant.md); `nil` offers
    /// none.
    var model: MailboxModel?

    @State private var picking = false
    /// A Save on an occurrence of a series, waiting for the user to say which occurrences they
    /// meant. Nothing is written until they answer.
    @State private var askingScope = false
    /// A Save waiting on the series-edit warning, holding the payload it will send if confirmed.
    /// Nothing is written until the user answers, and cancelling leaves the editor open with the
    /// form untouched, so the way out is never "lose what I typed".
    @State private var confirmingSave: PendingSeriesSave?
    @Environment(\.colorScheme) private var scheme
    @FocusState private var titleFocused: Bool

    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                Form {
                    // `labelsHidden` is load-bearing, and it is the only thing here that is.
                    //
                    // A labelled `TextField` is a macOS Form's *value*, which the form lays out
                    // trailing-aligned and sized to its content. Trailing whitespace is not counted
                    // in either, so a typed space had no width, the field did not grow and the caret
                    // did not move: the space read as a keystroke the app had swallowed, until the
                    // next word pushed it into view. Hiding the label takes the field out of that
                    // treatment, and it fills the row leading-aligned like the setup screens' fields.
                    //
                    // Measured, because three plausible fixes are not fixes:
                    // `multilineTextAlignment(.leading)` never reaches the field, `roundedBorder`
                    // changes the border and not the alignment, and `frame(maxWidth: .infinity)`
                    // widens the box while leaving the text against its trailing edge. The label is
                    // still read by VoiceOver; `labelsHidden` hides it from the eye only, and the
                    // placeholder carries it for everyone else.
                    // The hidden label leaves the empty field saying nothing, so the same string is
                    // its `prompt`: the placeholder API, which a hidden label does not become.
                    TextField(
                        L10n.event_title_label(),
                        text: $editor.title,
                        prompt: Text(L10n.event_title_label())
                    )
                        .labelsHidden()
                        .textFieldStyle(.roundedBorder)
                        .frame(maxWidth: .infinity)
                        .focused($titleFocused)

                    // All-day is set at create and frozen on edit (the patcher refuses a form change).
                    // Every row below the title leads with its section's glyph on iOS, or is
                    // indented past that column (`editorIcon`).
                    Toggle(L10n.calendar_all_day(), isOn: $editor.allDay)
                        .disabled(!editor.canEditForm)
                        .editorIcon("clock")

                    DatePicker(
                        L10n.event_start(),
                        selection: $editor.start,
                        displayedComponents: editor.allDay ? [.date] : [.date, .hourAndMinute]
                    )
                    .editorIcon(nil)
                    DatePicker(
                        L10n.event_end(),
                        selection: $editor.end,
                        displayedComponents: editor.allDay ? [.date] : [.date, .hourAndMinute]
                    )
                    .editorIcon(nil)

                    // Calendar, a picker on create, display-only on edit (no cross-calendar move yet).
                    Button { if editor.canEditForm { picking = true } } label: { calendarRow }
                        .disabled(!editor.canEditForm)
                        .buttonStyle(.plain)
                        .editorIcon("calendar")

                    // Video meeting: what the chosen calendar offers, decided by the core
                    // (docs/conferencing.md, rules 9 to 11). Drawn only while there is something to
                    // choose or a meeting to take off.
                    if editor.showsMeetingRow {
                        Picker(
                            L10n.event_video_meeting(),
                            selection: Binding(get: { editor.effectiveMeeting }, set: { editor.meeting = $0 })
                        ) {
                            ForEach(editor.meetingOptions, id: \.selection) { option in
                                Text(option.label).tag(option.selection)
                            }
                        }
                        .editorIcon("video")
                        if editor.announcesMeeting {
                            Text(L10n.event_meeting_added_on_save())
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                                .editorIcon(nil)
                        }
                    }

                    // Location: settable on create and edit alike, the engine's create draft carries it.
                    TextField(
                        L10n.event_location(),
                        text: $editor.location,
                        prompt: Text(L10n.event_location())
                    )
                        .labelsHidden()
                        .textFieldStyle(.roundedBorder)
                        .frame(maxWidth: .infinity)
                        .editorIcon("mappin.and.ellipse")
                    TextField(
                        L10n.event_notes(),
                        text: $editor.notes,
                        prompt: Text(L10n.event_notes()),
                        axis: .vertical
                    )
                        .labelsHidden()
                        .textFieldStyle(.roundedBorder)
                        .frame(maxWidth: .infinity)
                        .editorIcon("text.alignleft")

                    // Reminder: shown, not yet editable. The repeat is a set of controls when the
                    // core handed over a draft, and the sentence it already decided when it did not.
                    Section {
                        LabeledContent(L10n.event_reminder(), value: reminderText(editor.editing?.reminderMinutes))
                            .editorIcon("bell")

                        if editor.canEditRepeat {
                            EventRepeatSection(
                                draft: $editor.repeatDraft,
                                start: editor.start,
                                opensOnOneOccurrence: !(editor.editing?.occurrence.isEmpty ?? true)
                            )
                        } else {
                            LabeledContent(
                                L10n.event_repeat(),
                                value: recurrenceText(
                                    editor.editing?.repeatSummary,
                                    isRecurring: editor.editing?.isRecurring ?? false
                                )
                            )
                            .editorIcon("repeat")
                            Text(L10n.event_repeat_locked())
                                .font(.footnote)
                                .foregroundStyle(.secondary)
                                .editorIcon(nil)
                        }

                        // Only when the answer is settled. An editor opened on one occurrence asks
                        // at Save which occurrences were meant, so stating the answer up here would
                        // be telling the user something the next dialog contradicts.
                        if editor.editing?.isRecurring == true, !editor.asksAboutTheSeries,
                            editor.editing?.occurrence.isEmpty == true
                        {
                            Text(L10n.event_series_note())
                                .font(.footnote)
                                .foregroundStyle(.secondary)
                                .editorIcon(nil)
                        }
                    }

                    EventInviteesSection(editor: $editor, suggestionsFor: suggestionsFor) { focused in
                        if focused { keepInviteeFieldInView(proxy) }
                    }

                    if let model { SchedulingEditorSection(editor: $editor, model: model) }
                }
            }
            // The invitee field's suggestions float over the form rather than pushing it down; see
            // RecipientSuggestionOverlay.swift. Inside the navigation stack, unlike the composer's,
            // because there is no web view here to clear, and so the list keeps out of the bar
            // holding Cancel and Save: at the top on a phone, at the foot of a Mac's sheet.
            .recipientSuggestionLayer()
            .formStyle(.grouped)
            .schedulingSession(editor: $editor, model: model)
            .navigationTitle(editor.isEditing ? L10n.event_edit_title() : L10n.event_new_title())
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.action_cancel(), action: onCancel)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(L10n.action_save()) { save() }
                        .disabled(!editor.isValid)
                }
            }
            // The caret opens where the work starts, the empty title on a new event, the same rule
            // the composer's To follows (docs/calendar.md, docs/contacts.md §4). Not on edit: the
            // event already has a title, and raising the keyboard over the form would hide the
            // dates that are usually what the user came to change.
            //
            // Deferred by one turn rather than set here: this is a sheet, and focus assigned while
            // the presentation is still animating is dropped on the floor, leaving a field that
            // only *looks* ready.
            .onAppear {
                if !editor.isEditing {
                    Task { @MainActor in titleFocused = true }
                }
            }
            .onChange(of: editor.start) { _, newStart in
                // Keep the end at or after the start when the start is dragged past it.
                if editor.end < newStart { editor.end = newStart }
            }
            .sheet(isPresented: $picking) {
                CalendarPickerView(offered: offered, selected: editor.calendar) { choice in
                    editor.calendar = choice
                    // A picked meeting the new calendar does not offer goes back to None (rule 9);
                    // a row nobody picked in follows the new calendar's default.
                    if editor.meetingChosen { editor.meeting = editor.effectiveMeeting }
                    picking = false
                }
            }
            // Which occurrences this save meant. Asked before the warning, because the answer
            // decides whether a warning is owed at all: *This event* writes an override of its
            // own and costs no other occurrence anything.
            //
            // An `alert` rather than a confirmation dialog, for the reason the delete question is
            // one: iPadOS draws a confirmation dialog as a popover, and a popover drops the
            // `.cancel`-role button, leaving a destructive question with no way out.
            .alert(L10n.event_series_scope_title(), isPresented: $askingScope) {
                Button(L10n.event_series_scope_this()) {
                    onUpdate(editor.updateArgs(thisOccurrenceOnly: true))
                }
                Button(L10n.event_series_scope_all()) {
                    commitSeries(editor.updateArgs(thisOccurrenceOnly: false))
                }
                Button(L10n.action_cancel(), role: .cancel) {}
            }
            // What this save costs the occurrences the user singled out. `presenting:` so Save
            // acts on the payload the alert was raised for.
            .alert(
                L10n.event_series_warning_title(),
                isPresented: Binding(
                    get: { confirmingSave != nil }, set: { if !$0 { confirmingSave = nil } }
                ),
                presenting: confirmingSave
            ) { pending in
                Button(L10n.action_save()) {
                    confirmingSave = nil
                    onUpdate(pending.args)
                }
                Button(L10n.action_cancel(), role: .cancel) { confirmingSave = nil }
            } message: { pending in
                if let text = seriesWarningText(pending.warning) { Text(text) }
            }
        }
        // See EventDetailView: a macOS sheet takes its size from its content, and a `Form` gives it
        // none. Taller than the detail sheet because this one is a full form.
        .frame(minWidth: 380, minHeight: 460)
        #if os(macOS)
            // Taller again with a meeting's people on it, which would otherwise start below the
            // sheet's edge. macOS only: an iPhone or iPad sheet is sized by the system.
            .frame(minHeight: hasPeople ? 640 : nil)
        #endif
    }

    /// Save, straight through on a create, and on an edit of something that can only mean the
    /// whole series. An occurrence of a series is asked about first: which occurrences, and then,
    /// if the answer was all of them, what that costs.
    private func save() {
        // An address typed but not added is meant to be on the list; one that cannot be invited
        // stops the save, with the field saying why.
        guard editor.takeTypedInvitee() else { return }
        guard editor.isEditing else {
            onCreate(editor.createArgs())
            return
        }
        guard editor.asksAboutTheSeries else {
            commitSeries(editor.updateArgs(thisOccurrenceOnly: false))
            return
        }
        askingScope = true
    }

    /// Dispatch a whole-series save, putting the warning first when there is one, the edit is
    /// the only moment anything can be done about the work it would discard.
    ///
    /// The warning is raised on the next runloop turn because it is often the *second* alert in a
    /// row: everything that reaches it through *All events* asks it while the scope alert is still
    /// going away, and SwiftUI drops a presentation requested during another one's dismissal. The
    /// hop costs nothing on the path that raises no scope question first.
    private func commitSeries(_ args: UpdateArgs) {
        guard let warning = warningFor(args) else {
            onUpdate(args)
            return
        }
        DispatchQueue.main.async {
            confirmingSave = PendingSeriesSave(args: args, warning: warning)
        }
    }

    /// Brings the invitee field back into view once the keyboard has settled.
    ///
    /// On iPhone and iPad, focusing a field with the email keyboard and autocorrection off (the
    /// recipient field's) scrolls this form to its top, which leaves a field at the bottom under
    /// the keyboard. Either setting alone does not, and neither is wrong for an address, so the
    /// field is scrolled back rather than configured differently. Nothing to do on a Mac.
    private func keepInviteeFieldInView(_ proxy: ScrollViewProxy) {
        #if os(iOS)
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) {
                withAnimation { proxy.scrollTo(EventInviteesSection.fieldID, anchor: .bottom) }
            }
        #endif
    }

    /// Whether the form ends in a list of people, or the field to add them.
    private var hasPeople: Bool {
        editor.canInvite || !(editor.editing?.attendees.isEmpty ?? true)
    }

    private var calendarRow: some View {
        let row = calendars.row(account: editor.calendar?.account ?? "", calendar: editor.calendar?.id ?? "")
        return HStack(spacing: 10) {
            Circle()
                .fill(parseHexColor(row.swatchOrFallback(dark: scheme == .dark).background))
                .frame(width: 14, height: 14)
            VStack(alignment: .leading, spacing: 1) {
                Text(L10n.event_calendar()).font(.caption).foregroundStyle(.secondary)
                Text(row?.name ?? editor.calendar?.name ?? "").foregroundStyle(.primary)
            }
            Spacer()
        }
        .contentShape(Rectangle())
    }
}

/// The calendar picker: which calendar a new event lands in, from the core's writable calendars
/// under their accounts (a calendar id is only unique within its account).
struct CalendarPickerView: View {
    let offered: NewEventCalendars
    let selected: CalendarChoice?
    let onPick: (CalendarChoice) -> Void

    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        NavigationStack {
            List {
                ForEach(offered.groups, id: \.account) { group in
                    // An account's address heads its calendars only while the core names them.
                    if offered.named {
                        Section(group.address) { rows(group) }
                    } else {
                        rows(group)
                    }
                }
            }
            .navigationTitle(L10n.event_pick_calendar())
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.action_cancel()) { dismiss() }
                }
            }
        }
        // Same reason as the two sheets above, this one is nested inside the editor.
        .frame(minWidth: 340, minHeight: 320)
    }

    private func rows(_ group: CalendarGroup) -> some View {
        ForEach(group.calendars, id: \.id) { calendar in
            Button {
                onPick(calendar.choice)
            } label: {
                HStack(spacing: 12) {
                    Circle()
                        .fill(parseHexColor(calendar.color.swatch(dark: scheme == .dark).background))
                        .frame(width: 16, height: 16)
                    Text(calendar.name).foregroundStyle(.primary)
                    Spacer()
                    if selected?.account == calendar.account && selected?.id == calendar.id {
                        Image(systemName: "checkmark").foregroundStyle(.tint)
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
        }
    }
}

/// The reminder summary, localised. The bucketing (pure) is `reminderBucket`.
func reminderText(_ minutes: Int32?) -> String {
    switch reminderBucket(minutes) {
    case .none: return L10n.event_reminder_none()
    case .atStart: return L10n.event_reminder_at_start()
    case .minutes(let n): return L10n.event_reminder_minutes(count: n)
    case .hours(let n): return L10n.event_reminder_hours(count: n)
    case .days(let n): return L10n.event_reminder_days(count: n)
    }
}
