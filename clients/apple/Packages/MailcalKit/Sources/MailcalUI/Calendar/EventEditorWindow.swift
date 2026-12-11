// The editor window, which More options and Edit open (docs/event-editor.md §2): the core's action
// bar under the title bar (Save, Discard, Delete on an edit, the scheduling assistant, which opens
// its own window beside this one); then the scope banner, the calendar, the title, the people, the
// time, the repeat, the place, the video meeting, and the notes, written in the shared editor
// bundle. Every value is the core's draft's (`EventDraftEditor`); the notes are read from the
// bundle before Save and Discard look.

#if os(macOS)
import MailcalBindings
import SwiftUI

public struct EventEditorWindow: View {
    private let surfaces: EventSurfaces

    @State private var editor: EventDraftEditor?
    @Environment(\.dismiss) private var dismiss

    public init(session: AppSession) {
        surfaces = session.events
    }

    public var body: some View {
        Group {
            if let editor {
                EventEditorForm(editor: editor, model: surfaces.model) {
                    // On the next turn: a close from inside an alert is ignored while it is up.
                    Task { @MainActor in dismiss() }
                }
            } else {
                Color.clear
            }
        }
        .macWindowFrame(minWidth: 560, minHeight: 640)
        // As in ReadingWindow.swift: a window of its own applies the app's appearance itself.
        .preferredColorScheme(AppearanceMode.colorScheme(surfaces.model.appearance))
        .onAppear {
            take()
            // A window with no draft behind it, such as one the system brought back, closes.
            if editor == nil {
                surfaces.windowClosed()
                dismiss()
            }
        }
        // SwiftUI keeps a closed `Window`'s views, so a draft handed over later can arrive here
        // without a new appearance.
        .onChange(of: surfaces.window != nil) { _, handed in if handed { take() } }
        .onDisappear {
            // Dropping the editor removes the form, and with it every state it held, so the next
            // opening starts from its own draft.
            editor = nil
            surfaces.windowClosed()
        }
    }

    private func take() {
        if let opened = surfaces.windowOpened() { editor = opened }
    }
}

private struct EventEditorForm: View {
    let model: MailboxModel
    let close: () -> Void

    @State private var editor: EventDraftEditor
    @State private var notes: EventNotesEditor
    /// Set from Save until the write is sent or refused, so a second press sends nothing.
    @State private var saving = false
    /// Set once the window is closing on purpose, so its own close asks nothing more.
    @State private var closing = false
    @State private var refusal: String?
    @State private var askingDiscard = false
    @State private var askingDelete = false
    @State private var warning: SeriesEditWarning?
    @FocusState private var titleFocused: Bool
    @Environment(\.openWindow) private var openWindow

    init(editor: EventDraftEditor, model: MailboxModel, close: @escaping () -> Void) {
        self.model = model
        self.close = close
        _editor = State(initialValue: editor)
        _notes = State(initialValue: EventNotesEditor(notes: editor.view.notes))
    }

    var body: some View {
        VStack(spacing: 0) {
            EventActionBar(bar: editor.view.actions, run: run)
                .padding(.horizontal, 16)
                .padding(.top, 6)
                .padding(.bottom, 10)
                // The window's chrome, as the mail command bar's: the sidebar's material run up
                // under the title row.
                .background { SidebarMaterial().ignoresSafeArea(edges: .top) }
            Divider()
            page
        }
        .recipientSuggestionLayer()
        .schedulingSession(editor: $editor, model: model)
        .navigationTitle(editor.isNewEvent ? L10n.event_new_title() : L10n.event_edit_title())
        .windowCloseGuard {
            if closing { return true }
            askDiscard()
            return false
        }
        .onAppear {
            if editor.isNewEvent { titleFocused = true }
            // The scheduling screenshot shows the assistant over the meeting it opened. On the
            // next turn, once the scheduling session has opened.
            if ShowcaseMode.opensAssistant, offers(.schedulingAssistant) {
                DispatchQueue.main.async { run(.schedulingAssistant) }
            }
        }
        // The notes editor focuses its text as it loads, after the window has opened. It keeps no
        // caret: a new event gives it back to the title, and an edit puts it nowhere
        // (docs/calendar.md, "A new event opens with the caret in its title").
        .onChange(of: notes.hasLoaded) { _, loaded in
            guard loaded else { return }
            let isNew = editor.isNewEvent
            notes.blur {
                guard isNew else { return }
                titleFocused = false
                DispatchQueue.main.async { titleFocused = true }
            }
        }
        .alert(L10n.event_discard_title(), isPresented: $askingDiscard) {
            Button(L10n.action_discard(), role: .destructive, action: finish)
            Button(L10n.action_cancel(), role: .cancel) {}
        } message: {
            Text(L10n.event_discard_body())
        }
        .alert(L10n.action_delete_event(), isPresented: $askingDelete) {
            Button(L10n.action_delete(), role: .destructive) {
                model.deleteEventDraft(editor)
                finish()
            }
            Button(L10n.action_cancel(), role: .cancel) {}
        } message: {
            Text(deleteMessage)
        }
        .alert(
            L10n.event_series_warning_title(),
            isPresented: Binding(get: { warning != nil }, set: { if !$0 { warning = nil } }),
            presenting: warning
        ) { _ in
            Button(L10n.action_save(), action: commit)
            Button(L10n.action_cancel(), role: .cancel) { saving = false }
        } message: { warning in
            if let text = seriesWarningText(warning) { Text(text) }
        }
    }

