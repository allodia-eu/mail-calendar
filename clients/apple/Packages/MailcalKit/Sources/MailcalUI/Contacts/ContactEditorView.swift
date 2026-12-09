// The contact editor sheet, and the small question that precedes it when a person is filed in
// more than one account.
//
// The email and phone fields are LISTS the user adds to and removes from, and their order is the
// card's order. Every decision lives in ContactEditorModel next door; this file only draws it.

import MailcalBindings
import SwiftUI

struct ContactEditorView: View {
    @Bindable var model: ContactEditorModel
    let onSave: (Intent) -> Void
    let onCancel: () -> Void

    @FocusState private var firstNameFocused: Bool

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    field(L10n.contacts_first_name(), text: $model.givenName)
                        .focused($firstNameFocused)
                    field(L10n.contacts_last_name(), text: $model.surname)
                }
                Section {
                    field(L10n.contacts_section_organizations(), text: $model.organization)
                    field(L10n.contacts_section_titles(), text: $model.title)
                }
                valueSection(
                    heading: L10n.contacts_section_emails(),
                    addLabel: L10n.contacts_add_email(),
                    removeLabel: L10n.contacts_remove_email(),
                    values: $model.emails
                )
                valueSection(
                    heading: L10n.contacts_section_phones(),
                    addLabel: L10n.contacts_add_phone(),
                    removeLabel: L10n.contacts_remove_phone(),
                    values: $model.phones
                )
                // Only a create files a contact somewhere new, and only when there is a choice to
                // make: one address book is a fact, not a decision.
                if model.picksTarget {
                    Section {
                        Picker(L10n.contacts_address_book(), selection: $model.target) {
                            ForEach(model.targets) { target in
                                Text(target.label).tag(Optional(target))
                            }
                        }
                    }
                }
                if model.showsError, let error = model.error {
                    Section {
                        Text(
                            error == .empty
                                ? L10n.contacts_editor_invalid()
                                : L10n.contacts_editor_invalid_email()
                        )
                        .foregroundStyle(.red)
                    }
                }
            }
            .formStyle(.grouped)
            .navigationTitle(model.isEditing ? L10n.contacts_edit() : L10n.contacts_new())
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.action_cancel(), action: onCancel)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(L10n.action_save()) {
                        if let intent = model.intent() {
                            onSave(intent)
                        } else {
                            model.showsError = true
                        }
                    }
                }
            }
            // The caret opens in the first field of a new contact. Deferred by one turn: focus set
            // while the sheet is still animating in is dropped.
            .onAppear {
                if !model.isEditing {
                    Task { @MainActor in firstNameFocused = true }
                }
            }
        }
        #if os(macOS)
        // A macOS sheet takes its size from its content, and a `Form` gives it none.
        .frame(minWidth: 420, idealWidth: 460, minHeight: 480, idealHeight: 560)
        #endif
    }

    /// One text field, named by its placeholder.
    ///
    /// On macOS the label is hidden for the reason EventEditorView gives: a labelled field is a
    /// Form's trailing-aligned value there, and a typed trailing space would not move the caret.
    /// VoiceOver still reads the label.
    private func field(_ label: String, text: Binding<String>) -> some View {
        TextField(label, text: text, prompt: Text(label))
        #if os(macOS)
            .labelsHidden()
            .textFieldStyle(.roundedBorder)
            .frame(maxWidth: .infinity)
        #endif
    }

    /// One headed, repeating field: a row per value, plus the button that adds another.
    @ViewBuilder
    private func valueSection(
        heading: String,
        addLabel: String,
        removeLabel: String,
        values: Binding<[String]>
    ) -> some View {
        Section(heading) {
            // Indexed, because the row writes back by position, which is what keeps the order on
            // screen the order that is saved.
            ForEach(values.indices, id: \.self) { index in
                // Bounds-checked, because a row outlives the removal that shortened the list
                // for one pass: the field's binding reads by position, and the last row's
                // would be reading past the end while the focused editor commits its text.
                if index < values.wrappedValue.count {
                    HStack {
                        field(heading, text: values[index])
                        Button {
                            values.wrappedValue.remove(at: index)
                        } label: {
                            Image(systemName: "minus.circle.fill").foregroundStyle(.secondary)
                        }
                        #if os(macOS)
                        .buttonStyle(.borderless)
                        #else
                        .buttonStyle(.plain)
                        #endif
                        .help(removeLabel)
                        .accessibilityLabel(removeLabel)
                    }
                }
            }
            #if os(macOS)
            // A borderless title alone reads as disabled text in a grouped form; the glyph and the
            // tint mark it as the action it is, as the rule editor's add buttons are.
            Button { values.wrappedValue.append("") } label: {
                Label(addLabel, systemImage: "plus")
            }
            .buttonStyle(.borderless)
            .foregroundStyle(.tint)
            #else
            Button(addLabel) { values.wrappedValue.append("") }
            #endif
        }
    }
}

/// Asks which account's card to edit or delete, when the person is filed in more than one.
///
/// Its own step rather than a picker inside the editor, because the answer decides what the form
/// is *seeded with*: a merged person's values belong to different cards, and letting the user
/// change accounts mid-edit would have to throw away what they had typed.
struct ContactCardChoiceView: View {
    let question: ContactCardQuestion
    let onPick: (ContactCardChoice) -> Void
    let onCancel: () -> Void

    var body: some View {
        NavigationStack {
            List {
                Section(question.prompt) {
                    ForEach(question.cards) { card in
                        Button(card.label) { onPick(card) }
                    }
                }
            }
            .navigationTitle(question.title)
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.action_cancel(), action: onCancel)
                }
            }
        }
        #if os(macOS)
        .frame(minWidth: 340, minHeight: 240)
        #endif
    }
}
