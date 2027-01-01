// Around the search field (docs/search.md): the scope menu (rule 4), the recent searches under the
// empty field (rules 11 and 12) and the search form whose fields become the query (rule 13). Which
// scopes there are, which searches are recent and what a form means are the core's; this draws
// them, the same on the Mac and on a touch screen, and each layout places them.

import MailcalBindings
import SwiftUI

/// The scope menu: the scope in force as its label, the offered ones as a checked list.
struct SearchScopeMenuButton: View {
    let menu: SearchScopeMenu
    let onChoose: (SearchScope) -> Void

    var body: some View {
        Menu {
            ForEach(menu.offered, id: \.self) { scope in
                Toggle(SearchField.label(scope), isOn: pick(scope))
            }
        } label: {
            #if os(macOS)
            // The menu's own indicator follows the name; an image here would be drawn before it.
            Text(SearchField.label(menu.chosen)).lineLimit(1)
            #else
            HStack(spacing: 3) {
                Text(SearchField.label(menu.chosen)).lineLimit(1)
                Image(systemName: "chevron.down").imageScale(.small).accessibilityHidden(true)
            }
            .frame(minHeight: 44)
            #endif
        }
        #if os(macOS)
        .menuStyle(.button)
        .buttonStyle(.borderless)
        .menuIndicator(.visible)
        #endif
        .fixedSize()
        .help(L10n.search_scope_menu())
        .accessibilityLabel(L10n.search_scope_menu())
        .accessibilityValue(SearchField.label(menu.chosen))
        .accessibilityIdentifier("search.scope")
    }

    /// A checkmark that reads the core's choice; a pick sends the scope and the next snapshot
    /// redraws the checks.
    private func pick(_ scope: SearchScope) -> Binding<Bool> {
        Binding(get: { menu.chosen == scope }, set: { _ in onChoose(scope) })
    }
}

/// The button at the end of the field that opens the search form.
struct SearchOptionsButton: View {
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: "slider.horizontal.3")
                #if os(iOS)
                .frame(minWidth: 44, minHeight: 44)
                #endif
        }
        .buttonStyle(.borderless)
        .help(L10n.search_options())
        .accessibilityLabel(L10n.search_options())
        .accessibilityIdentifier("search.options")
    }
}

/// One recent search: pressing it runs it, its × takes it off the device.
struct RecentSearchRow: View {
    let query: String
    let onPick: () -> Void
    let onForget: () -> Void

    var body: some View {
        HStack(spacing: 8) {
            Button(action: onPick) {
                Label {
                    Text(query).lineLimit(1).truncationMode(.tail)
                } icon: {
                    Image(systemName: "clock.arrow.circlepath").foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                #if os(iOS)
                .frame(minHeight: 44)
                #endif
                .contentShape(Rectangle())
            }
            .buttonStyle(.borderless)
            .foregroundStyle(.primary)
            .accessibilityIdentifier("search.recent")
            Button(action: onForget) {
                Image(systemName: "xmark")
                    .imageScale(.small)
                    #if os(iOS)
                    .frame(minWidth: 44, minHeight: 44)
                    #endif
            }
            .buttonStyle(.borderless)
            .foregroundStyle(.secondary)
            .help(L10n.search_recent_forget())
            .accessibilityLabel(L10n.search_recent_forget())
            .accessibilityValue(query)
            .accessibilityIdentifier("search.recent.forget")
        }
    }
}

/// The search form. Opened on what is in the field (`MailcalApp.searchForm`); Search writes the
/// fields back as a query (`MailcalApp.searchQuery`). Search in sends the scope at once, as the
/// menu beside the field does: it is the same choice. A sheet on a touch screen, a popover on the
/// Mac.
struct SearchFormView: View {
    @State var form: SearchForm
    let scopes: SearchScopeMenu?
    let onScope: (SearchScope) -> Void
    let onSearch: (SearchForm) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        #if os(iOS)
        NavigationStack {
            fields
                .navigationTitle(L10n.search_options())
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button(L10n.action_cancel()) { dismiss() }
                    }
                    ToolbarItem(placement: .confirmationAction) { searchButton }
                }
        }
        #else
        VStack(alignment: .trailing, spacing: 0) {
            fields.formStyle(.grouped)
            searchButton.padding([.horizontal, .bottom], 16)
        }
        .frame(width: 380)
        #endif
    }

    private var fields: some View {
        Form {
            if let scopes {
                // The scopes as rows rather than a menu: on an iPad the form is where a scope is
                // chosen before anything is typed, and a row is one press with nothing to open.
                Picker(L10n.search_scope_menu(), selection: scopeChoice(scopes)) {
                    ForEach(scopes.offered, id: \.self) { scope in
                        Text(SearchField.label(scope)).tag(scope)
                    }
                }
                .pickerStyle(.inline)
                .accessibilityIdentifier("search.form.scope")
            }
            #if os(iOS)
            // A touch form draws a field's prompt but not its title, so each field carries its
            // name as a label, and the hint the Mac puts in From and To goes under them.
            Section {
                people
            } footer: {
                Text(L10n.search_form_people_hint())
            }
            Section { details }
            #else
            people
            details
            #endif
        }
        #if os(iOS)
        .textInputAutocapitalization(.never)
        .autocorrectionDisabled()
        #endif
        .onSubmit { onSearch(form) }
    }

    @ViewBuilder private var people: some View {
        field(L10n.search_form_from(), $form.from, hint: L10n.search_form_people_hint(), id: "search.form.from")
        field(L10n.search_form_to(), $form.to, hint: L10n.search_form_people_hint(), id: "search.form.to")
    }

    @ViewBuilder private var details: some View {
        field(L10n.search_form_subject(), $form.subject, id: "search.form.subject")
        field(L10n.search_form_keywords(), $form.keywords, id: "search.form.keywords")
        Picker(L10n.search_form_date(), selection: $form.date) {
            ForEach(searchDates(), id: \.self) { date in
                Text(SearchField.label(date)).tag(date)
            }
        }
        Toggle(L10n.search_form_has_files(), isOn: $form.hasAttachment)
    }

    /// A text field named by `title`: beside it on the Mac, with `hint` as its prompt; as a label
    /// on a touch screen, where the hint is the section's footer.
    private func field(_ title: String, _ text: Binding<String>, hint: String? = nil, id: String) -> some View {
        #if os(iOS)
        // An empty prompt, or the field repeats its label; the title stays its spoken name.
        LabeledContent(title) {
            TextField(title, text: text, prompt: Text(verbatim: ""))
                .accessibilityIdentifier(id)
        }
        #else
        TextField(title, text: text, prompt: hint.map { Text($0) })
            .accessibilityIdentifier(id)
        #endif
    }

    private var searchButton: some View {
        Button(L10n.search_form_search()) { onSearch(form) }
            .keyboardShortcut(.defaultAction)
            .accessibilityIdentifier("search.form.search")
    }

    private func scopeChoice(_ scopes: SearchScopeMenu) -> Binding<SearchScope> {
        Binding(get: { scopes.chosen }, set: { onScope($0) })
    }
}