    /// The form, with the notes taking what the fields leave.
    private var page: some View {
        GeometryReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    form
                    EventWindowRow(systemImage: "note.text", topInset: 12, divided: false) {
                        EventNotesField(editor: notes, model: model)
                            .frame(maxHeight: .infinity)
                    }
                    .frame(maxHeight: .infinity)
                }
                .padding(.horizontal, 20)
                .padding(.vertical, 12)
                // The notes take what the fields leave, as a page does; past the window the whole
                // page scrolls.
                .frame(minHeight: proxy.size.height, alignment: .top)
            }
        }
    }

    /// What the bar's item asks: run here, with the core's answers.
    private func run(_ action: EventDraftAction) {
        switch action {
        case .save: save()
        case .discard: askDiscard()
        case .delete: askingDelete = true
        case .schedulingAssistant: openWindow(id: DesktopWindow.scheduling)
        }
    }

    /// Whether the bar offers `action`, enabled.
    private func offers(_ action: EventDraftAction) -> Bool {
        editor.view.actions.sections.contains { $0.items.contains { $0.action == action && $0.enabled } }
    }

    /// The confirmation's sentence: what the scope chosen at Edit takes away.
    private var deleteMessage: String {
        switch editor.view.scope {
        case .occurrence: L10n.event_delete_occurrence()
        case .series: L10n.event_delete_series()
        case .new, .event: L10n.event_delete_confirm()
        }
    }

    /// The fields above the notes, a row each beside its glyph, as Outlook lays an event out.
    @ViewBuilder
    private var form: some View {
        if let banner = editor.scopeBanner {
            Label(banner, systemImage: "repeat")
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(.yellow.opacity(0.15), in: RoundedRectangle(cornerRadius: 6))
                .padding(.bottom, 8)
                .accessibilityIdentifier("event-scope-banner")
        }
        EventCalendarHeader(editor: $editor).padding(.vertical, 6)
        EventWindowRow(systemImage: "textformat") {
            TextField(
                L10n.event_title_label(),
                text: Binding(get: { editor.view.title }, set: { editor.send(.title(title: $0)) }),
                prompt: Text(L10n.event_title_placeholder())
            )
            .labelsHidden()
            .textFieldStyle(.plain)
            .font(.title2)
            .focused($titleFocused)
            .accessibilityIdentifier("event-title")
        }
        if editor.view.offersInvitees || !editor.storedAttendees.isEmpty {
            EventWindowRow(systemImage: "person.2") {
                VStack(alignment: .leading, spacing: 6) {
                    EventInviteesSection(editor: $editor, suggestionsFor: model.recipientSuggestions)
                }
            }
        }
        EventWindowRow(systemImage: "clock") {
            EventTimeRow(editor: $editor, use24Hour: model.use24Hour, alwaysShowsEndDay: true)
        }
        if editor.view.offersRepeat || editor.view.scope == .series {
            EventWindowRow(systemImage: "repeat") {
                VStack(alignment: .leading, spacing: 6) { repeatRow }
            }
        }
        EventWindowRow(systemImage: "mappin.and.ellipse") {
            TextField(
                L10n.event_location(),
                text: Binding(
                    get: { editor.view.location }, set: { editor.send(.location(location: $0)) }
                ),
                prompt: Text(L10n.event_location())
            )
            .labelsHidden()
            .textFieldStyle(.plain)
            .accessibilityIdentifier("event-location")
        }
        if editor.view.meeting != nil {
            EventWindowRow(systemImage: "video") { EventMeetingPicker(editor: $editor).fixedSize() }
        }
        if let refusal {
            Text(refusal).foregroundStyle(.red).padding(.vertical, 6)
        }
    }

    /// The repeat: its controls where the draft offers them; on a series whose rule no control
    /// here can state, the rule in words. One occurrence shows neither: a rule is the series'.
    @ViewBuilder
    private var repeatRow: some View {
        if editor.view.offersRepeat {
            EventRepeatSection(
                draft: Binding(
                    get: { editor.draft.values.repeat }, set: { editor.send(.repeat(repeat: $0)) }
                ),
                start: editor.startDay,
                opensOnOneOccurrence: false
            )
        } else if editor.view.scope == .series, let origin = editor.draft.origin {
            LabeledContent(
                L10n.event_repeat(), value: recurrenceText(origin.repeatSummary, isRecurring: true)
            )
            Text(L10n.event_repeat_locked()).font(.footnote).foregroundStyle(.secondary)
        }
    }

    /// Discard, and the window's own close: they ask only when something would be lost.
    private func askDiscard() {
        notes.read { text in
            editor.send(.notes(notes: text))
            let discard = editor.view.actions.sections.flatMap(\.items).first { $0.action == .discard }
            if discard?.confirm ?? editor.view.changed { askingDiscard = true } else { finish() }
        }
    }

    private func save() {
        guard !saving else { return }
        // An address typed but not added is meant to be on the list; one that cannot be invited
        // stops the save, with the field saying why.
        guard editor.takeTypedInvitee() else { return }
        saving = true
        notes.read { text in
            editor.send(.notes(notes: text))
            if let problem = editor.problem {
                refusal = problem
                saving = false
                if editor.view.problems.first == .title { titleFocused = true }
                return
            }
            // What a series save costs the occurrences changed on their own goes first.
            if let found = model.eventDraftSeriesWarning(editor) {
                warning = found
            } else {
                commit()
            }
        }
    }

    private func commit() {
        warning = nil
        model.saveEventDraft(editor)
        finish()
    }

    private func finish() {
        closing = true
        close()
    }
}
/// A row of the window: the glyph in its column, the content beside it, a hairline under it.
private struct EventWindowRow<Content: View>: View {
    let systemImage: String
    var topInset: CGFloat?
    var divided = true
    @ViewBuilder let content: Content

    var body: some View {
        VStack(spacing: 0) {
            EventIconRow(systemImage: systemImage, topInset: topInset) { content }
                .padding(.vertical, 10)
            if divided { Divider().padding(.leading, 28) }
        }
    }
}
#endif
